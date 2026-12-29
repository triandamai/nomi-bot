use crate::database::Storage;
use crate::repo::{append_event_to_connection, ensure_row_exists};
use nomibot_core::*;
use rusqlite::{params, OptionalExtension, Row};
use std::path::Path;

fn project_from_row(row: &Row<'_>) -> rusqlite::Result<Project> {
    let status: String = row.get(5)?;
    Ok(Project {
        id: row.get(0)?,
        organization_id: row.get(1)?,
        department_id: row.get(2)?,
        name: row.get(3)?,
        description: row.get(4)?,
        status: match status.as_str() {
            "archived" => ProjectStatus::Archived,
            _ => ProjectStatus::Active,
        },
        context_revision: row.get::<_, i64>(6)? as u64,
        created_at_ms: row.get::<_, i64>(7)? as u64,
        updated_at_ms: row.get::<_, i64>(8)? as u64,
        kind: row
            .get::<_, Option<String>>(9)?
            .and_then(|kind| ProjectKind::ALL.into_iter().find(|k| k.label() == kind)),
        folder: row.get(10)?,
    })
}

fn folder_can_be_set(conn: &rusqlite::Connection, project_id: &str) -> Result<(), CoreError> {
    ensure_row_exists(conn, "projects", project_id, "project")?;
    let (has_folder, working): (bool, bool) = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM project_workspaces WHERE project_id = ?1),
                    EXISTS(SELECT 1 FROM tasks WHERE project_id = ?1 AND status = 'in_progress')",
            params![project_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|e| CoreError::runtime(format!("Could not check the project: {e}"), false))?;
    if has_folder {
        return Err(CoreError::lifecycle("This project already has a folder."));
    }
    if working {
        return Err(CoreError::lifecycle(
            "Your crew is working on this project. Stop the work first, then choose a folder.",
        ));
    }
    Ok(())
}

/// Two projects never share files, so their folders cannot overlap.
fn save_project_folder(
    conn: &rusqlite::Connection,
    project_id: &str,
    kind: Option<ProjectKind>,
    folder: &str,
) -> Result<(), CoreError> {
    let used = conn
        .prepare("SELECT folder FROM project_workspaces")
        .and_then(|mut stmt| {
            stmt.query_map([], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|e| CoreError::runtime(format!("Could not read project folders: {e}"), false))?;
    let folder_path = Path::new(folder);
    if used
        .iter()
        .any(|other| folder_path.starts_with(other) || Path::new(other).starts_with(folder_path))
    {
        return Err(CoreError::validation(
            Some("folder"),
            "Another project already uses that folder. Choose a different one.",
        ));
    }
    conn.execute(
        "INSERT INTO project_workspaces (project_id, kind, folder) VALUES (?1, ?2, ?3)",
        params![project_id, kind.map(ProjectKind::label), folder],
    )
    .map_err(|e| CoreError::runtime(format!("Could not save the project folder: {e}"), false))?;
    Ok(())
}

fn ensure_member_in_department(
    conn: &rusqlite::Connection,
    department_id: &str,
    member_id: &str,
) -> Result<(), CoreError> {
    let is_member: bool = conn
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM departments d
                JOIN organization_members m ON m.organization_id = d.organization_id
                WHERE d.id = ?1 AND m.member_id = ?2
            )",
            params![department_id, member_id],
            |row| row.get(0),
        )
        .map_err(|e| {
            CoreError::runtime(format!("Could not verify department member: {e}"), false)
        })?;
    if !is_member {
        return Err(CoreError::not_found(
            "organization member",
            member_id,
            "Member is not part of this department's organization.",
        ));
    }
    Ok(())
}

fn ensure_member_in_project(
    conn: &rusqlite::Connection,
    project_id: &str,
    member_id: &str,
) -> Result<(), CoreError> {
    let is_member: bool = conn
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM projects p
                JOIN organization_members m ON m.organization_id = p.organization_id
                WHERE p.id = ?1 AND m.member_id = ?2
            )",
            params![project_id, member_id],
            |row| row.get(0),
        )
        .map_err(|e| CoreError::runtime(format!("Could not verify project member: {e}"), false))?;
    if !is_member {
        return Err(CoreError::not_found(
            "organization member",
            member_id,
            "Member is not part of this project's organization.",
        ));
    }
    Ok(())
}

impl Storage {
    pub fn create_organization(
        &self,
        name: &str,
        timestamp_ms: u64,
    ) -> Result<(Organization, OrganizationMember, DomainEventEnvelope), CoreError> {
        self.with_conn_mut(|conn| {
            let tx = conn.transaction().map_err(|e| {
                CoreError::runtime(
                    format!("Could not start organization transaction: {e}"),
                    false,
                )
            })?;
            let local_member_id: Option<String> = tx
                .query_row(
                    "SELECT value FROM meta WHERE key = 'local_actor_id'",
                    [],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| {
                    CoreError::runtime(format!("Could not read local owner ID: {e}"), false)
                })?;
            let local_member_id = match local_member_id {
                Some(id) => id,
                None => {
                    let id = uuid::Uuid::new_v4().to_string();
                    tx.execute(
                        "INSERT INTO meta (key, value) VALUES ('local_actor_id', ?1)",
                        params![id],
                    )
                    .map_err(|e| {
                        CoreError::runtime(format!("Could not create local owner ID: {e}"), false)
                    })?;
                    id
                }
            };

            let organization = Organization {
                id: uuid::Uuid::new_v4().to_string(),
                name: name.to_owned(),
                created_at_ms: timestamp_ms,
            };
            tx.execute(
                "INSERT INTO organizations (id, name, created_at_ms) VALUES (?1, ?2, ?3)",
                params![organization.id, organization.name, timestamp_ms as i64],
            )
            .map_err(|e| {
                CoreError::runtime(format!("Could not create organization: {e}"), false)
            })?;
            let member = OrganizationMember {
                organization_id: organization.id.clone(),
                member_id: local_member_id,
                role: OrganizationRole::Owner,
                joined_at_ms: timestamp_ms,
            };
            tx.execute(
                "INSERT INTO organization_members (organization_id, member_id, role, joined_at_ms)
                 VALUES (?1, ?2, 'owner', ?3)",
                params![
                    member.organization_id,
                    member.member_id,
                    timestamp_ms as i64
                ],
            )
            .map_err(|e| {
                CoreError::runtime(format!("Could not add organization owner: {e}"), false)
            })?;
            let event = append_event_to_connection(
                &tx,
                DomainEvent::OrganizationCreated {
                    organization_id: organization.id.clone(),
                    name: organization.name.clone(),
                },
                timestamp_ms,
            )?;
            tx.commit().map_err(|e| {
                CoreError::runtime(format!("Could not commit organization: {e}"), false)
            })?;
            Ok((organization, member, event))
        })
    }

    /// The person who owns this host, once an organization exists.
    pub fn local_actor_id(&self) -> Result<Option<String>, CoreError> {
        self.get_meta("local_actor_id")
    }

    pub fn list_organizations(&self) -> Result<Vec<Organization>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, name, created_at_ms FROM organizations ORDER BY created_at_ms, id",
                )
                .map_err(|e| {
                    CoreError::runtime(format!("Could not list organizations: {e}"), false)
                })?;
            let rows = stmt
                .query_map([], |row| {
                    Ok(Organization {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        created_at_ms: row.get::<_, i64>(2)? as u64,
                    })
                })
                .map_err(|e| {
                    CoreError::runtime(format!("Could not query organizations: {e}"), false)
                })?;
            rows.collect::<Result<Vec<_>, _>>().map_err(|e| {
                CoreError::runtime(format!("Could not read organizations: {e}"), false)
            })
        })
    }

    pub fn create_department(
        &self,
        organization_id: &str,
        name: &str,
        description: &str,
        timestamp_ms: u64,
    ) -> Result<(Department, DomainEventEnvelope), CoreError> {
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction()
                .map_err(|e| CoreError::runtime(format!("Could not start department transaction: {e}"), false))?;
            ensure_row_exists(&tx, "organizations", organization_id, "organization")?;
            let department = Department {
                id: uuid::Uuid::new_v4().to_string(),
                organization_id: organization_id.to_owned(),
                name: name.to_owned(),
                description: description.to_owned(),
                created_at_ms: timestamp_ms,
                updated_at_ms: timestamp_ms,
            };
            let owner_member_id: String = tx
                .query_row(
                    "SELECT member_id FROM organization_members
                     WHERE organization_id = ?1 AND role = 'owner' LIMIT 1",
                    params![organization_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| CoreError::runtime(format!("Could not find organization owner: {e}"), false))?
                .ok_or_else(|| CoreError::lifecycle("Organization has no owner membership."))?;
            tx.execute(
                "INSERT INTO departments (id, organization_id, name, description, created_at_ms, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    department.id,
                    department.organization_id,
                    department.name,
                    department.description,
                    timestamp_ms as i64,
                    timestamp_ms as i64
                ],
            )
            .map_err(|e| CoreError::runtime(format!("Could not create department: {e}"), false))?;
            tx.execute(
                "INSERT INTO department_members (department_id, organization_id, member_id, role, joined_at_ms)
                 VALUES (?1, ?2, ?3, 'owner', ?4)",
                params![department.id, organization_id, owner_member_id, timestamp_ms as i64],
            )
            .map_err(|e| CoreError::runtime(format!("Could not add department owner: {e}"), false))?;
            let event = append_event_to_connection(
                &tx,
                DomainEvent::DepartmentCreated {
                    department_id: department.id.clone(),
                    organization_id: department.organization_id.clone(),
                    name: department.name.clone(),
                },
                timestamp_ms,
            )?;
            tx.commit()
                .map_err(|e| CoreError::runtime(format!("Could not commit department: {e}"), false))?;
            Ok((department, event))
        })
    }

    pub fn list_departments(&self, organization_id: &str) -> Result<Vec<Department>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, organization_id, name, description, created_at_ms, updated_at_ms
                     FROM departments WHERE organization_id = ?1 ORDER BY created_at_ms, id",
                )
                .map_err(|e| {
                    CoreError::runtime(format!("Could not list departments: {e}"), false)
                })?;
            let rows = stmt
                .query_map(params![organization_id], |row| {
                    Ok(Department {
                        id: row.get(0)?,
                        organization_id: row.get(1)?,
                        name: row.get(2)?,
                        description: row.get(3)?,
                        created_at_ms: row.get::<_, i64>(4)? as u64,
                        updated_at_ms: row.get::<_, i64>(5)? as u64,
                    })
                })
                .map_err(|e| {
                    CoreError::runtime(format!("Could not query departments: {e}"), false)
                })?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| CoreError::runtime(format!("Could not read departments: {e}"), false))
        })
    }

    pub fn get_department(&self, department_id: &str) -> Result<Option<Department>, CoreError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, organization_id, name, description, created_at_ms, updated_at_ms
                 FROM departments WHERE id = ?1",
                params![department_id],
                |row| {
                    Ok(Department {
                        id: row.get(0)?,
                        organization_id: row.get(1)?,
                        name: row.get(2)?,
                        description: row.get(3)?,
                        created_at_ms: row.get::<_, i64>(4)? as u64,
                        updated_at_ms: row.get::<_, i64>(5)? as u64,
                    })
                },
            )
            .optional()
            .map_err(|e| CoreError::runtime(format!("Could not read department: {e}"), false))
        })
    }

    pub fn create_project(
        &self,
        organization_id: &str,
        department_id: Option<&str>,
        name: &str,
        description: &str,
        timestamp_ms: u64,
    ) -> Result<(Project, DomainEventEnvelope), CoreError> {
        self.insert_project(
            organization_id,
            department_id,
            name,
            description,
            None,
            timestamp_ms,
        )
    }

    /// Creates a project whose crew works in `folder`, which must be a real path without links.
    pub fn start_project(
        &self,
        draft: &ProjectDraft,
        folder: &str,
        timestamp_ms: u64,
    ) -> Result<(Project, DomainEventEnvelope), CoreError> {
        self.insert_project(
            &draft.organization_id,
            draft.department_id.as_deref(),
            &draft.name,
            &draft.description,
            Some((draft.kind, folder)),
            timestamp_ms,
        )
    }

    /// A project gets its folder once, and not while its crew is working.
    pub fn check_folder_can_be_set(&self, project_id: &str) -> Result<(), CoreError> {
        self.with_conn(|conn| folder_can_be_set(conn, project_id))
    }

    /// Saves the folder of a project that has none. It must be a real path without links.
    pub fn set_project_folder(
        &self,
        project_id: &str,
        folder: &str,
        timestamp_ms: u64,
    ) -> Result<DomainEventEnvelope, CoreError> {
        let failed = |e| CoreError::runtime(format!("Could not save the project folder: {e}"), false);
        self.with_conn_mut(|conn| {
            let tx = conn.transaction().map_err(failed)?;
            folder_can_be_set(&tx, project_id)?;
            save_project_folder(&tx, project_id, None, folder)?;
            let event = append_event_to_connection(
                &tx,
                DomainEvent::ProjectFolderSet {
                    project_id: project_id.to_owned(),
                },
                timestamp_ms,
            )?;
            tx.commit().map_err(failed)?;
            Ok(event)
        })
    }

    fn insert_project(
        &self,
        organization_id: &str,
        department_id: Option<&str>,
        name: &str,
        description: &str,
        workspace: Option<(Option<ProjectKind>, &str)>,
        timestamp_ms: u64,
    ) -> Result<(Project, DomainEventEnvelope), CoreError> {
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction()
                .map_err(|e| CoreError::runtime(format!("Could not start project transaction: {e}"), false))?;
            ensure_row_exists(&tx, "organizations", organization_id, "organization")?;
            if let Some(department_id) = department_id {
                let belongs_to_org: bool = tx
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM departments WHERE id = ?1 AND organization_id = ?2)",
                        params![department_id, organization_id],
                        |row| row.get(0),
                    )
                    .map_err(|e| CoreError::runtime(format!("Could not verify project department: {e}"), false))?;
                if !belongs_to_org {
                    return Err(CoreError::validation(
                        Some("department_id"),
                        "Department must belong to the project's organization.",
                    ));
                }
            }
            let project = Project {
                id: uuid::Uuid::new_v4().to_string(),
                organization_id: organization_id.to_owned(),
                department_id: department_id.map(str::to_owned),
                name: name.to_owned(),
                description: description.to_owned(),
                status: ProjectStatus::Active,
                context_revision: 0,
                created_at_ms: timestamp_ms,
                updated_at_ms: timestamp_ms,
                kind: workspace.and_then(|(kind, _)| kind),
                folder: workspace.map(|(_, folder)| folder.to_owned()),
            };
            let owner_member_id: String = tx
                .query_row(
                    "SELECT member_id FROM organization_members
                     WHERE organization_id = ?1 AND role = 'owner' LIMIT 1",
                    params![organization_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| CoreError::runtime(format!("Could not find organization owner: {e}"), false))?
                .ok_or_else(|| CoreError::lifecycle("Organization has no owner membership."))?;
            tx.execute(
                "INSERT INTO projects (id, organization_id, department_id, name, description, status, created_at_ms, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'active', ?6, ?7)",
                params![
                    project.id,
                    project.organization_id,
                    project.department_id,
                    project.name,
                    project.description,
                    timestamp_ms as i64,
                    timestamp_ms as i64
                ],
            )
            .map_err(|e| match e.sqlite_error_code() {
                Some(rusqlite::ErrorCode::ConstraintViolation) => CoreError::validation(
                    Some("name"),
                    "A project with that name already exists.",
                ),
                _ => CoreError::runtime(format!("Could not create project: {e}"), false),
            })?;
            if let Some((kind, folder)) = workspace {
                save_project_folder(&tx, &project.id, kind, folder)?;
            }
            tx.execute(
                "INSERT INTO project_members (project_id, organization_id, member_id, role, joined_at_ms)
                 VALUES (?1, ?2, ?3, 'owner', ?4)",
                params![project.id, organization_id, owner_member_id, timestamp_ms as i64],
            )
            .map_err(|e| CoreError::runtime(format!("Could not add project owner: {e}"), false))?;
            let event = append_event_to_connection(
                &tx,
                DomainEvent::ProjectCreated {
                    project_id: project.id.clone(),
                    organization_id: project.organization_id.clone(),
                    name: project.name.clone(),
                },
                timestamp_ms,
            )?;
            tx.commit()
                .map_err(|e| CoreError::runtime(format!("Could not commit project: {e}"), false))?;
            Ok((project, event))
        })
    }

    pub fn list_projects(&self, organization_id: &str) -> Result<Vec<Project>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT p.id, p.organization_id, p.department_id, p.name, p.description, p.status,
                            COALESCE(c.revision, 0), p.created_at_ms, p.updated_at_ms, w.kind, w.folder
                     FROM projects p LEFT JOIN project_contexts c ON c.project_id = p.id
                     LEFT JOIN project_workspaces w ON w.project_id = p.id
                     WHERE p.organization_id = ?1 ORDER BY p.updated_at_ms DESC, p.id",
                )
                .map_err(|e| CoreError::runtime(format!("Could not list projects: {e}"), false))?;
            let rows = stmt
                .query_map(params![organization_id], project_from_row)
                .map_err(|e| CoreError::runtime(format!("Could not query projects: {e}"), false))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| CoreError::runtime(format!("Could not read projects: {e}"), false))
        })
    }

    pub fn get_project(&self, project_id: &str) -> Result<Option<Project>, CoreError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT p.id, p.organization_id, p.department_id, p.name, p.description, p.status,
                        COALESCE(c.revision, 0), p.created_at_ms, p.updated_at_ms, w.kind, w.folder
                 FROM projects p LEFT JOIN project_contexts c ON c.project_id = p.id
                     LEFT JOIN project_workspaces w ON w.project_id = p.id WHERE p.id = ?1",
                params![project_id],
                project_from_row,
            )
            .optional()
            .map_err(|e| CoreError::runtime(format!("Could not read project: {e}"), false))
        })
    }

    pub fn get_project_context(&self, project_id: &str) -> Result<ProjectContext, CoreError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT p.id, COALESCE(c.revision, 0), COALESCE(c.content, ''), COALESCE(c.updated_at_ms, p.created_at_ms)
                 FROM projects p LEFT JOIN project_contexts c ON c.project_id = p.id
                     LEFT JOIN project_workspaces w ON w.project_id = p.id WHERE p.id = ?1",
                params![project_id],
                |row| {
                    Ok(ProjectContext {
                        project_id: row.get(0)?,
                        revision: row.get::<_, i64>(1)? as u64,
                        content: row.get(2)?,
                        updated_at_ms: row.get::<_, i64>(3)? as u64,
                    })
                },
            )
            .optional()
            .map_err(|e| CoreError::runtime(format!("Could not read project context: {e}"), false))?
            .ok_or_else(|| CoreError::not_found("project", project_id, "Project not found."))
        })
    }

    pub fn update_project_context(
        &self,
        project_id: &str,
        expected_revision: u64,
        content: &str,
        timestamp_ms: u64,
    ) -> Result<(ProjectContext, DomainEventEnvelope), CoreError> {
        self.with_conn_mut(|conn| {
            let tx = conn.transaction().map_err(|e| {
                CoreError::runtime(
                    format!("Could not start project context transaction: {e}"),
                    false,
                )
            })?;
            let current = tx
                .query_row(
                    "SELECT COALESCE(c.revision, 0) FROM projects p
                     LEFT JOIN project_contexts c ON c.project_id = p.id WHERE p.id = ?1",
                    params![project_id],
                    |row| row.get::<_, i64>(0),
                )
                .optional()
                .map_err(|e| {
                    CoreError::runtime(
                        format!("Could not read project context revision: {e}"),
                        false,
                    )
                })?
                .ok_or_else(|| CoreError::not_found("project", project_id, "Project not found."))?
                as u64;
            if current != expected_revision {
                return Err(CoreError::conflict(
                    "Project context changed since it was read.",
                    Some(current),
                ));
            }
            let revision = current + 1;
            tx.execute(
                "INSERT INTO project_contexts (project_id, revision, content, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(project_id) DO UPDATE SET
                    revision = excluded.revision,
                    content = excluded.content,
                    updated_at_ms = excluded.updated_at_ms",
                params![project_id, revision as i64, content, timestamp_ms as i64],
            )
            .map_err(|e| {
                CoreError::runtime(format!("Could not update project context: {e}"), false)
            })?;
            tx.execute(
                "UPDATE projects SET updated_at_ms = ?2 WHERE id = ?1",
                params![project_id, timestamp_ms as i64],
            )
            .map_err(|e| {
                CoreError::runtime(format!("Could not update project timestamp: {e}"), false)
            })?;
            let context = ProjectContext {
                project_id: project_id.to_owned(),
                revision,
                content: content.to_owned(),
                updated_at_ms: timestamp_ms,
            };
            let event = append_event_to_connection(
                &tx,
                DomainEvent::ProjectContextUpdated {
                    project_id: project_id.to_owned(),
                    revision,
                },
                timestamp_ms,
            )?;
            tx.commit().map_err(|e| {
                CoreError::runtime(format!("Could not commit project context: {e}"), false)
            })?;
            Ok((context, event))
        })
    }

    pub fn add_department_agent(
        &self,
        department_id: &str,
        agent_id: &str,
        timestamp_ms: u64,
    ) -> Result<(DepartmentParticipant, DomainEventEnvelope), CoreError> {
        self.with_conn_mut(|conn| {
            let tx = conn.transaction().map_err(|e| {
                CoreError::runtime(format!("Could not start department membership transaction: {e}"), false)
            })?;
            ensure_row_exists(&tx, "departments", department_id, "department")?;
            ensure_row_exists(&tx, "agents", agent_id, "agent")?;
            let already_member: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM department_agents WHERE department_id = ?1 AND agent_id = ?2)",
                    params![department_id, agent_id],
                    |row| row.get(0),
                )
                .map_err(|e| CoreError::runtime(format!("Could not check department membership: {e}"), false))?;
            if already_member {
                return Err(CoreError::conflict("Agent is already in this department.", None));
            }
            tx.execute(
                "INSERT INTO department_agents (department_id, agent_id, joined_at_ms) VALUES (?1, ?2, ?3)",
                params![department_id, agent_id, timestamp_ms as i64],
            )
            .map_err(|e| CoreError::runtime(format!("Could not add department agent: {e}"), false))?;
            let participant = DepartmentParticipant {
                department_id: department_id.to_owned(),
                participant_id: agent_id.to_owned(),
                participant_kind: ParticipantKind::Agent,
                role: "member".into(),
                joined_at_ms: timestamp_ms,
            };
            let event = append_event_to_connection(
                &tx,
                DomainEvent::DepartmentAgentAdded {
                    department_id: department_id.to_owned(),
                    agent_id: agent_id.to_owned(),
                },
                timestamp_ms,
            )?;
            tx.commit()
                .map_err(|e| CoreError::runtime(format!("Could not commit department membership: {e}"), false))?;
            Ok((participant, event))
        })
    }

    pub fn add_department_member(
        &self,
        department_id: &str,
        member_id: &str,
        role: &str,
        timestamp_ms: u64,
    ) -> Result<(DepartmentParticipant, DomainEventEnvelope), CoreError> {
        self.with_conn_mut(|conn| {
            let tx = conn.transaction().map_err(|e| {
                CoreError::runtime(format!("Could not start department membership transaction: {e}"), false)
            })?;
            ensure_member_in_department(&tx, department_id, member_id)?;
            let already_member: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM department_members WHERE department_id = ?1 AND member_id = ?2)",
                    params![department_id, member_id],
                    |row| row.get(0),
                )
                .map_err(|e| CoreError::runtime(format!("Could not check department membership: {e}"), false))?;
            if already_member {
                return Err(CoreError::conflict("Member is already in this department.", None));
            }
            tx.execute(
                "INSERT INTO department_members (department_id, organization_id, member_id, role, joined_at_ms)
                 SELECT ?1, organization_id, ?2, ?3, ?4 FROM departments WHERE id = ?1",
                params![department_id, member_id, role, timestamp_ms as i64],
            )
            .map_err(|e| CoreError::runtime(format!("Could not add department member: {e}"), false))?;
            let participant = DepartmentParticipant {
                department_id: department_id.to_owned(),
                participant_id: member_id.to_owned(),
                participant_kind: ParticipantKind::OrganizationMember,
                role: role.to_owned(),
                joined_at_ms: timestamp_ms,
            };
            let event = append_event_to_connection(
                &tx,
                DomainEvent::DepartmentMemberAdded {
                    department_id: department_id.to_owned(),
                    member_id: member_id.to_owned(),
                },
                timestamp_ms,
            )?;
            tx.commit()
                .map_err(|e| CoreError::runtime(format!("Could not commit department membership: {e}"), false))?;
            Ok((participant, event))
        })
    }

    pub fn add_project_agent(
        &self,
        project_id: &str,
        agent_id: &str,
        role: &str,
        timestamp_ms: u64,
    ) -> Result<(ProjectParticipant, DomainEventEnvelope), CoreError> {
        self.with_conn_mut(|conn| {
            let tx = conn.transaction().map_err(|e| {
                CoreError::runtime(format!("Could not start project membership transaction: {e}"), false)
            })?;
            ensure_row_exists(&tx, "projects", project_id, "project")?;
            ensure_row_exists(&tx, "agents", agent_id, "agent")?;
            let already_member: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM project_agents WHERE project_id = ?1 AND agent_id = ?2)",
                    params![project_id, agent_id],
                    |row| row.get(0),
                )
                .map_err(|e| CoreError::runtime(format!("Could not check project membership: {e}"), false))?;
            if already_member {
                return Err(CoreError::conflict("Agent is already in this project.", None));
            }
            tx.execute(
                "INSERT INTO project_agents (project_id, agent_id, role, joined_at_ms) VALUES (?1, ?2, ?3, ?4)",
                params![project_id, agent_id, role, timestamp_ms as i64],
            )
            .map_err(|e| CoreError::runtime(format!("Could not add project agent: {e}"), false))?;
            let participant = ProjectParticipant {
                project_id: project_id.to_owned(),
                participant_id: agent_id.to_owned(),
                participant_kind: ParticipantKind::Agent,
                role: role.to_owned(),
                joined_at_ms: timestamp_ms,
            };
            let event = append_event_to_connection(
                &tx,
                DomainEvent::ProjectAgentAdded {
                    project_id: project_id.to_owned(),
                    agent_id: agent_id.to_owned(),
                },
                timestamp_ms,
            )?;
            tx.commit()
                .map_err(|e| CoreError::runtime(format!("Could not commit project membership: {e}"), false))?;
            Ok((participant, event))
        })
    }

    pub fn add_project_member(
        &self,
        project_id: &str,
        member_id: &str,
        role: &str,
        timestamp_ms: u64,
    ) -> Result<(ProjectParticipant, DomainEventEnvelope), CoreError> {
        self.with_conn_mut(|conn| {
            let tx = conn.transaction().map_err(|e| {
                CoreError::runtime(format!("Could not start project membership transaction: {e}"), false)
            })?;
            ensure_member_in_project(&tx, project_id, member_id)?;
            let already_member: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM project_members WHERE project_id = ?1 AND member_id = ?2)",
                    params![project_id, member_id],
                    |row| row.get(0),
                )
                .map_err(|e| CoreError::runtime(format!("Could not check project membership: {e}"), false))?;
            if already_member {
                return Err(CoreError::conflict("Member is already in this project.", None));
            }
            tx.execute(
                "INSERT INTO project_members (project_id, organization_id, member_id, role, joined_at_ms)
                 SELECT ?1, organization_id, ?2, ?3, ?4 FROM projects WHERE id = ?1",
                params![project_id, member_id, role, timestamp_ms as i64],
            )
            .map_err(|e| CoreError::runtime(format!("Could not add project member: {e}"), false))?;
            let participant = ProjectParticipant {
                project_id: project_id.to_owned(),
                participant_id: member_id.to_owned(),
                participant_kind: ParticipantKind::OrganizationMember,
                role: role.to_owned(),
                joined_at_ms: timestamp_ms,
            };
            let event = append_event_to_connection(
                &tx,
                DomainEvent::ProjectMemberAdded {
                    project_id: project_id.to_owned(),
                    member_id: member_id.to_owned(),
                },
                timestamp_ms,
            )?;
            tx.commit()
                .map_err(|e| CoreError::runtime(format!("Could not commit project membership: {e}"), false))?;
            Ok((participant, event))
        })
    }

    pub fn list_department_participants(
        &self,
        department_id: &str,
    ) -> Result<Vec<DepartmentParticipant>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT department_id, agent_id AS participant_id, 'agent' AS participant_kind, 'member' AS role, joined_at_ms
                     FROM department_agents WHERE department_id = ?1
                     UNION ALL
                     SELECT department_id, member_id, 'organization_member', role, joined_at_ms
                     FROM department_members WHERE department_id = ?1
                     ORDER BY joined_at_ms, participant_id",
                )
                .map_err(|e| CoreError::runtime(format!("Could not list department participants: {e}"), false))?;
            let rows = stmt
                .query_map(params![department_id], |row| {
                    let kind: String = row.get(2)?;
                    Ok(DepartmentParticipant {
                        department_id: row.get(0)?,
                        participant_id: row.get(1)?,
                        participant_kind: match kind.as_str() {
                            "organization_member" => ParticipantKind::OrganizationMember,
                            _ => ParticipantKind::Agent,
                        },
                        role: row.get(3)?,
                        joined_at_ms: row.get::<_, i64>(4)? as u64,
                    })
                })
                .map_err(|e| CoreError::runtime(format!("Could not query department participants: {e}"), false))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| CoreError::runtime(format!("Could not read department participants: {e}"), false))
        })
    }

    pub fn list_project_participants(
        &self,
        project_id: &str,
    ) -> Result<Vec<ProjectParticipant>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT project_id, agent_id AS participant_id, 'agent' AS participant_kind, role, joined_at_ms
                     FROM project_agents WHERE project_id = ?1
                     UNION ALL
                     SELECT project_id, member_id, 'organization_member', role, joined_at_ms
                     FROM project_members WHERE project_id = ?1
                     ORDER BY joined_at_ms, participant_id",
                )
                .map_err(|e| CoreError::runtime(format!("Could not list project participants: {e}"), false))?;
            let rows = stmt
                .query_map(params![project_id], |row| {
                    let kind: String = row.get(2)?;
                    Ok(ProjectParticipant {
                        project_id: row.get(0)?,
                        participant_id: row.get(1)?,
                        participant_kind: match kind.as_str() {
                            "organization_member" => ParticipantKind::OrganizationMember,
                            _ => ParticipantKind::Agent,
                        },
                        role: row.get(3)?,
                        joined_at_ms: row.get::<_, i64>(4)? as u64,
                    })
                })
                .map_err(|e| CoreError::runtime(format!("Could not query project participants: {e}"), false))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| CoreError::runtime(format!("Could not read project participants: {e}"), false))
        })
    }
}

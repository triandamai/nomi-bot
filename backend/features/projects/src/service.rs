use foundation_auth::{WorkspacePermission, require_workspace_permission};
use foundation_core::changes::{self, Change};
use foundation_core::{AppError, RequestContext, once, parse_id};
use foundation_proto::projects::*;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::repo::{self, DepartmentRow, ProjectRow};

pub const FEATURE: &str = "projects";
const PAGE: usize = 200;
const MAX_NAME: usize = 160;

pub struct Projects {
    db: PgPool,
}

fn to_proto(row: ProjectRow) -> Project {
    Project {
        id: row.id.to_string(),
        workspace_id: row.workspace_id.to_string(),
        department_id: row.department_id,
        name: row.name,
        description: row.description,
        status: row.status,
        context_content: row.context_content,
        context_revision: row.context_revision,
        agent_ids: row.agent_ids,
        version: row.version,
        updated_at_ms: row.updated_at_ms,
    }
}

fn department_to_proto(row: DepartmentRow) -> Department {
    Department {
        id: row.id.to_string(),
        workspace_id: row.workspace_id.to_string(),
        name: row.name,
        description: row.description,
        agent_ids: row.agent_ids,
        updated_at_ms: row.updated_at_ms,
    }
}

fn clean_name(input: &str) -> Result<&str, AppError> {
    let name = input.trim();
    match name.chars().count() {
        0 => Err(AppError::invalid("name_required", "name")),
        1..=MAX_NAME => Ok(name),
        _ => Err(AppError::invalid("name_too_long", "name")),
    }
}

async fn record(tx: &mut PgConnection, row: &ProjectRow) -> Result<(), AppError> {
    changes::record(
        tx,
        Change {
            workspace_id: row.workspace_id,
            feature: FEATURE,
            entity_id: row.id,
            version: row.version,
            deleted: row.deleted,
        },
    )
    .await
}

async fn find_mine(tx: &mut PgConnection, me: Uuid, id: &str) -> Result<ProjectRow, AppError> {
    let row = repo::lock(&mut *tx, parse_id(id)?).await?;
    require_workspace_permission(tx, me, row.workspace_id, WorkspacePermission::WriteData).await?;
    Ok(row)
}

impl Projects {
    pub fn new(db: PgPool) -> Self {
        Self { db }
    }

    pub(crate) async fn erase_deleted(&self) -> Result<(), AppError> {
        repo::erase_deleted(&self.db).await
    }
}

impl ProjectsHandler for Projects {
    type Context = RequestContext;
    type Error = AppError;

    async fn create(&self, ctx: &RequestContext, request: CreateProject) -> Result<Project, AppError> {
        let me = ctx.user()?.user_id;
        let id = parse_id(&request.id)?;
        let workspace_id = parse_id(&request.workspace_id)?;
        let name = clean_name(&request.name)?;
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            if let Some(row) = repo::insert(
                &mut *tx,
                id,
                workspace_id,
                request.department_id.as_deref(),
                name,
                request.description.trim(),
                request.context_content.as_deref().unwrap_or(""),
                &request.agent_ids,
            )
            .await?
            {
                record(tx, &row).await?;
                return Ok(to_proto(row));
            }
            match find_mine(tx, me, &request.id).await {
                Ok(row) if row.workspace_id != workspace_id => Err(AppError::Conflict("id_taken")),
                Ok(row) if row.deleted => Err(AppError::Conflict("deleted")),
                Ok(row) => Ok(to_proto(row)),
                Err(AppError::NotFound) => Err(AppError::Conflict("id_taken")),
                Err(err) => Err(err),
            }
        })
        .await
    }

    async fn update(&self, ctx: &RequestContext, request: UpdateProject) -> Result<Project, AppError> {
        let me = ctx.user()?.user_id;
        let name = request.name.as_deref().map(clean_name).transpose()?;
        once(&self.db, ctx, async |tx| {
            let current = find_mine(tx, me, &request.id).await?;
            if current.deleted {
                return Err(AppError::Conflict("deleted"));
            }
            if current.version != request.base_version {
                return Err(AppError::Conflict("version_conflict"));
            }
            let row = repo::update(
                &mut *tx,
                current.id,
                name,
                request.description.as_deref(),
                request.status.as_deref(),
                request.context_content.as_deref(),
            )
            .await?;
            record(tx, &row).await?;
            Ok(to_proto(row))
        })
        .await
    }

    async fn delete(&self, ctx: &RequestContext, request: DeleteProject) -> Result<DeletedProject, AppError> {
        let me = ctx.user()?.user_id;
        once(&self.db, ctx, async |tx| {
            let mut row = find_mine(tx, me, &request.id).await?;
            if !row.deleted {
                row = repo::set_deleted(&mut *tx, row.id, true).await?;
                record(tx, &row).await?;
            }
            Ok(DeletedProject {
                id: row.id.to_string(),
                version: row.version,
            })
        })
        .await
    }

    async fn restore(&self, ctx: &RequestContext, request: RestoreProject) -> Result<Project, AppError> {
        let me = ctx.user()?.user_id;
        once(&self.db, ctx, async |tx| {
            let mut row = find_mine(tx, me, &request.id).await?;
            if row.erased {
                return Err(AppError::Conflict("deleted"));
            }
            if row.deleted {
                row = repo::set_deleted(&mut *tx, row.id, false).await?;
                record(tx, &row).await?;
            }
            Ok(to_proto(row))
        })
        .await
    }

    async fn create_department(
        &self,
        ctx: &RequestContext,
        request: CreateDepartmentRequest,
    ) -> Result<Department, AppError> {
        let me = ctx.user()?.user_id;
        let id = parse_id(&request.id)?;
        let workspace_id = parse_id(&request.workspace_id)?;
        let name = clean_name(&request.name)?;
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            let row = repo::insert_department(
                &mut *tx,
                id,
                workspace_id,
                name,
                request.description.trim(),
                &request.agent_ids,
            )
            .await?;
            Ok(department_to_proto(row))
        })
        .await
    }

    async fn list_departments(
        &self,
        ctx: &RequestContext,
        request: ListDepartmentsRequest,
    ) -> Result<DepartmentList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let rows = repo::list_departments(&self.db, workspace_id).await?;
        Ok(DepartmentList {
            items: rows.into_iter().map(department_to_proto).collect(),
        })
    }

    async fn install_reference(
        &self,
        ctx: &RequestContext,
        request: InstallReferenceRequest,
    ) -> Result<Project, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        let name = clean_name(&request.name)?;
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            let project_id = Uuid::now_v7();
            let row = repo::insert(
                &mut *tx,
                project_id,
                workspace_id,
                None,
                name,
                "Example project showing plans, tasks, crew coordination, and Studio deliverables.",
                "Starter project context.",
                &[],
            )
            .await?
            .ok_or(AppError::Conflict("id_taken"))?;
            record(tx, &row).await?;
            Ok(to_proto(row))
        })
        .await
    }

    async fn assign_work(&self, ctx: &RequestContext, request: AssignWorkRequest) -> Result<WorkAssigned, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        let instruction = request.instruction.trim();
        if instruction.is_empty() {
            return Err(AppError::invalid("instruction_required", "instruction"));
        }
        once(&self.db, ctx, async |tx| {
            let project = find_mine(tx, me, &request.project_id).await?;
            if project.workspace_id != workspace_id || project.deleted {
                return Err(AppError::NotFound);
            }
            let plan_task_id = Uuid::now_v7();
            let job_id = Uuid::now_v7();
            let title: String = instruction.chars().take(120).collect();
            repo::insert_task_and_job(
                tx,
                plan_task_id,
                job_id,
                workspace_id,
                &project.id.to_string(),
                &title,
                instruction,
                true,
            )
            .await?;
            changes::record(
                tx,
                Change {
                    workspace_id,
                    feature: "tasks",
                    entity_id: plan_task_id,
                    version: 1,
                    deleted: false,
                },
            )
            .await?;
            changes::record(
                tx,
                Change {
                    workspace_id,
                    feature: "runtimes",
                    entity_id: job_id,
                    version: 1,
                    deleted: false,
                },
            )
            .await?;
            Ok(WorkAssigned {
                plan_task_id: plan_task_id.to_string(),
                subtasks_created: 1,
            })
        })
        .await
    }

    async fn get(&self, ctx: &RequestContext, request: GetProjects) -> Result<ProjectList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        if request.ids.len() > PAGE {
            return Err(AppError::invalid("too_many", "ids"));
        }
        let ids: Vec<Uuid> = request.ids.iter().filter_map(|id| id.parse().ok()).collect();
        let rows = repo::get(&self.db, workspace_id, &ids).await?;
        Ok(ProjectList {
            items: rows.into_iter().map(to_proto).collect(),
            more: false,
        })
    }

    async fn list(&self, ctx: &RequestContext, request: ListProjects) -> Result<ProjectList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let after = request.after_id.as_deref().map(parse_id).transpose()?;
        let search = request.search.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let mut rows = repo::list(&self.db, workspace_id, search, after, PAGE as i64 + 1).await?;
        let more = rows.len() > PAGE;
        rows.truncate(PAGE);
        Ok(ProjectList {
            items: rows.into_iter().map(to_proto).collect(),
            more,
        })
    }
}

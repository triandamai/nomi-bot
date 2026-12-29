use async_trait::async_trait;
use foundation_engine::{Answer, Context, Feature, Page, Result, SdkError, ServerRecord, Stored, now_ms};
use foundation_proto::projects::*;
use prost::Message;

pub struct Projects;

impl Stored for Projects {
    type Record = Project;
    const FEATURE: &'static str = "projects";

    fn id(r: &Project) -> &str {
        &r.id
    }
    fn workspace_id(r: &Project) -> &str {
        &r.workspace_id
    }
    fn version(r: &Project) -> i64 {
        r.version
    }
    fn set_version(r: &mut Project, version: i64) {
        r.version = version;
    }
}

fn check_name(name: &str) -> Result<String> {
    let name = name.trim();
    match name.chars().count() {
        0 => Err(SdkError::invalid("name_required", "name")),
        1..=160 => Ok(name.into()),
        _ => Err(SdkError::invalid("name_too_long", "name")),
    }
}

impl ProjectsHandler for Projects {
    type Context = Context;
    type Error = SdkError;

    async fn create(&self, ctx: &Context, request: CreateProject) -> Result<Project> {
        let name = check_name(&request.name)?;
        let record = Project {
            id: request.id.clone(),
            workspace_id: request.workspace_id.clone(),
            department_id: request.department_id.clone(),
            name,
            description: request.description.trim().into(),
            status: "active".into(),
            context_content: request.context_content.clone().unwrap_or_default(),
            context_revision: 1,
            agent_ids: request.agent_ids.clone(),
            version: 0,
            updated_at_ms: now_ms(),
        };
        ctx.records::<Self>().create(record, "Create", &request)
    }

    async fn update(&self, ctx: &Context, request: UpdateProject) -> Result<Project> {
        let name = request.name.as_deref().map(check_name).transpose()?;
        let edit = |r: &mut Project| {
            if let Some(n) = name {
                r.name = n;
            }
            if let Some(v) = &request.description {
                r.description = v.clone();
            }
            if let Some(v) = &request.status {
                r.status = v.clone();
            }
            if let Some(v) = &request.context_content {
                r.context_content = v.clone();
                r.context_revision += 1;
            }
            r.updated_at_ms = now_ms();
        };
        ctx.records::<Self>()
            .update(&request.id, request.base_version, "Update", edit, |base_version| {
                UpdateProject {
                    base_version,
                    ..request.clone()
                }
            })
    }

    async fn delete(&self, ctx: &Context, request: DeleteProject) -> Result<DeletedProject> {
        let version = ctx.records::<Self>().delete(&request.id, "Delete", &request)?;
        Ok(DeletedProject {
            id: request.id,
            version,
        })
    }

    async fn restore(&self, ctx: &Context, request: RestoreProject) -> Result<Project> {
        if let Some(r) = ctx.records::<Self>().restore(&request.id, "Restore", &request)? {
            return Ok(r);
        }
        ctx.remote(Self::FEATURE, "Restore", &request).await
    }

    async fn create_department(&self, ctx: &Context, request: CreateDepartmentRequest) -> Result<Department> {
        ctx.remote(Self::FEATURE, "CreateDepartment", &request).await
    }

    async fn list_departments(&self, ctx: &Context, request: ListDepartmentsRequest) -> Result<DepartmentList> {
        ctx.remote(Self::FEATURE, "ListDepartments", &request).await
    }

    async fn install_reference(&self, ctx: &Context, request: InstallReferenceRequest) -> Result<Project> {
        ctx.remote(Self::FEATURE, "InstallReference", &request).await
    }

    async fn assign_work(&self, ctx: &Context, request: AssignWorkRequest) -> Result<WorkAssigned> {
        ctx.remote(Self::FEATURE, "AssignWork", &request).await
    }

    async fn get(&self, ctx: &Context, request: GetProjects) -> Result<ProjectList> {
        let found: Result<Vec<Option<Project>>> = request.ids.iter().map(|id| ctx.records::<Self>().find(id)).collect();
        let items = found?
            .into_iter()
            .flatten()
            .filter(|r| r.workspace_id == request.workspace_id)
            .collect();
        Ok(ProjectList { items, more: false })
    }

    async fn list(&self, ctx: &Context, request: ListProjects) -> Result<ProjectList> {
        let mut items = ctx.records::<Self>().list(&request.workspace_id)?;
        let search = request.search.unwrap_or_default().trim().to_lowercase();
        if !search.is_empty() {
            items.retain(|r| r.name.to_lowercase().contains(&search) || r.description.to_lowercase().contains(&search));
        }
        items.sort_by(|a, b| (b.updated_at_ms, &b.id).cmp(&(a.updated_at_ms, &a.id)));
        Ok(ProjectList { items, more: false })
    }
}

#[async_trait]
impl Feature for Projects {
    fn name(&self) -> &'static str {
        Self::FEATURE
    }

    async fn call(&self, ctx: &Context, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>> {
        self.dispatch(ctx, method, payload).await
    }

    fn get(&self, workspace_id: &str, ids: Vec<String>) -> Vec<u8> {
        GetProjects {
            workspace_id: workspace_id.into(),
            ids,
        }
        .encode_to_vec()
    }

    fn list(&self, workspace_id: &str, after_id: Option<String>) -> Vec<u8> {
        ListProjects {
            workspace_id: workspace_id.into(),
            search: None,
            after_id,
        }
        .encode_to_vec()
    }

    fn read_page(&self, answer: &[u8]) -> Result<Page> {
        let list = ProjectList::decode(answer)?;
        Ok(Page {
            records: list.items.iter().map(ServerRecord::new::<Self>).collect(),
            more: list.more,
        })
    }

    fn read_answer(&self, method: &str, answer: &[u8]) -> Result<Answer> {
        Ok(match method {
            "Delete" => Answer::Deleted {
                version: DeletedProject::decode(answer)?.version,
            },
            _ => Answer::Saved(ServerRecord::new::<Self>(&Project::decode(answer)?)),
        })
    }

    fn rebase(&self, method: &str, payload: &[u8], version: i64) -> Result<Option<Vec<u8>>> {
        if method != "Update" {
            return Ok(None);
        }
        let request = UpdateProject {
            base_version: version,
            ..UpdateProject::decode(payload)?
        };
        Ok(Some(request.encode_to_vec()))
    }
}

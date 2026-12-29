use async_trait::async_trait;
use foundation_engine::{Answer, Context, Feature, Page, Result, SdkError, ServerRecord, Stored, now_ms};
use foundation_proto::tasks::*;
use prost::Message;

pub struct Tasks;

impl Stored for Tasks {
    type Record = Task;
    const FEATURE: &'static str = "tasks";

    fn id(r: &Task) -> &str {
        &r.id
    }
    fn workspace_id(r: &Task) -> &str {
        &r.workspace_id
    }
    fn version(r: &Task) -> i64 {
        r.version
    }
    fn set_version(r: &mut Task, version: i64) {
        r.version = version;
    }
}

impl TasksHandler for Tasks {
    type Context = Context;
    type Error = SdkError;

    async fn create(&self, ctx: &Context, request: CreateTask) -> Result<Task> {
        let title = request.title.trim();
        if title.is_empty() {
            return Err(SdkError::invalid("title_required", "title"));
        }
        let record = Task {
            id: request.id.clone(),
            workspace_id: request.workspace_id.clone(),
            project_id: request.project_id.trim().into(),
            parent_task_id: request.parent_task_id.clone(),
            title: title.into(),
            description: request.description.trim().into(),
            status: "pending".into(),
            priority: if request.priority.is_empty() {
                "normal".into()
            } else {
                request.priority.clone()
            },
            assignee_kind: request.assignee_kind.clone(),
            assignee_id: request.assignee_id.clone(),
            depends_on_task_ids: request.depends_on_task_ids.clone(),
            is_plan: request.is_plan,
            version: 0,
            updated_at_ms: now_ms(),
        };
        ctx.records::<Self>().create(record, "Create", &request)
    }

    async fn update(&self, ctx: &Context, request: UpdateTask) -> Result<Task> {
        let edit = |r: &mut Task| {
            if let Some(v) = &request.title {
                r.title = v.trim().into();
            }
            if let Some(v) = &request.description {
                r.description = v.clone();
            }
            if let Some(v) = &request.status {
                r.status = v.clone();
            }
            if let Some(v) = &request.priority {
                r.priority = v.clone();
            }
            if request.assignee_kind.is_some() {
                r.assignee_kind = request.assignee_kind.clone();
            }
            if request.assignee_id.is_some() {
                r.assignee_id = request.assignee_id.clone();
            }
            r.updated_at_ms = now_ms();
        };
        ctx.records::<Self>()
            .update(&request.id, request.base_version, "Update", edit, |base_version| {
                UpdateTask {
                    base_version,
                    ..request.clone()
                }
            })
    }

    async fn delete(&self, ctx: &Context, request: DeleteTask) -> Result<DeletedTask> {
        let version = ctx.records::<Self>().delete(&request.id, "Delete", &request)?;
        Ok(DeletedTask {
            id: request.id,
            version,
        })
    }

    async fn restore(&self, ctx: &Context, request: RestoreTask) -> Result<Task> {
        if let Some(r) = ctx.records::<Self>().restore(&request.id, "Restore", &request)? {
            return Ok(r);
        }
        ctx.remote(Self::FEATURE, "Restore", &request).await
    }

    async fn start_plan(&self, ctx: &Context, request: StartPlanRequest) -> Result<Task> {
        ctx.remote(Self::FEATURE, "StartPlan", &request).await
    }

    async fn get(&self, ctx: &Context, request: GetTasks) -> Result<TaskList> {
        let found: Result<Vec<Option<Task>>> = request.ids.iter().map(|id| ctx.records::<Self>().find(id)).collect();
        let items = found?
            .into_iter()
            .flatten()
            .filter(|r| r.workspace_id == request.workspace_id)
            .collect();
        Ok(TaskList { items, more: false })
    }

    async fn list(&self, ctx: &Context, request: ListTasks) -> Result<TaskList> {
        let mut items = ctx.records::<Self>().list(&request.workspace_id)?;
        if let Some(project_id) = request.project_id.as_deref().filter(|s| !s.is_empty()) {
            items.retain(|r| r.project_id == project_id);
        }
        items.sort_by(|a, b| (b.updated_at_ms, &b.id).cmp(&(a.updated_at_ms, &a.id)));
        Ok(TaskList { items, more: false })
    }
}

#[async_trait]
impl Feature for Tasks {
    fn name(&self) -> &'static str {
        Self::FEATURE
    }

    async fn call(&self, ctx: &Context, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>> {
        self.dispatch(ctx, method, payload).await
    }

    fn get(&self, workspace_id: &str, ids: Vec<String>) -> Vec<u8> {
        GetTasks {
            workspace_id: workspace_id.into(),
            ids,
        }
        .encode_to_vec()
    }

    fn list(&self, workspace_id: &str, after_id: Option<String>) -> Vec<u8> {
        ListTasks {
            workspace_id: workspace_id.into(),
            project_id: None,
            after_id,
        }
        .encode_to_vec()
    }

    fn read_page(&self, answer: &[u8]) -> Result<Page> {
        let list = TaskList::decode(answer)?;
        Ok(Page {
            records: list.items.iter().map(ServerRecord::new::<Self>).collect(),
            more: list.more,
        })
    }

    fn read_answer(&self, method: &str, answer: &[u8]) -> Result<Answer> {
        Ok(match method {
            "Delete" => Answer::Deleted {
                version: DeletedTask::decode(answer)?.version,
            },
            _ => Answer::Saved(ServerRecord::new::<Self>(&Task::decode(answer)?)),
        })
    }

    fn rebase(&self, method: &str, payload: &[u8], version: i64) -> Result<Option<Vec<u8>>> {
        if method != "Update" {
            return Ok(None);
        }
        let request = UpdateTask {
            base_version: version,
            ..UpdateTask::decode(payload)?
        };
        Ok(Some(request.encode_to_vec()))
    }
}

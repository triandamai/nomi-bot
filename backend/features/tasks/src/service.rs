use foundation_auth::{WorkspacePermission, require_workspace_permission};
use foundation_core::changes::{self, Change};
use foundation_core::{AppError, RequestContext, once, parse_id};
use foundation_proto::tasks::*;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::repo::{self, NewTask, TaskRow};

pub const FEATURE: &str = "tasks";
const PAGE: usize = 200;

pub struct Tasks {
    db: PgPool,
}

fn to_proto(row: TaskRow) -> Task {
    Task {
        id: row.id.to_string(),
        workspace_id: row.workspace_id.to_string(),
        project_id: row.project_id,
        parent_task_id: row.parent_task_id,
        title: row.title,
        description: row.description,
        status: row.status,
        priority: row.priority,
        assignee_kind: row.assignee_kind,
        assignee_id: row.assignee_id,
        depends_on_task_ids: row.depends_on_task_ids,
        is_plan: row.is_plan,
        version: row.version,
        updated_at_ms: row.updated_at_ms,
    }
}

fn clean_title(input: &str) -> Result<&str, AppError> {
    let title = input.trim();
    if title.is_empty() {
        return Err(AppError::invalid("title_required", "title"));
    }
    if title.chars().count() > 200 {
        return Err(AppError::invalid("title_too_long", "title"));
    }
    Ok(title)
}

async fn record(tx: &mut PgConnection, row: &TaskRow) -> Result<(), AppError> {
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

async fn find_mine(tx: &mut PgConnection, me: Uuid, id: &str) -> Result<TaskRow, AppError> {
    let row = repo::lock(&mut *tx, parse_id(id)?).await?;
    require_workspace_permission(tx, me, row.workspace_id, WorkspacePermission::WriteData).await?;
    Ok(row)
}

impl Tasks {
    pub fn new(db: PgPool) -> Self {
        Self { db }
    }

    pub(crate) async fn erase_deleted(&self) -> Result<(), AppError> {
        repo::erase_deleted(&self.db).await
    }
}

impl TasksHandler for Tasks {
    type Context = RequestContext;
    type Error = AppError;

    async fn create(&self, ctx: &RequestContext, request: CreateTask) -> Result<Task, AppError> {
        let me = ctx.user()?.user_id;
        let id = parse_id(&request.id)?;
        let workspace_id = parse_id(&request.workspace_id)?;
        let title = clean_title(&request.title)?;
        if request.project_id.trim().is_empty() {
            return Err(AppError::invalid("project_required", "project_id"));
        }
        let priority = if request.priority.trim().is_empty() {
            "normal"
        } else {
            request.priority.trim()
        };
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            if let Some(row) = repo::insert(
                &mut *tx,
                NewTask {
                    id,
                    workspace_id,
                    project_id: request.project_id.trim(),
                    parent_task_id: request.parent_task_id.as_deref(),
                    title,
                    description: request.description.trim(),
                    priority,
                    assignee_kind: request.assignee_kind.as_deref(),
                    assignee_id: request.assignee_id.as_deref(),
                    depends_on_task_ids: &request.depends_on_task_ids,
                    is_plan: request.is_plan,
                },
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

    async fn update(&self, ctx: &RequestContext, request: UpdateTask) -> Result<Task, AppError> {
        let me = ctx.user()?.user_id;
        let title = request.title.as_deref().map(clean_title).transpose()?;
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
                title,
                request.description.as_deref(),
                request.status.as_deref(),
                request.priority.as_deref(),
                request.assignee_kind.as_deref(),
                request.assignee_id.as_deref(),
            )
            .await?;
            record(tx, &row).await?;
            Ok(to_proto(row))
        })
        .await
    }

    async fn delete(&self, ctx: &RequestContext, request: DeleteTask) -> Result<DeletedTask, AppError> {
        let me = ctx.user()?.user_id;
        once(&self.db, ctx, async |tx| {
            let mut row = find_mine(tx, me, &request.id).await?;
            if !row.deleted {
                row = repo::set_deleted(&mut *tx, row.id, true).await?;
                record(tx, &row).await?;
            }
            Ok(DeletedTask {
                id: row.id.to_string(),
                version: row.version,
            })
        })
        .await
    }

    async fn restore(&self, ctx: &RequestContext, request: RestoreTask) -> Result<Task, AppError> {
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

    async fn start_plan(&self, ctx: &RequestContext, request: StartPlanRequest) -> Result<Task, AppError> {
        let me = ctx.user()?.user_id;
        once(&self.db, ctx, async |tx| {
            let current = find_mine(tx, me, &request.id).await?;
            if current.deleted {
                return Err(AppError::Conflict("deleted"));
            }
            let row = repo::update(&mut *tx, current.id, None, None, Some("in_progress"), None, None, None).await?;
            let job_id = Uuid::now_v7();
            let payload = serde_json::json!({
                "task_id": row.id.to_string(),
                "project_id": row.project_id,
            })
            .to_string();
            repo::enqueue_task_job(
                &mut *tx,
                job_id,
                row.workspace_id,
                &row.id.to_string(),
                &row.description,
                &payload,
            )
            .await?;
            changes::record(
                tx,
                Change {
                    workspace_id: row.workspace_id,
                    feature: "runtimes",
                    entity_id: job_id,
                    version: 1,
                    deleted: false,
                },
            )
            .await?;
            record(tx, &row).await?;
            Ok(to_proto(row))
        })
        .await
    }

    async fn get(&self, ctx: &RequestContext, request: GetTasks) -> Result<TaskList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        if request.ids.len() > PAGE {
            return Err(AppError::invalid("too_many", "ids"));
        }
        let ids: Vec<Uuid> = request.ids.iter().filter_map(|id| id.parse().ok()).collect();
        let rows = repo::get(&self.db, workspace_id, &ids).await?;
        Ok(TaskList {
            items: rows.into_iter().map(to_proto).collect(),
            more: false,
        })
    }

    async fn list(&self, ctx: &RequestContext, request: ListTasks) -> Result<TaskList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let after = request.after_id.as_deref().map(parse_id).transpose()?;
        let project = request.project_id.as_deref().filter(|s| !s.is_empty());
        let mut rows = repo::list(&self.db, workspace_id, project, after, PAGE as i64 + 1).await?;
        let more = rows.len() > PAGE;
        rows.truncate(PAGE);
        Ok(TaskList {
            items: rows.into_iter().map(to_proto).collect(),
            more,
        })
    }
}

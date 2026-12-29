use foundation_auth::{WorkspacePermission, require_workspace_permission};
use foundation_core::changes::{self, Change};
use foundation_core::{AppError, RequestContext, once, parse_id};
use foundation_proto::messages::*;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::repo::{self, MessageRow, NewMessage};

pub const FEATURE: &str = "messages";
const PAGE: usize = 200;
const MAX_TEXT: usize = 32_000;

pub struct Messages {
    db: PgPool,
}

fn to_proto(row: MessageRow) -> ChatMessage {
    ChatMessage {
        id: row.id.to_string(),
        workspace_id: row.workspace_id.to_string(),
        conversation_id: row.conversation_id,
        thread_id: row.thread_id,
        role: row.role,
        sender_name: row.sender_name,
        sender_agent_id: row.sender_agent_id,
        text: row.text,
        blocks_json: row.blocks_json,
        attachment_file_ids: row.attachment_file_ids,
        version: row.version,
        updated_at_ms: row.updated_at_ms,
    }
}

async fn record(tx: &mut PgConnection, row: &MessageRow) -> Result<(), AppError> {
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

async fn find_mine(tx: &mut PgConnection, me: Uuid, id: &str) -> Result<MessageRow, AppError> {
    let row = repo::lock(&mut *tx, parse_id(id)?).await?;
    require_workspace_permission(tx, me, row.workspace_id, WorkspacePermission::WriteData).await?;
    Ok(row)
}

impl Messages {
    pub fn new(db: PgPool) -> Self {
        Self { db }
    }

    pub(crate) async fn erase_deleted(&self) -> Result<(), AppError> {
        repo::erase_deleted(&self.db).await
    }
}

impl MessagesHandler for Messages {
    type Context = RequestContext;
    type Error = AppError;

    async fn create(&self, ctx: &RequestContext, request: CreateMessage) -> Result<ChatMessage, AppError> {
        let me = ctx.user()?.user_id;
        let id = parse_id(&request.id)?;
        let workspace_id = parse_id(&request.workspace_id)?;
        if request.conversation_id.trim().is_empty() {
            return Err(AppError::invalid("conversation_required", "conversation_id"));
        }
        if request.text.chars().count() > MAX_TEXT {
            return Err(AppError::invalid("text_too_long", "text"));
        }
        if request.text.trim().is_empty() && request.attachment_file_ids.is_empty() {
            return Err(AppError::invalid("text_required", "text"));
        }
        let role = if request.role.trim().is_empty() {
            "user"
        } else {
            request.role.trim()
        };
        let blocks = request.blocks_json.as_deref().unwrap_or("[]");
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            if let Some(row) = repo::insert(
                &mut *tx,
                NewMessage {
                    id,
                    workspace_id,
                    conversation_id: request.conversation_id.trim(),
                    thread_id: request.thread_id.trim(),
                    role,
                    sender_name: request.sender_name.trim(),
                    sender_agent_id: request.sender_agent_id.as_deref(),
                    text: &request.text,
                    blocks_json: blocks,
                    attachment_file_ids: &request.attachment_file_ids,
                },
            )
            .await?
            {
                if request.dispatch && role == "user" {
                    let job_id = Uuid::now_v7();
                    let payload = serde_json::json!({
                        "message_id": row.id.to_string(),
                        "conversation_id": row.conversation_id,
                        "thread_id": row.thread_id,
                        "attachment_file_ids": row.attachment_file_ids,
                    })
                    .to_string();
                    repo::enqueue_chat_job(
                        &mut *tx,
                        job_id,
                        workspace_id,
                        &row.conversation_id,
                        &row.text,
                        &payload,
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
                }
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

    async fn update(&self, ctx: &RequestContext, request: UpdateMessage) -> Result<ChatMessage, AppError> {
        let me = ctx.user()?.user_id;
        if request.text.as_deref().is_some_and(|t| t.chars().count() > MAX_TEXT) {
            return Err(AppError::invalid("text_too_long", "text"));
        }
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
                request.text.as_deref(),
                request.blocks_json.as_deref(),
            )
            .await?;
            record(tx, &row).await?;
            Ok(to_proto(row))
        })
        .await
    }

    async fn delete(&self, ctx: &RequestContext, request: DeleteMessage) -> Result<DeletedMessage, AppError> {
        let me = ctx.user()?.user_id;
        once(&self.db, ctx, async |tx| {
            let mut row = find_mine(tx, me, &request.id).await?;
            if !row.deleted {
                row = repo::set_deleted(&mut *tx, row.id, true).await?;
                record(tx, &row).await?;
            }
            Ok(DeletedMessage {
                id: row.id.to_string(),
                version: row.version,
            })
        })
        .await
    }

    async fn restore(&self, ctx: &RequestContext, request: RestoreMessage) -> Result<ChatMessage, AppError> {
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

    async fn stop(&self, ctx: &RequestContext, request: StopConversation) -> Result<Stopped, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            let cancelled =
                repo::cancel_conversation_jobs(&mut *tx, workspace_id, request.conversation_id.trim()).await?;
            for job_id in &cancelled {
                changes::record(
                    tx,
                    Change {
                        workspace_id,
                        feature: "runtimes",
                        entity_id: *job_id,
                        version: 2,
                        deleted: false,
                    },
                )
                .await?;
            }
            Ok(Stopped {
                cancelled_jobs: cancelled.len() as i32,
            })
        })
        .await
    }

    async fn get(&self, ctx: &RequestContext, request: GetMessages) -> Result<MessageList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        if request.ids.len() > PAGE {
            return Err(AppError::invalid("too_many", "ids"));
        }
        let ids: Vec<Uuid> = request.ids.iter().filter_map(|id| id.parse().ok()).collect();
        let rows = repo::get(&self.db, workspace_id, &ids).await?;
        Ok(MessageList {
            items: rows.into_iter().map(to_proto).collect(),
            more: false,
        })
    }

    async fn list(&self, ctx: &RequestContext, request: ListMessages) -> Result<MessageList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let after = request.after_id.as_deref().map(parse_id).transpose()?;
        let conversation = request.conversation_id.as_deref().filter(|s| !s.is_empty());
        let thread = request.thread_id.as_deref().filter(|s| !s.is_empty());
        let mut rows = repo::list(&self.db, workspace_id, conversation, thread, after, PAGE as i64 + 1).await?;
        let more = rows.len() > PAGE;
        rows.truncate(PAGE);
        Ok(MessageList {
            items: rows.into_iter().map(to_proto).collect(),
            more,
        })
    }
}

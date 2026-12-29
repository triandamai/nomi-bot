mod drafts;

use async_trait::async_trait;
use foundation_engine::{Answer, Context, Feature, Page, Result, SdkError, ServerRecord, Stored, now_ms};
use foundation_proto::messages::*;
use prost::Message;

pub use drafts::ChatDrafts;

pub struct Messages;

impl Stored for Messages {
    type Record = ChatMessage;
    const FEATURE: &'static str = "messages";

    fn id(r: &ChatMessage) -> &str {
        &r.id
    }
    fn workspace_id(r: &ChatMessage) -> &str {
        &r.workspace_id
    }
    fn version(r: &ChatMessage) -> i64 {
        r.version
    }
    fn set_version(r: &mut ChatMessage, version: i64) {
        r.version = version;
    }
}

impl MessagesHandler for Messages {
    type Context = Context;
    type Error = SdkError;

    async fn create(&self, ctx: &Context, request: CreateMessage) -> Result<ChatMessage> {
        if request.text.trim().is_empty() && request.attachment_file_ids.is_empty() {
            return Err(SdkError::invalid("text_required", "text"));
        }
        let record = ChatMessage {
            id: request.id.clone(),
            workspace_id: request.workspace_id.clone(),
            conversation_id: request.conversation_id.trim().into(),
            thread_id: request.thread_id.trim().into(),
            role: if request.role.trim().is_empty() {
                "user".into()
            } else {
                request.role.trim().into()
            },
            sender_name: request.sender_name.trim().into(),
            sender_agent_id: request.sender_agent_id.clone(),
            text: request.text.clone(),
            blocks_json: request.blocks_json.clone().unwrap_or_else(|| "[]".into()),
            attachment_file_ids: request.attachment_file_ids.clone(),
            version: 0,
            updated_at_ms: now_ms(),
        };
        ctx.records::<Self>().create(record, "Create", &request)
    }

    async fn update(&self, ctx: &Context, request: UpdateMessage) -> Result<ChatMessage> {
        let edit = |r: &mut ChatMessage| {
            if let Some(v) = &request.text {
                r.text = v.clone();
            }
            if let Some(v) = &request.blocks_json {
                r.blocks_json = v.clone();
            }
            r.updated_at_ms = now_ms();
        };
        ctx.records::<Self>()
            .update(&request.id, request.base_version, "Update", edit, |base_version| {
                UpdateMessage {
                    base_version,
                    ..request.clone()
                }
            })
    }

    async fn delete(&self, ctx: &Context, request: DeleteMessage) -> Result<DeletedMessage> {
        let version = ctx.records::<Self>().delete(&request.id, "Delete", &request)?;
        Ok(DeletedMessage {
            id: request.id,
            version,
        })
    }

    async fn restore(&self, ctx: &Context, request: RestoreMessage) -> Result<ChatMessage> {
        if let Some(r) = ctx.records::<Self>().restore(&request.id, "Restore", &request)? {
            return Ok(r);
        }
        ctx.remote(Self::FEATURE, "Restore", &request).await
    }

    async fn stop(&self, ctx: &Context, request: StopConversation) -> Result<Stopped> {
        ctx.remote(Self::FEATURE, "Stop", &request).await
    }

    async fn get(&self, ctx: &Context, request: GetMessages) -> Result<MessageList> {
        let found: Result<Vec<Option<ChatMessage>>> =
            request.ids.iter().map(|id| ctx.records::<Self>().find(id)).collect();
        let items = found?
            .into_iter()
            .flatten()
            .filter(|r| r.workspace_id == request.workspace_id)
            .collect();
        Ok(MessageList { items, more: false })
    }

    async fn list(&self, ctx: &Context, request: ListMessages) -> Result<MessageList> {
        let mut items = ctx.records::<Self>().list(&request.workspace_id)?;
        if let Some(conv) = request.conversation_id.as_deref().filter(|s| !s.is_empty()) {
            items.retain(|r| r.conversation_id == conv);
        }
        if let Some(thread) = request.thread_id.as_deref().filter(|s| !s.is_empty()) {
            items.retain(|r| r.thread_id == thread);
        }
        items.sort_by(|a, b| (a.updated_at_ms, &a.id).cmp(&(b.updated_at_ms, &b.id)));
        Ok(MessageList { items, more: false })
    }
}

#[async_trait]
impl Feature for Messages {
    fn name(&self) -> &'static str {
        Self::FEATURE
    }

    async fn call(&self, ctx: &Context, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>> {
        self.dispatch(ctx, method, payload).await
    }

    fn get(&self, workspace_id: &str, ids: Vec<String>) -> Vec<u8> {
        GetMessages {
            workspace_id: workspace_id.into(),
            ids,
        }
        .encode_to_vec()
    }

    fn list(&self, workspace_id: &str, after_id: Option<String>) -> Vec<u8> {
        ListMessages {
            workspace_id: workspace_id.into(),
            conversation_id: None,
            thread_id: None,
            after_id,
        }
        .encode_to_vec()
    }

    fn read_page(&self, answer: &[u8]) -> Result<Page> {
        let list = MessageList::decode(answer)?;
        Ok(Page {
            records: list.items.iter().map(ServerRecord::new::<Self>).collect(),
            more: list.more,
        })
    }

    fn read_answer(&self, method: &str, answer: &[u8]) -> Result<Answer> {
        Ok(match method {
            "Delete" => Answer::Deleted {
                version: DeletedMessage::decode(answer)?.version,
            },
            _ => Answer::Saved(ServerRecord::new::<Self>(&ChatMessage::decode(answer)?)),
        })
    }

    fn rebase(&self, method: &str, payload: &[u8], version: i64) -> Result<Option<Vec<u8>>> {
        if method != "Update" {
            return Ok(None);
        }
        let request = UpdateMessage {
            base_version: version,
            ..UpdateMessage::decode(payload)?
        };
        Ok(Some(request.encode_to_vec()))
    }
}

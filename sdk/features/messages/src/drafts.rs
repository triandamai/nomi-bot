//! Local-only unsent composer drafts for chats.

use async_trait::async_trait;
use foundation_engine::{Context, Result, SdkError, Service, now_ms};
use foundation_proto::chat_drafts::*;
use prost::Message;

const NAME: &str = "chat_drafts";

#[derive(Default)]
pub struct ChatDrafts;

fn draft_key(conversation_id: &str, thread_id: &str) -> String {
    format!("{conversation_id}:{thread_id}")
}

impl ChatDraftsHandler for ChatDrafts {
    type Context = Context;
    type Error = SdkError;

    async fn save(&self, ctx: &Context, request: SaveChatDraft) -> Result<DraftDone> {
        let key = draft_key(&request.conversation_id, &request.thread_id);
        if request.text.is_empty() {
            ctx.unsaved(NAME).remove(&key)?;
        } else {
            let draft = ChatDraft {
                conversation_id: request.conversation_id,
                thread_id: request.thread_id,
                text: request.text,
                updated_at_ms: now_ms(),
            };
            ctx.unsaved(NAME).write(&key, "local", &draft.encode_to_vec())?;
        }
        ctx.changed(NAME);
        Ok(DraftDone {})
    }

    async fn clear(&self, ctx: &Context, request: ClearChatDraft) -> Result<DraftDone> {
        let key = draft_key(&request.conversation_id, &request.thread_id);
        ctx.unsaved(NAME).remove(&key)?;
        ctx.changed(NAME);
        Ok(DraftDone {})
    }

    async fn get(&self, ctx: &Context, request: GetChatDraft) -> Result<ChatDraft> {
        let key = draft_key(&request.conversation_id, &request.thread_id);
        match ctx.unsaved(NAME).read(&key)? {
            Some(bytes) => Ok(ChatDraft::decode(bytes.as_slice())?),
            None => Ok(ChatDraft {
                conversation_id: request.conversation_id,
                thread_id: request.thread_id,
                text: String::new(),
                updated_at_ms: 0,
            }),
        }
    }
}

#[async_trait]
impl Service for ChatDrafts {
    fn name(&self) -> &'static str {
        NAME
    }

    fn depends_on(&self) -> &'static [&'static str] {
        &[]
    }

    async fn call(&self, ctx: &Context, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>> {
        self.dispatch(ctx, method, payload).await
    }

    async fn run(&self, _ctx: Context) {}
}

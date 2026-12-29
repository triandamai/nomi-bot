use async_trait::async_trait;
use foundation_engine::{Answer, Context, Feature, Page, Result, SdkError, ServerRecord, Stored, now_ms};
use foundation_proto::threads::*;
use prost::Message;

pub struct Threads;

impl Stored for Threads {
    type Record = Thread;
    const FEATURE: &'static str = "threads";

    fn id(r: &Thread) -> &str {
        &r.id
    }
    fn workspace_id(r: &Thread) -> &str {
        &r.workspace_id
    }
    fn version(r: &Thread) -> i64 {
        r.version
    }
    fn set_version(r: &mut Thread, version: i64) {
        r.version = version;
    }
}

impl ThreadsHandler for Threads {
    type Context = Context;
    type Error = SdkError;

    async fn create(&self, ctx: &Context, request: CreateThread) -> Result<Thread> {
        let record = Thread {
            id: request.id.clone(),
            workspace_id: request.workspace_id.clone(),
            agent_id: request.agent_id.clone(),
            title: request.title.trim().into(),
            is_main: request.is_main,
            parent_thread_id: request.parent_thread_id.clone(),
            version: 0,
            updated_at_ms: now_ms(),
        };
        ctx.records::<Self>().create(record, "Create", &request)
    }

    async fn update(&self, ctx: &Context, request: UpdateThread) -> Result<Thread> {
        let edit = |r: &mut Thread| {
            if let Some(v) = &request.title {
                r.title = v.trim().into();
            }
            r.updated_at_ms = now_ms();
        };
        ctx.records::<Self>()
            .update(&request.id, request.base_version, "Update", edit, |base_version| {
                UpdateThread {
                    base_version,
                    ..request.clone()
                }
            })
    }

    async fn delete(&self, ctx: &Context, request: DeleteThread) -> Result<DeletedThread> {
        let version = ctx.records::<Self>().delete(&request.id, "Delete", &request)?;
        Ok(DeletedThread {
            id: request.id,
            version,
        })
    }

    async fn restore(&self, ctx: &Context, request: RestoreThread) -> Result<Thread> {
        if let Some(r) = ctx.records::<Self>().restore(&request.id, "Restore", &request)? {
            return Ok(r);
        }
        ctx.remote(Self::FEATURE, "Restore", &request).await
    }

    async fn get(&self, ctx: &Context, request: GetThreads) -> Result<ThreadList> {
        let found: Result<Vec<Option<Thread>>> = request.ids.iter().map(|id| ctx.records::<Self>().find(id)).collect();
        let items = found?
            .into_iter()
            .flatten()
            .filter(|r| r.workspace_id == request.workspace_id)
            .collect();
        Ok(ThreadList { items, more: false })
    }

    async fn list(&self, ctx: &Context, request: ListThreads) -> Result<ThreadList> {
        let mut items = ctx.records::<Self>().list(&request.workspace_id)?;
        if let Some(agent_id) = request.agent_id.as_deref().filter(|s| !s.is_empty()) {
            items.retain(|r| r.agent_id == agent_id);
        }
        items.sort_by(|a, b| (b.is_main, b.updated_at_ms, &b.id).cmp(&(a.is_main, a.updated_at_ms, &a.id)));
        Ok(ThreadList { items, more: false })
    }
}

#[async_trait]
impl Feature for Threads {
    fn name(&self) -> &'static str {
        Self::FEATURE
    }

    async fn call(&self, ctx: &Context, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>> {
        self.dispatch(ctx, method, payload).await
    }

    fn get(&self, workspace_id: &str, ids: Vec<String>) -> Vec<u8> {
        GetThreads {
            workspace_id: workspace_id.into(),
            ids,
        }
        .encode_to_vec()
    }

    fn list(&self, workspace_id: &str, after_id: Option<String>) -> Vec<u8> {
        ListThreads {
            workspace_id: workspace_id.into(),
            agent_id: None,
            after_id,
        }
        .encode_to_vec()
    }

    fn read_page(&self, answer: &[u8]) -> Result<Page> {
        let list = ThreadList::decode(answer)?;
        Ok(Page {
            records: list.items.iter().map(ServerRecord::new::<Self>).collect(),
            more: list.more,
        })
    }

    fn read_answer(&self, method: &str, answer: &[u8]) -> Result<Answer> {
        Ok(match method {
            "Delete" => Answer::Deleted {
                version: DeletedThread::decode(answer)?.version,
            },
            _ => Answer::Saved(ServerRecord::new::<Self>(&Thread::decode(answer)?)),
        })
    }

    fn rebase(&self, method: &str, payload: &[u8], version: i64) -> Result<Option<Vec<u8>>> {
        if method != "Update" {
            return Ok(None);
        }
        let request = UpdateThread {
            base_version: version,
            ..UpdateThread::decode(payload)?
        };
        Ok(Some(request.encode_to_vec()))
    }
}

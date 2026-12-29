use async_trait::async_trait;
use foundation_engine::{Answer, Context, Feature, Page, Result, SdkError, ServerRecord, Stored, now_ms};
use foundation_proto::channels::*;
use prost::Message;

pub struct Channels;

impl Stored for Channels {
    type Record = Channel;
    const FEATURE: &'static str = "channels";

    fn id(r: &Channel) -> &str {
        &r.id
    }
    fn workspace_id(r: &Channel) -> &str {
        &r.workspace_id
    }
    fn version(r: &Channel) -> i64 {
        r.version
    }
    fn set_version(r: &mut Channel, version: i64) {
        r.version = version;
    }
}

impl ChannelsHandler for Channels {
    type Context = Context;
    type Error = SdkError;

    async fn create(&self, ctx: &Context, request: CreateChannel) -> Result<Channel> {
        let name = request.name.trim();
        if name.is_empty() {
            return Err(SdkError::invalid("name_required", "name"));
        }
        let record = Channel {
            id: request.id.clone(),
            workspace_id: request.workspace_id.clone(),
            name: name.into(),
            topic: request.topic.trim().into(),
            owner_agent_id: request.owner_agent_id.clone(),
            member_agent_ids: request.member_agent_ids.clone(),
            archived: false,
            version: 0,
            updated_at_ms: now_ms(),
        };
        ctx.records::<Self>().create(record, "Create", &request)
    }

    async fn update(&self, ctx: &Context, request: UpdateChannel) -> Result<Channel> {
        let edit = |r: &mut Channel| {
            if let Some(v) = &request.name {
                r.name = v.trim().into();
            }
            if let Some(v) = &request.topic {
                r.topic = v.clone();
            }
            if request.owner_agent_id.is_some() {
                r.owner_agent_id = request.owner_agent_id.clone();
            }
            if let Some(v) = request.archived {
                r.archived = v;
            }
            r.updated_at_ms = now_ms();
        };
        ctx.records::<Self>()
            .update(&request.id, request.base_version, "Update", edit, |base_version| {
                UpdateChannel {
                    base_version,
                    ..request.clone()
                }
            })
    }

    async fn delete(&self, ctx: &Context, request: DeleteChannel) -> Result<DeletedChannel> {
        let version = ctx.records::<Self>().delete(&request.id, "Delete", &request)?;
        Ok(DeletedChannel {
            id: request.id,
            version,
        })
    }

    async fn restore(&self, ctx: &Context, request: RestoreChannel) -> Result<Channel> {
        if let Some(r) = ctx.records::<Self>().restore(&request.id, "Restore", &request)? {
            return Ok(r);
        }
        ctx.remote(Self::FEATURE, "Restore", &request).await
    }

    async fn get(&self, ctx: &Context, request: GetChannels) -> Result<ChannelList> {
        let found: Result<Vec<Option<Channel>>> = request.ids.iter().map(|id| ctx.records::<Self>().find(id)).collect();
        let items = found?
            .into_iter()
            .flatten()
            .filter(|r| r.workspace_id == request.workspace_id)
            .collect();
        Ok(ChannelList { items, more: false })
    }

    async fn list(&self, ctx: &Context, request: ListChannels) -> Result<ChannelList> {
        let mut items = ctx.records::<Self>().list(&request.workspace_id)?;
        items.sort_by(|a, b| (b.updated_at_ms, &b.id).cmp(&(a.updated_at_ms, &a.id)));
        Ok(ChannelList { items, more: false })
    }
}

#[async_trait]
impl Feature for Channels {
    fn name(&self) -> &'static str {
        Self::FEATURE
    }

    async fn call(&self, ctx: &Context, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>> {
        self.dispatch(ctx, method, payload).await
    }

    fn get(&self, workspace_id: &str, ids: Vec<String>) -> Vec<u8> {
        GetChannels {
            workspace_id: workspace_id.into(),
            ids,
        }
        .encode_to_vec()
    }

    fn list(&self, workspace_id: &str, after_id: Option<String>) -> Vec<u8> {
        ListChannels {
            workspace_id: workspace_id.into(),
            after_id,
        }
        .encode_to_vec()
    }

    fn read_page(&self, answer: &[u8]) -> Result<Page> {
        let list = ChannelList::decode(answer)?;
        Ok(Page {
            records: list.items.iter().map(ServerRecord::new::<Self>).collect(),
            more: list.more,
        })
    }

    fn read_answer(&self, method: &str, answer: &[u8]) -> Result<Answer> {
        Ok(match method {
            "Delete" => Answer::Deleted {
                version: DeletedChannel::decode(answer)?.version,
            },
            _ => Answer::Saved(ServerRecord::new::<Self>(&Channel::decode(answer)?)),
        })
    }

    fn rebase(&self, method: &str, payload: &[u8], version: i64) -> Result<Option<Vec<u8>>> {
        if method != "Update" {
            return Ok(None);
        }
        let request = UpdateChannel {
            base_version: version,
            ..UpdateChannel::decode(payload)?
        };
        Ok(Some(request.encode_to_vec()))
    }
}

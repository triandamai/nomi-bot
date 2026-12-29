use async_trait::async_trait;
use foundation_engine::{Answer, Context, Feature, Page, Result, SdkError, ServerRecord, Stored, now_ms};
use foundation_proto::agents::*;
use prost::Message;

pub struct Agents;

impl Stored for Agents {
    type Record = Agent;
    const FEATURE: &'static str = "agents";

    fn id(r: &Agent) -> &str {
        &r.id
    }
    fn workspace_id(r: &Agent) -> &str {
        &r.workspace_id
    }
    fn version(r: &Agent) -> i64 {
        r.version
    }
    fn set_version(r: &mut Agent, version: i64) {
        r.version = version;
    }
}

fn check_name(name: &str) -> Result<String> {
    let name = name.trim();
    match name.chars().count() {
        0 => Err(SdkError::invalid("name_required", "name")),
        1..=120 => Ok(name.into()),
        _ => Err(SdkError::invalid("name_too_long", "name")),
    }
}

impl AgentsHandler for Agents {
    type Context = Context;
    type Error = SdkError;

    async fn create(&self, ctx: &Context, request: CreateAgent) -> Result<Agent> {
        let name = check_name(&request.name)?;
        let record = Agent {
            id: request.id.clone(),
            workspace_id: request.workspace_id.clone(),
            name: name.clone(),
            title: request.title.trim().into(),
            avatar_seed: request.avatar_seed.clone().unwrap_or(name),
            accent_color: request.accent_color.clone().unwrap_or_else(|| "#0D9488".into()),
            system_soul: request.system_soul.clone(),
            runtime_kind: if request.runtime_kind.is_empty() {
                "native".into()
            } else {
                request.runtime_kind.clone()
            },
            acp_flavor: request.acp_flavor.clone(),
            provider_id: if request.provider_id.is_empty() {
                "ollama".into()
            } else {
                request.provider_id.clone()
            },
            model_id: request.model_id.clone(),
            permission_level: if request.permission_level.is_empty() {
                "ask".into()
            } else {
                request.permission_level.clone()
            },
            pinned: request.pinned,
            uses_memory: request.uses_memory,
            enabled_tools: request.enabled_tools.clone(),
            enabled_mcp_servers: request.enabled_mcp_servers.clone(),
            phase: "idle".into(),
            version: 0,
            updated_at_ms: now_ms(),
        };
        ctx.records::<Self>().create(record, "Create", &request)
    }

    async fn create_from_purpose(&self, ctx: &Context, request: CreateCrewFromPurpose) -> Result<Agent> {
        let name = check_name(&request.name)?;
        let purpose = request.purpose.trim();
        if purpose.is_empty() {
            return Err(SdkError::invalid("purpose_required", "purpose"));
        }
        let record = Agent {
            id: request.id.clone(),
            workspace_id: request.workspace_id.clone(),
            name: name.clone(),
            title: "Crew Member".into(),
            avatar_seed: name.clone(),
            accent_color: "#0D9488".into(),
            system_soul: format!("You are {name}. Your purpose: {purpose}"),
            runtime_kind: "native".into(),
            acp_flavor: None,
            provider_id: "ollama".into(),
            model_id: String::new(),
            permission_level: "ask".into(),
            pinned: false,
            uses_memory: true,
            enabled_tools: vec![],
            enabled_mcp_servers: vec![],
            phase: "idle".into(),
            version: 0,
            updated_at_ms: now_ms(),
        };
        ctx.records::<Self>().create(record, "CreateFromPurpose", &request)
    }

    async fn update(&self, ctx: &Context, request: UpdateAgent) -> Result<Agent> {
        let name = request.name.as_deref().map(check_name).transpose()?;
        let edit = |r: &mut Agent| {
            if let Some(n) = name {
                r.name = n;
            }
            if let Some(v) = &request.title {
                r.title = v.clone();
            }
            if let Some(v) = &request.accent_color {
                r.accent_color = v.clone();
            }
            if let Some(v) = &request.system_soul {
                r.system_soul = v.clone();
            }
            if let Some(v) = &request.runtime_kind {
                r.runtime_kind = v.clone();
            }
            if request.acp_flavor.is_some() {
                r.acp_flavor = request.acp_flavor.clone();
            }
            if let Some(v) = &request.provider_id {
                r.provider_id = v.clone();
            }
            if let Some(v) = &request.model_id {
                r.model_id = v.clone();
            }
            if let Some(v) = &request.permission_level {
                r.permission_level = v.clone();
            }
            if let Some(v) = request.pinned {
                r.pinned = v;
            }
            if let Some(v) = request.uses_memory {
                r.uses_memory = v;
            }
            if let Some(v) = &request.phase {
                r.phase = v.clone();
            }
            r.updated_at_ms = now_ms();
        };
        ctx.records::<Self>()
            .update(&request.id, request.base_version, "Update", edit, |base_version| {
                UpdateAgent {
                    base_version,
                    ..request.clone()
                }
            })
    }

    async fn delete(&self, ctx: &Context, request: DeleteAgent) -> Result<DeletedAgent> {
        let version = ctx.records::<Self>().delete(&request.id, "Delete", &request)?;
        Ok(DeletedAgent {
            id: request.id,
            version,
        })
    }

    async fn restore(&self, ctx: &Context, request: RestoreAgent) -> Result<Agent> {
        if let Some(r) = ctx.records::<Self>().restore(&request.id, "Restore", &request)? {
            return Ok(r);
        }
        ctx.remote(Self::FEATURE, "Restore", &request).await
    }

    async fn get(&self, ctx: &Context, request: GetAgents) -> Result<AgentList> {
        let found: Result<Vec<Option<Agent>>> = request.ids.iter().map(|id| ctx.records::<Self>().find(id)).collect();
        let items = found?
            .into_iter()
            .flatten()
            .filter(|r| r.workspace_id == request.workspace_id)
            .collect();
        Ok(AgentList { items, more: false })
    }

    async fn list(&self, ctx: &Context, request: ListAgents) -> Result<AgentList> {
        let mut items = ctx.records::<Self>().list(&request.workspace_id)?;
        let search = request.search.unwrap_or_default().trim().to_lowercase();
        if !search.is_empty() {
            items.retain(|r| r.name.to_lowercase().contains(&search) || r.title.to_lowercase().contains(&search));
        }
        items.sort_by(|a, b| (b.pinned, b.updated_at_ms, &b.id).cmp(&(a.pinned, a.updated_at_ms, &a.id)));
        Ok(AgentList { items, more: false })
    }
}

#[async_trait]
impl Feature for Agents {
    fn name(&self) -> &'static str {
        Self::FEATURE
    }

    async fn call(&self, ctx: &Context, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>> {
        self.dispatch(ctx, method, payload).await
    }

    fn get(&self, workspace_id: &str, ids: Vec<String>) -> Vec<u8> {
        GetAgents {
            workspace_id: workspace_id.into(),
            ids,
        }
        .encode_to_vec()
    }

    fn list(&self, workspace_id: &str, after_id: Option<String>) -> Vec<u8> {
        ListAgents {
            workspace_id: workspace_id.into(),
            search: None,
            after_id,
        }
        .encode_to_vec()
    }

    fn read_page(&self, answer: &[u8]) -> Result<Page> {
        let list = AgentList::decode(answer)?;
        Ok(Page {
            records: list.items.iter().map(ServerRecord::new::<Self>).collect(),
            more: list.more,
        })
    }

    fn read_answer(&self, method: &str, answer: &[u8]) -> Result<Answer> {
        Ok(match method {
            "Delete" => Answer::Deleted {
                version: DeletedAgent::decode(answer)?.version,
            },
            _ => Answer::Saved(ServerRecord::new::<Self>(&Agent::decode(answer)?)),
        })
    }

    fn rebase(&self, method: &str, payload: &[u8], version: i64) -> Result<Option<Vec<u8>>> {
        if method != "Update" {
            return Ok(None);
        }
        let request = UpdateAgent {
            base_version: version,
            ..UpdateAgent::decode(payload)?
        };
        Ok(Some(request.encode_to_vec()))
    }
}

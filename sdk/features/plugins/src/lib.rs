use async_trait::async_trait;
use foundation_engine::{Answer, Context, Feature, Page, Result, SdkError, ServerRecord, Stored};
use foundation_proto::plugins::*;
use prost::Message;

pub struct Plugins;

impl Stored for Plugins {
    type Record = MemoryItem;
    const FEATURE: &'static str = "plugins";

    fn id(r: &MemoryItem) -> &str {
        &r.id
    }
    fn workspace_id(r: &MemoryItem) -> &str {
        &r.workspace_id
    }
    fn version(r: &MemoryItem) -> i64 {
        r.version
    }
    fn set_version(r: &mut MemoryItem, version: i64) {
        r.version = version;
    }
}

impl PluginsHandler for Plugins {
    type Context = Context;
    type Error = SdkError;

    async fn get(&self, ctx: &Context, request: GetMemories) -> Result<MemoryList> {
        let found: Result<Vec<Option<MemoryItem>>> =
            request.ids.iter().map(|id| ctx.records::<Self>().find(id)).collect();
        let items = found?
            .into_iter()
            .flatten()
            .filter(|r| r.workspace_id == request.workspace_id)
            .collect();
        Ok(MemoryList { items, more: false })
    }

    async fn list(&self, ctx: &Context, request: ListMemories) -> Result<MemoryList> {
        let mut items = ctx.records::<Self>().list(&request.workspace_id)?;
        let search = request.search.unwrap_or_default().trim().to_lowercase();
        if !search.is_empty() {
            items.retain(|r| r.content.to_lowercase().contains(&search));
        }
        if let Some(scope_id) = request.scope_id.as_deref().filter(|s| !s.is_empty()) {
            items.retain(|r| r.scope_id.as_deref() == Some(scope_id));
        }
        items.sort_by(|a, b| (b.pinned, b.updated_at_ms, &b.id).cmp(&(a.pinned, a.updated_at_ms, &a.id)));
        Ok(MemoryList { items, more: false })
    }

    async fn upsert_memory(&self, ctx: &Context, request: UpsertMemoryRequest) -> Result<MemoryItem> {
        ctx.remote(Self::FEATURE, "UpsertMemory", &request).await
    }
    async fn delete_memory(&self, ctx: &Context, request: DeleteById) -> Result<PluginsDone> {
        ctx.remote(Self::FEATURE, "DeleteMemory", &request).await
    }
    async fn upsert_provider(&self, ctx: &Context, request: ProviderAccount) -> Result<ProviderAccount> {
        ctx.remote(Self::FEATURE, "UpsertProvider", &request).await
    }
    async fn delete_provider(&self, ctx: &Context, request: DeleteById) -> Result<PluginsDone> {
        ctx.remote(Self::FEATURE, "DeleteProvider", &request).await
    }
    async fn list_providers(&self, ctx: &Context, request: WorkspaceQuery) -> Result<ProviderList> {
        ctx.remote(Self::FEATURE, "ListProviders", &request).await
    }
    async fn upsert_mcp_server(&self, ctx: &Context, request: McpServer) -> Result<McpServer> {
        ctx.remote(Self::FEATURE, "UpsertMcpServer", &request).await
    }
    async fn delete_mcp_server(&self, ctx: &Context, request: DeleteById) -> Result<PluginsDone> {
        ctx.remote(Self::FEATURE, "DeleteMcpServer", &request).await
    }
    async fn list_mcp_servers(&self, ctx: &Context, request: WorkspaceQuery) -> Result<McpServerList> {
        ctx.remote(Self::FEATURE, "ListMcpServers", &request).await
    }
    async fn upsert_custom_tool(&self, ctx: &Context, request: CustomTool) -> Result<CustomTool> {
        ctx.remote(Self::FEATURE, "UpsertCustomTool", &request).await
    }
    async fn delete_custom_tool(&self, ctx: &Context, request: DeleteById) -> Result<PluginsDone> {
        ctx.remote(Self::FEATURE, "DeleteCustomTool", &request).await
    }
    async fn list_custom_tools(&self, ctx: &Context, request: WorkspaceQuery) -> Result<CustomToolList> {
        ctx.remote(Self::FEATURE, "ListCustomTools", &request).await
    }
    async fn install_skill(&self, ctx: &Context, request: Skill) -> Result<Skill> {
        ctx.remote(Self::FEATURE, "InstallSkill", &request).await
    }
    async fn toggle_skill(&self, ctx: &Context, request: ToggleSkillRequest) -> Result<Skill> {
        ctx.remote(Self::FEATURE, "ToggleSkill", &request).await
    }
    async fn delete_skill(&self, ctx: &Context, request: DeleteById) -> Result<PluginsDone> {
        ctx.remote(Self::FEATURE, "DeleteSkill", &request).await
    }
    async fn list_skills(&self, ctx: &Context, request: WorkspaceQuery) -> Result<SkillList> {
        ctx.remote(Self::FEATURE, "ListSkills", &request).await
    }
    async fn import_crew_package(&self, ctx: &Context, request: ImportCrewPackageRequest) -> Result<CrewPackage> {
        ctx.remote(Self::FEATURE, "ImportCrewPackage", &request).await
    }
    async fn install_crew_package(&self, ctx: &Context, request: InstallCrewPackageRequest) -> Result<PluginsDone> {
        ctx.remote(Self::FEATURE, "InstallCrewPackage", &request).await
    }
    async fn list_crew_packages(&self, ctx: &Context, request: WorkspaceQuery) -> Result<CrewPackageList> {
        ctx.remote(Self::FEATURE, "ListCrewPackages", &request).await
    }
}

#[async_trait]
impl Feature for Plugins {
    fn name(&self) -> &'static str {
        Self::FEATURE
    }

    async fn call(&self, ctx: &Context, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>> {
        self.dispatch(ctx, method, payload).await
    }

    fn get(&self, workspace_id: &str, ids: Vec<String>) -> Vec<u8> {
        GetMemories {
            workspace_id: workspace_id.into(),
            ids,
        }
        .encode_to_vec()
    }

    fn list(&self, workspace_id: &str, after_id: Option<String>) -> Vec<u8> {
        ListMemories {
            workspace_id: workspace_id.into(),
            search: None,
            scope_id: None,
            after_id,
        }
        .encode_to_vec()
    }

    fn read_page(&self, answer: &[u8]) -> Result<Page> {
        let list = MemoryList::decode(answer)?;
        Ok(Page {
            records: list.items.iter().map(ServerRecord::new::<Self>).collect(),
            more: list.more,
        })
    }

    fn read_answer(&self, _method: &str, answer: &[u8]) -> Result<Answer> {
        Ok(Answer::Saved(ServerRecord::new::<Self>(&MemoryItem::decode(answer)?)))
    }

    fn rebase(&self, _method: &str, _payload: &[u8], _version: i64) -> Result<Option<Vec<u8>>> {
        Ok(None)
    }
}

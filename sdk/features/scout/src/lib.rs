use async_trait::async_trait;
use foundation_engine::{Answer, Context, Feature, Page, Result, SdkError, ServerRecord, Stored};
use foundation_proto::scout::*;
use prost::Message;

pub struct Scout;

impl Stored for Scout {
    type Record = FollowUp;
    const FEATURE: &'static str = "scout";

    fn id(r: &FollowUp) -> &str {
        &r.id
    }
    fn workspace_id(r: &FollowUp) -> &str {
        &r.workspace_id
    }
    fn version(r: &FollowUp) -> i64 {
        r.version
    }
    fn set_version(r: &mut FollowUp, version: i64) {
        r.version = version;
    }
}

impl ScoutHandler for Scout {
    type Context = Context;
    type Error = SdkError;

    async fn get(&self, ctx: &Context, request: GetFollowUps) -> Result<FollowUpList> {
        let found: Result<Vec<Option<FollowUp>>> =
            request.ids.iter().map(|id| ctx.records::<Self>().find(id)).collect();
        let items = found?
            .into_iter()
            .flatten()
            .filter(|r| r.workspace_id == request.workspace_id)
            .collect();
        Ok(FollowUpList { items, more: false })
    }

    async fn list(&self, ctx: &Context, request: ListFollowUps) -> Result<FollowUpList> {
        let mut items = ctx.records::<Self>().list(&request.workspace_id)?;
        if let Some(status) = request.status.as_deref().filter(|s| !s.is_empty()) {
            items.retain(|r| r.status == status);
        }
        items.sort_by(|a, b| (b.pinned, b.updated_at_ms, &b.id).cmp(&(a.pinned, a.updated_at_ms, &a.id)));
        Ok(FollowUpList { items, more: false })
    }

    async fn act_on_follow_up(&self, ctx: &Context, request: ActOnFollowUpRequest) -> Result<FollowUp> {
        ctx.remote(Self::FEATURE, "ActOnFollowUp", &request).await
    }

    async fn upsert_routine(&self, ctx: &Context, request: UpsertRoutineRequest) -> Result<Routine> {
        ctx.remote(Self::FEATURE, "UpsertRoutine", &request).await
    }
    async fn delete_routine(&self, ctx: &Context, request: DeleteRoutineRequest) -> Result<ScoutDone> {
        ctx.remote(Self::FEATURE, "DeleteRoutine", &request).await
    }
    async fn run_routine_now(&self, ctx: &Context, request: RunRoutineNowRequest) -> Result<RunStarted> {
        ctx.remote(Self::FEATURE, "RunRoutineNow", &request).await
    }
    async fn list_routines(&self, ctx: &Context, request: ListRoutinesRequest) -> Result<RoutineList> {
        ctx.remote(Self::FEATURE, "ListRoutines", &request).await
    }
    async fn save_workflow(&self, ctx: &Context, request: SaveWorkflowRequest) -> Result<Workflow> {
        ctx.remote(Self::FEATURE, "SaveWorkflow", &request).await
    }
    async fn delete_workflow(&self, ctx: &Context, request: DeleteWorkflowRequest) -> Result<ScoutDone> {
        ctx.remote(Self::FEATURE, "DeleteWorkflow", &request).await
    }
    async fn run_workflow(&self, ctx: &Context, request: RunWorkflowRequest) -> Result<RunStarted> {
        ctx.remote(Self::FEATURE, "RunWorkflow", &request).await
    }
    async fn list_workflows(&self, ctx: &Context, request: ListWorkflowsRequest) -> Result<WorkflowList> {
        ctx.remote(Self::FEATURE, "ListWorkflows", &request).await
    }
    async fn save_automation(&self, ctx: &Context, request: SaveAutomationRequest) -> Result<Automation> {
        ctx.remote(Self::FEATURE, "SaveAutomation", &request).await
    }
    async fn delete_automation(&self, ctx: &Context, request: DeleteAutomationRequest) -> Result<ScoutDone> {
        ctx.remote(Self::FEATURE, "DeleteAutomation", &request).await
    }
    async fn run_automation_now(&self, ctx: &Context, request: RunAutomationNowRequest) -> Result<RunStarted> {
        ctx.remote(Self::FEATURE, "RunAutomationNow", &request).await
    }
    async fn list_automations(&self, ctx: &Context, request: ListAutomationsRequest) -> Result<AutomationList> {
        ctx.remote(Self::FEATURE, "ListAutomations", &request).await
    }
    async fn get_config(&self, ctx: &Context, request: GetScoutConfig) -> Result<ScoutConfig> {
        ctx.remote(Self::FEATURE, "GetConfig", &request).await
    }
    async fn update_config(&self, ctx: &Context, request: ScoutConfig) -> Result<ScoutConfig> {
        ctx.remote(Self::FEATURE, "UpdateConfig", &request).await
    }
}

#[async_trait]
impl Feature for Scout {
    fn name(&self) -> &'static str {
        Self::FEATURE
    }

    async fn call(&self, ctx: &Context, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>> {
        self.dispatch(ctx, method, payload).await
    }

    fn get(&self, workspace_id: &str, ids: Vec<String>) -> Vec<u8> {
        GetFollowUps {
            workspace_id: workspace_id.into(),
            ids,
        }
        .encode_to_vec()
    }

    fn list(&self, workspace_id: &str, after_id: Option<String>) -> Vec<u8> {
        ListFollowUps {
            workspace_id: workspace_id.into(),
            status: None,
            after_id,
        }
        .encode_to_vec()
    }

    fn read_page(&self, answer: &[u8]) -> Result<Page> {
        let list = FollowUpList::decode(answer)?;
        Ok(Page {
            records: list.items.iter().map(ServerRecord::new::<Self>).collect(),
            more: list.more,
        })
    }

    fn read_answer(&self, _method: &str, answer: &[u8]) -> Result<Answer> {
        Ok(Answer::Saved(ServerRecord::new::<Self>(&FollowUp::decode(answer)?)))
    }

    fn rebase(&self, _method: &str, _payload: &[u8], _version: i64) -> Result<Option<Vec<u8>>> {
        Ok(None)
    }
}

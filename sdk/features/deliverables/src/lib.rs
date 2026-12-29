use async_trait::async_trait;
use foundation_engine::{Answer, Context, Feature, Page, Result, SdkError, ServerRecord, Stored, now_ms};
use foundation_proto::deliverables::*;
use prost::Message;

pub struct Deliverables;

impl Stored for Deliverables {
    type Record = Deliverable;
    const FEATURE: &'static str = "deliverables";

    fn id(r: &Deliverable) -> &str {
        &r.id
    }
    fn workspace_id(r: &Deliverable) -> &str {
        &r.workspace_id
    }
    fn version(r: &Deliverable) -> i64 {
        r.version
    }
    fn set_version(r: &mut Deliverable, version: i64) {
        r.version = version;
    }
}

impl DeliverablesHandler for Deliverables {
    type Context = Context;
    type Error = SdkError;

    async fn create(&self, ctx: &Context, request: CreateDeliverable) -> Result<Deliverable> {
        let title = request.title.trim();
        if title.is_empty() {
            return Err(SdkError::invalid("title_required", "title"));
        }
        let record = Deliverable {
            id: request.id.clone(),
            workspace_id: request.workspace_id.clone(),
            project_id: request.project_id.trim().into(),
            task_id: request.task_id.clone(),
            owner_id: request.owner_id.clone(),
            owner_kind: request.owner_kind.clone(),
            title: title.into(),
            kind: request.kind.clone(),
            current_version: 1,
            file_id: request.file_id.clone(),
            approval_status: "draft".into(),
            version: 0,
            updated_at_ms: now_ms(),
        };
        ctx.records::<Self>().create(record, "Create", &request)
    }

    async fn update(&self, ctx: &Context, request: UpdateDeliverable) -> Result<Deliverable> {
        let edit = |r: &mut Deliverable| {
            if let Some(v) = &request.title {
                r.title = v.trim().into();
            }
            if let Some(v) = &request.file_id {
                r.file_id = Some(v.clone());
                r.current_version += 1;
            }
            if let Some(v) = &request.approval_status {
                r.approval_status = v.clone();
            }
            r.updated_at_ms = now_ms();
        };
        ctx.records::<Self>()
            .update(&request.id, request.base_version, "Update", edit, |base_version| {
                UpdateDeliverable {
                    base_version,
                    ..request.clone()
                }
            })
    }

    async fn delete(&self, ctx: &Context, request: DeleteDeliverable) -> Result<DeletedDeliverable> {
        let version = ctx.records::<Self>().delete(&request.id, "Delete", &request)?;
        Ok(DeletedDeliverable {
            id: request.id,
            version,
        })
    }

    async fn restore(&self, ctx: &Context, request: RestoreDeliverable) -> Result<Deliverable> {
        if let Some(r) = ctx.records::<Self>().restore(&request.id, "Restore", &request)? {
            return Ok(r);
        }
        ctx.remote(Self::FEATURE, "Restore", &request).await
    }

    async fn request_approval(&self, ctx: &Context, request: RequestApprovalRequest) -> Result<Deliverable> {
        ctx.remote(Self::FEATURE, "RequestApproval", &request).await
    }

    async fn resolve_approval(&self, ctx: &Context, request: ResolveDeliverableApproval) -> Result<Deliverable> {
        ctx.remote(Self::FEATURE, "ResolveApproval", &request).await
    }

    async fn start_studio_production(
        &self,
        ctx: &Context,
        request: StartStudioProductionRequest,
    ) -> Result<Deliverable> {
        ctx.remote(Self::FEATURE, "StartStudioProduction", &request).await
    }

    async fn get(&self, ctx: &Context, request: GetDeliverables) -> Result<DeliverableList> {
        let found: Result<Vec<Option<Deliverable>>> =
            request.ids.iter().map(|id| ctx.records::<Self>().find(id)).collect();
        let items = found?
            .into_iter()
            .flatten()
            .filter(|r| r.workspace_id == request.workspace_id)
            .collect();
        Ok(DeliverableList { items, more: false })
    }

    async fn list(&self, ctx: &Context, request: ListDeliverables) -> Result<DeliverableList> {
        let mut items = ctx.records::<Self>().list(&request.workspace_id)?;
        if let Some(project_id) = request.project_id.as_deref().filter(|s| !s.is_empty()) {
            items.retain(|r| r.project_id == project_id);
        }
        items.sort_by(|a, b| (b.updated_at_ms, &b.id).cmp(&(a.updated_at_ms, &a.id)));
        Ok(DeliverableList { items, more: false })
    }
}

#[async_trait]
impl Feature for Deliverables {
    fn name(&self) -> &'static str {
        Self::FEATURE
    }

    async fn call(&self, ctx: &Context, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>> {
        self.dispatch(ctx, method, payload).await
    }

    fn get(&self, workspace_id: &str, ids: Vec<String>) -> Vec<u8> {
        GetDeliverables {
            workspace_id: workspace_id.into(),
            ids,
        }
        .encode_to_vec()
    }

    fn list(&self, workspace_id: &str, after_id: Option<String>) -> Vec<u8> {
        ListDeliverables {
            workspace_id: workspace_id.into(),
            project_id: None,
            after_id,
        }
        .encode_to_vec()
    }

    fn read_page(&self, answer: &[u8]) -> Result<Page> {
        let list = DeliverableList::decode(answer)?;
        Ok(Page {
            records: list.items.iter().map(ServerRecord::new::<Self>).collect(),
            more: list.more,
        })
    }

    fn read_answer(&self, method: &str, answer: &[u8]) -> Result<Answer> {
        Ok(match method {
            "Delete" => Answer::Deleted {
                version: DeletedDeliverable::decode(answer)?.version,
            },
            _ => Answer::Saved(ServerRecord::new::<Self>(&Deliverable::decode(answer)?)),
        })
    }

    fn rebase(&self, method: &str, payload: &[u8], version: i64) -> Result<Option<Vec<u8>>> {
        if method != "Update" {
            return Ok(None);
        }
        let request = UpdateDeliverable {
            base_version: version,
            ..UpdateDeliverable::decode(payload)?
        };
        Ok(Some(request.encode_to_vec()))
    }
}

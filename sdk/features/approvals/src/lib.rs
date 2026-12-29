use async_trait::async_trait;
use foundation_engine::{Answer, Context, Feature, Page, Result, SdkError, ServerRecord, Stored, now_ms};
use foundation_proto::approvals::*;
use prost::Message;

pub struct Approvals;

impl Stored for Approvals {
    type Record = ApprovalRequest;
    const FEATURE: &'static str = "approvals";

    fn id(r: &ApprovalRequest) -> &str {
        &r.id
    }
    fn workspace_id(r: &ApprovalRequest) -> &str {
        &r.workspace_id
    }
    fn version(r: &ApprovalRequest) -> i64 {
        r.version
    }
    fn set_version(r: &mut ApprovalRequest, version: i64) {
        r.version = version;
    }
}

impl ApprovalsHandler for Approvals {
    type Context = Context;
    type Error = SdkError;

    async fn resolve(&self, ctx: &Context, request: ResolveApprovalRequest) -> Result<ApprovalRequest> {
        let decision = request.decision.trim().to_string();
        let status = match decision.as_str() {
            "allow_once" | "always_allow" | "approved" => "approved",
            "deny" | "rejected" => "rejected",
            _ => return Err(SdkError::invalid("invalid_decision", "decision")),
        };
        let edit = |r: &mut ApprovalRequest| {
            r.status = status.into();
            r.decision = Some(decision);
            r.updated_at_ms = now_ms();
        };
        ctx.records::<Self>()
            .update(&request.id, request.base_version, "Resolve", edit, |base_version| {
                ResolveApprovalRequest {
                    base_version,
                    ..request.clone()
                }
            })
    }

    async fn get(&self, ctx: &Context, request: GetApprovals) -> Result<ApprovalList> {
        let found: Result<Vec<Option<ApprovalRequest>>> =
            request.ids.iter().map(|id| ctx.records::<Self>().find(id)).collect();
        let items = found?
            .into_iter()
            .flatten()
            .filter(|r| r.workspace_id == request.workspace_id)
            .collect();
        Ok(ApprovalList { items, more: false })
    }

    async fn list(&self, ctx: &Context, request: ListApprovals) -> Result<ApprovalList> {
        let mut items = ctx.records::<Self>().list(&request.workspace_id)?;
        if let Some(status) = request.status.as_deref().filter(|s| !s.is_empty()) {
            items.retain(|r| r.status == status);
        }
        if let Some(conv) = request.conversation_id.as_deref().filter(|s| !s.is_empty()) {
            items.retain(|r| r.conversation_id == conv);
        }
        items.sort_by(|a, b| (b.updated_at_ms, &b.id).cmp(&(a.updated_at_ms, &a.id)));
        Ok(ApprovalList { items, more: false })
    }
}

#[async_trait]
impl Feature for Approvals {
    fn name(&self) -> &'static str {
        Self::FEATURE
    }

    async fn call(&self, ctx: &Context, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>> {
        self.dispatch(ctx, method, payload).await
    }

    fn get(&self, workspace_id: &str, ids: Vec<String>) -> Vec<u8> {
        GetApprovals {
            workspace_id: workspace_id.into(),
            ids,
        }
        .encode_to_vec()
    }

    fn list(&self, workspace_id: &str, after_id: Option<String>) -> Vec<u8> {
        ListApprovals {
            workspace_id: workspace_id.into(),
            status: None,
            conversation_id: None,
            after_id,
        }
        .encode_to_vec()
    }

    fn read_page(&self, answer: &[u8]) -> Result<Page> {
        let list = ApprovalList::decode(answer)?;
        Ok(Page {
            records: list.items.iter().map(ServerRecord::new::<Self>).collect(),
            more: list.more,
        })
    }

    fn read_answer(&self, _method: &str, answer: &[u8]) -> Result<Answer> {
        Ok(Answer::Saved(ServerRecord::new::<Self>(&ApprovalRequest::decode(
            answer,
        )?)))
    }

    fn rebase(&self, method: &str, payload: &[u8], version: i64) -> Result<Option<Vec<u8>>> {
        if method != "Resolve" {
            return Ok(None);
        }
        let request = ResolveApprovalRequest {
            base_version: version,
            ..ResolveApprovalRequest::decode(payload)?
        };
        Ok(Some(request.encode_to_vec()))
    }
}

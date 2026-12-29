use std::sync::Arc;
use std::time::Duration;

use foundation_auth::{Role, WorkspacePermission, create_workspace, require_member, require_workspace_permission};
use foundation_core::{AppError, Limiter, Redis, RequestContext, once, outbox, parse_id};
use foundation_mail::{Mailer, clean_address};
use foundation_proto::workspaces::{self as proto, *};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{email, repo};

const LONGEST_NAME: usize = 80;
const INVITATIONS_PER_HOUR: u32 = 20;

pub struct Workspaces {
    db: PgPool,
    limiter: Limiter,
    mailer: Arc<dyn Mailer>,
}

fn role_out(role: Role) -> i32 {
    let role = match role {
        Role::Member => proto::Role::Member,
        Role::Admin => proto::Role::Admin,
        Role::Owner => proto::Role::Owner,
    };
    role.into()
}

fn role_in(role: proto::Role) -> Result<Role, AppError> {
    match role {
        proto::Role::Member => Ok(Role::Member),
        proto::Role::Admin => Ok(Role::Admin),
        proto::Role::Owner => Ok(Role::Owner),
        proto::Role::Unspecified => Err(AppError::invalid("invalid_role", "role")),
    }
}

fn workspace(row: repo::WorkspaceRow) -> Workspace {
    Workspace {
        id: row.id.to_string(),
        name: row.name,
        personal: row.personal,
        role: role_out(row.role),
    }
}

fn member(row: repo::MemberRow) -> Member {
    Member {
        user_id: row.user_id.to_string(),
        name: row.name,
        email: row.email,
        role: role_out(row.role),
    }
}

fn invitation(row: repo::InvitationRow) -> Invitation {
    Invitation {
        id: row.id.to_string(),
        email: row.email,
        role: role_out(row.role),
        expires_at_ms: row.expires_at_ms,
        workspace_name: row.workspace_name,
    }
}

fn clean_name(input: &str) -> Result<&str, AppError> {
    let name = input.trim();
    match name.chars().count() {
        0 => Err(AppError::invalid("name_required", "name")),
        1..=LONGEST_NAME => Ok(name),
        _ => Err(AppError::invalid("name_too_long", "name")),
    }
}

/// Takes someone out. Call it while holding the workspace's lock.
async fn take_out(tx: &mut PgConnection, id: Uuid, user_id: Uuid, role: Role) -> Result<(), AppError> {
    keep_an_owner(tx, id, user_id, role).await?;
    repo::remove_member(&mut *tx, id, user_id).await?;
    outbox::signal_user(tx, user_id).await?;
    outbox::disconnect_user(tx, user_id).await
}

async fn keep_an_owner(tx: &mut PgConnection, id: Uuid, user_id: Uuid, role: Role) -> Result<(), AppError> {
    if role == Role::Owner && !repo::has_other_owner(tx, id, user_id).await? {
        return Err(AppError::Conflict("last_owner"));
    }
    Ok(())
}

impl Workspaces {
    pub fn new(db: PgPool, redis: Redis, mailer: Arc<dyn Mailer>) -> Self {
        Self {
            db,
            limiter: Limiter::new(redis),
            mailer,
        }
    }
}

impl WorkspacesHandler for Workspaces {
    type Context = RequestContext;
    type Error = AppError;

    async fn list(&self, ctx: &RequestContext, _: ListRequest) -> Result<WorkspaceList, AppError> {
        let rows = repo::list(&self.db, ctx.user()?.user_id).await?;
        Ok(WorkspaceList {
            items: rows.into_iter().map(workspace).collect(),
        })
    }

    async fn create(&self, ctx: &RequestContext, request: CreateRequest) -> Result<Workspace, AppError> {
        let me = ctx.user()?.user_id;
        let name = clean_name(&request.name)?;
        let id = match &request.id {
            Some(id) => id.parse().map_err(|_| AppError::invalid("invalid_id", "id"))?,
            None => Uuid::now_v7(),
        };
        once(&self.db, ctx, async |tx| {
            // A very late repeat, unless the id belongs to something else.
            match repo::find(&mut *tx, id, me).await {
                Ok(row) => return Ok(workspace(row)),
                Err(AppError::NotFound) if repo::exists(&mut *tx, id).await? => {
                    return Err(AppError::Conflict("id_taken"));
                }
                Err(AppError::NotFound) => {}
                Err(error) => return Err(error),
            }
            create_workspace(&mut *tx, id, me, name, false).await?;
            outbox::signal_user(&mut *tx, me).await?;
            Ok(workspace(repo::find(tx, id, me).await?))
        })
        .await
    }

    async fn rename(&self, ctx: &RequestContext, request: RenameRequest) -> Result<Workspace, AppError> {
        let (me, id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, id, WorkspacePermission::ManageWorkspace).await?;
            repo::rename(&mut *tx, id, clean_name(&request.name)?).await?;
            outbox::signal_members(&mut *tx, id).await?;
            Ok(workspace(repo::find(tx, id, me).await?))
        })
        .await
    }

    async fn members(&self, ctx: &RequestContext, request: MembersRequest) -> Result<MemberList, AppError> {
        let (me, id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        let role = require_workspace_permission(&self.db, me, id, WorkspacePermission::ReadData).await?;
        let items = repo::members(&self.db, id).await?;
        let invitations = if role >= Role::Admin {
            repo::invitations_of(&self.db, id).await?
        } else {
            vec![]
        };
        Ok(MemberList {
            items: items.into_iter().map(member).collect(),
            invitations: invitations.into_iter().map(invitation).collect(),
        })
    }

    async fn invite(&self, ctx: &RequestContext, request: InviteRequest) -> Result<Invitation, AppError> {
        let (me, id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        let mine = require_workspace_permission(&self.db, me, id, WorkspacePermission::ManageInvitations).await?;
        let role = role_in(request.role())?;
        let address = clean_address(&request.email).ok_or(AppError::invalid("invalid_email", "email"))?;
        if role > mine {
            return Err(AppError::Forbidden);
        }
        let mut tx = self.db.begin().await?;
        if repo::lock(&mut tx, id).await? {
            return Err(AppError::Conflict("personal_workspace"));
        }
        if repo::is_member(&mut *tx, id, &address).await? {
            return Err(AppError::Conflict("already_member"));
        }
        if repo::invited_role(&mut *tx, id, &address)
            .await?
            .is_some_and(|invited| invited > mine)
        {
            return Err(AppError::Forbidden);
        }
        self.limiter
            .hit(
                &format!("invite:{me}"),
                INVITATIONS_PER_HOUR,
                Duration::from_secs(60 * 60),
            )
            .await?;
        let row = repo::invite(&mut tx, id, &address, role).await?;
        // Saved first, so a slow mail server doesn't hold up everyone else in the workspace.
        tx.commit().await?;
        let message = email::invitation(&address, &row.workspace_name, &request.language);
        if let Err(error) = self.mailer.send(message).await {
            tracing::error!(%error, "an invitation couldn't be emailed");
            repo::cancel_invitation(&self.db, id, row.id).await?;
            return Err(AppError::TryAgain);
        }
        Ok(invitation(row))
    }

    async fn cancel_invitation(
        &self,
        ctx: &RequestContext,
        request: CancelInvitationRequest,
    ) -> Result<Done, AppError> {
        let (me, id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, id, WorkspacePermission::ManageInvitations).await?;
        repo::cancel_invitation(&self.db, id, parse_id(&request.invitation_id)?).await?;
        Ok(Done {})
    }

    async fn my_invitations(&self, ctx: &RequestContext, _: MyInvitationsRequest) -> Result<InvitationList, AppError> {
        let rows = repo::invitations_for(&self.db, ctx.user()?.user_id).await?;
        Ok(InvitationList {
            items: rows.into_iter().map(invitation).collect(),
        })
    }

    async fn accept_invitation(
        &self,
        ctx: &RequestContext,
        request: AcceptInvitationRequest,
    ) -> Result<Workspace, AppError> {
        let me = ctx.user()?.user_id;
        let invitation = parse_id(&request.invitation_id)?;
        once(&self.db, ctx, async |tx| {
            let (id, role) = repo::use_invitation(&mut *tx, invitation, me).await?;
            repo::add_member(&mut *tx, id, me, role).await?;
            outbox::signal_user(&mut *tx, me).await?;
            Ok(workspace(repo::find(tx, id, me).await?))
        })
        .await
    }

    async fn change_role(&self, ctx: &RequestContext, request: ChangeRoleRequest) -> Result<Done, AppError> {
        let (me, id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        once(&self.db, ctx, async |tx| {
            repo::lock(&mut *tx, id).await?;
            let mine = require_workspace_permission(&mut *tx, me, id, WorkspacePermission::ManageMembers).await?;
            let role = role_in(request.role())?;
            let whom = parse_id(&request.user_id)?;
            let theirs = require_member(&mut *tx, whom, id, Role::Member).await?;
            if role > mine || theirs > mine {
                return Err(AppError::Forbidden);
            }
            if role != Role::Owner {
                keep_an_owner(&mut *tx, id, whom, theirs).await?;
            }
            repo::set_role(&mut *tx, id, whom, role).await?;
            outbox::signal_user(&mut *tx, whom).await?;
            Ok(Done {})
        })
        .await
    }

    async fn remove_member(&self, ctx: &RequestContext, request: RemoveMemberRequest) -> Result<Done, AppError> {
        let (me, id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        once(&self.db, ctx, async |tx| {
            repo::lock(&mut *tx, id).await?;
            let mine = require_workspace_permission(&mut *tx, me, id, WorkspacePermission::ManageMembers).await?;
            let whom = parse_id(&request.user_id)?;
            let theirs = require_member(&mut *tx, whom, id, Role::Member).await?;
            if theirs > mine {
                return Err(AppError::Forbidden);
            }
            take_out(&mut *tx, id, whom, theirs).await?;
            Ok(Done {})
        })
        .await
    }

    async fn leave(&self, ctx: &RequestContext, request: LeaveRequest) -> Result<Done, AppError> {
        let (me, id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        once(&self.db, ctx, async |tx| {
            let personal = repo::lock(&mut *tx, id).await?;
            let mine = require_member(&mut *tx, me, id, Role::Member).await?;
            if personal {
                return Err(AppError::Conflict("personal_workspace"));
            }
            take_out(&mut *tx, id, me, mine).await?;
            Ok(Done {})
        })
        .await
    }
}

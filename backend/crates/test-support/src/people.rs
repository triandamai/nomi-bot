use foundation_core::Limiter;
use foundation_proto::accounts::{
    CodeSent, NewDevice, SendCodeRequest, Session, SignInWithPasswordRequest, SignUpRequest,
};
use foundation_proto::accounts::{DeviceList, ListDevicesRequest, SignOutDeviceRequest};
use foundation_proto::workspaces::*;
use uuid::Uuid;

use crate::TestApp;

pub fn new_device() -> Option<NewDevice> {
    Some(NewDevice {
        name: "Test phone".into(),
        platform: "android".into(),
    })
}

/// Someone with an account, signed in on one device.
pub struct Person {
    pub user_id: String,
    pub email: String,
    pub password: String,
    pub access_token: String,
    pub refresh_token: String,
    pub device_id: String,
    /// Their personal one.
    pub workspace_id: String,
}

impl Person {
    pub async fn sign_up(app: &TestApp, email: &str) -> Self {
        let password = "a password for tests";
        let request = SendCodeRequest {
            email: email.into(),
            language: "en".into(),
        };
        let _: CodeSent = app.call("accounts/SendCode", None, &request).await.expect("a code");
        let request = SignUpRequest {
            email: email.into(),
            code: app.mailbox.code_for(email),
            name: email.split('@').next().unwrap_or_default().into(),
            password: Some(password.into()),
            device: new_device(),
        };
        let session: Session = app.call("accounts/SignUp", None, &request).await.expect("an account");
        Self::with(app, session, email, password).await
    }

    async fn with(app: &TestApp, session: Session, email: &str, password: &str) -> Self {
        let list: WorkspaceList = app
            .call("workspaces/List", Some(&session.access_token), &ListRequest {})
            .await
            .expect("workspaces");
        let own = list
            .items
            .into_iter()
            .find(|workspace| workspace.personal)
            .expect("a personal workspace");
        Self {
            workspace_id: own.id,
            user_id: session.user.expect("a user").id,
            email: email.into(),
            password: password.into(),
            access_token: session.access_token,
            refresh_token: session.refresh_token,
            device_id: session.device_id,
        }
    }

    pub async fn second_device(&self, app: &TestApp) -> Self {
        let request = SignInWithPasswordRequest {
            email: self.email.clone(),
            password: self.password.clone(),
            device: new_device(),
        };
        let session: Session = app
            .call("accounts/SignInWithPassword", None, &request)
            .await
            .expect("a session");
        Self::with(app, session, &self.email, &self.password).await
    }
}

impl TestApp {
    /// As if a minute had passed since the last code.
    pub async fn allow_new_code(&self, email: &str) {
        let limiter = Limiter::new(self.redis.clone());
        limiter
            .forget(&foundation_auth::minute_limit(email))
            .await
            .expect("Redis");
    }

    /// As if every code had run out.
    pub async fn forget_codes(&self) {
        let pattern = self.redis.key("code:*");
        let keys: Vec<String> = self
            .redis
            .run(async |redis| redis::cmd("KEYS").arg(pattern).query_async(redis).await)
            .await
            .expect("Redis");
        assert!(!keys.is_empty(), "there was no code");
        self.redis
            .run(async |redis| redis::cmd("DEL").arg(keys).query_async::<()>(redis).await)
            .await
            .expect("Redis");
    }

    /// Straight into the database, for when codes can't be used.
    pub async fn add_user(&self, email: &str, password: &str) {
        let hash = foundation_auth::hash_password(password).await.expect("a hash");
        sqlx::query("INSERT INTO users (id, email, name, password_hash) VALUES ($1, $2, 'Test', $3)")
            .bind(Uuid::now_v7())
            .bind(email)
            .bind(hash)
            .execute(&self.db)
            .await
            .expect("a user");
    }

    pub async fn signed_in_devices(&self, email: &str) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM devices JOIN users ON users.id = user_id WHERE email = $1 AND signed_out_at IS NULL",
        )
        .bind(email)
        .fetch_one(&self.db)
        .await
        .expect("a number")
    }
}

// For the SDK's tests, which only see the server from outside.
impl TestApp {
    /// A workspace of `owner` with `member` in it. Gives its id.
    pub async fn shared_workspace(&self, owner: &Person, member: &Person) -> String {
        let create = CreateRequest {
            name: "Toko".into(),
            id: None,
        };
        let workspace: Workspace = self
            .call("workspaces/Create", Some(&owner.access_token), &create)
            .await
            .expect("a workspace");
        let invite = InviteRequest {
            workspace_id: workspace.id.clone(),
            email: member.email.clone(),
            role: Role::Member.into(),
            language: "en".into(),
        };
        let invitation: Invitation = self
            .call("workspaces/Invite", Some(&owner.access_token), &invite)
            .await
            .expect("an invitation");
        let accept = AcceptInvitationRequest {
            invitation_id: invitation.id,
        };
        let _: Workspace = self
            .call("workspaces/AcceptInvitation", Some(&member.access_token), &accept)
            .await
            .expect("a member");
        workspace.id
    }

    pub async fn remove_member(&self, owner: &Person, workspace_id: &str, member: &Person) {
        let request = RemoveMemberRequest {
            workspace_id: workspace_id.into(),
            user_id: member.user_id.clone(),
        };
        let _: Done = self
            .call("workspaces/RemoveMember", Some(&owner.access_token), &request)
            .await
            .expect("done");
    }

    pub async fn sign_out_other_devices(&self, person: &Person) {
        let token = Some(person.access_token.as_str());
        let devices: DeviceList = self
            .call("accounts/ListDevices", token, &ListDevicesRequest {})
            .await
            .expect("devices");
        for device in devices.items.into_iter().filter(|device| !device.current) {
            let request = SignOutDeviceRequest { id: device.id };
            let _: foundation_proto::accounts::Done = self
                .call("accounts/SignOutDevice", token, &request)
                .await
                .expect("done");
        }
    }

    pub async fn add_agents(&self, workspace_id: &str, count: i32) {
        sqlx::query(
            "INSERT INTO agents (id, workspace_id, name)
             SELECT gen_random_uuid(), $1::uuid, 'Agent ' || n FROM generate_series(1, $2) n",
        )
        .bind(workspace_id)
        .bind(count)
        .execute(&self.db)
        .await
        .expect("agents");
    }

    /// Long enough for the change log and stored answers to be cleaned up.
    pub async fn months_pass(&self) {
        for table in ["changes", "commands"] {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE {table} SET created_at = created_at - interval '90 days'"
            )))
            .execute(&self.db)
            .await
            .expect("time to pass");
        }
        self.clean_up().await;
    }

    /// Name, version and whether it is deleted, oldest first.
    pub async fn agents(&self) -> Vec<(String, i64, bool)> {
        sqlx::query_as("SELECT name, version, deleted_at IS NOT NULL FROM agents ORDER BY id")
            .fetch_all(&self.db)
            .await
            .expect("agents")
    }

    pub async fn refresh_tokens(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM refresh_tokens")
            .fetch_one(&self.db)
            .await
            .expect("a number")
    }
}

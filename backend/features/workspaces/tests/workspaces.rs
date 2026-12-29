use foundation_proto::workspaces::*;
use foundation_test_support::{Person, TestApp, app};
use prost::Message;

const NOWHERE: &str = "01920000-0000-7000-8000-000000000000";

async fn call<Request: Message, Answer: Message + Default>(
    app: &TestApp,
    who: &Person,
    method: &str,
    request: Request,
) -> Result<Answer, String> {
    app.call(&format!("workspaces/{method}"), Some(&who.access_token), &request)
        .await
}

async fn list(app: &TestApp, who: &Person) -> Vec<Workspace> {
    call::<_, WorkspaceList>(app, who, "List", ListRequest {})
        .await
        .unwrap()
        .items
}

fn named(name: &str) -> CreateRequest {
    CreateRequest {
        name: name.into(),
        id: None,
    }
}

async fn create(app: &TestApp, who: &Person) -> String {
    call::<_, Workspace>(app, who, "Create", named("Toko"))
        .await
        .unwrap()
        .id
}

async fn invite(app: &TestApp, who: &Person, id: &str, email: &str, role: Role) -> Result<Invitation, String> {
    let request = InviteRequest {
        workspace_id: id.into(),
        email: email.into(),
        role: role as i32,
        language: "en".into(),
    };
    call(app, who, "Invite", request).await
}

async fn accept(app: &TestApp, who: &Person, invitation: &Invitation) -> Result<Workspace, String> {
    call(
        app,
        who,
        "AcceptInvitation",
        AcceptInvitationRequest {
            invitation_id: invitation.id.clone(),
        },
    )
    .await
}

async fn change(app: &TestApp, who: &Person, id: &str, whom: &Person, role: Role) -> Result<Done, String> {
    let request = ChangeRoleRequest {
        workspace_id: id.into(),
        user_id: whom.user_id.clone(),
        role: role as i32,
    };
    call(app, who, "ChangeRole", request).await
}

async fn remove(app: &TestApp, who: &Person, id: &str, whom: &Person) -> Result<Done, String> {
    call(
        app,
        who,
        "RemoveMember",
        RemoveMemberRequest {
            workspace_id: id.into(),
            user_id: whom.user_id.clone(),
        },
    )
    .await
}

async fn leave(app: &TestApp, who: &Person, id: &str) -> Result<Done, String> {
    call(
        app,
        who,
        "Leave",
        LeaveRequest {
            workspace_id: id.into(),
        },
    )
    .await
}

async fn members(app: &TestApp, who: &Person, id: &str) -> Result<MemberList, String> {
    call(
        app,
        who,
        "Members",
        MembersRequest {
            workspace_id: id.into(),
        },
    )
    .await
}

async fn join(app: &TestApp, owner: &Person, id: &str, email: &str, role: Role) -> Person {
    let person = Person::sign_up(app, email).await;
    let invitation = invite(app, owner, id, email, role).await.unwrap();
    accept(app, &person, &invitation).await.unwrap();
    person
}

#[tokio::test]
async fn everyone_starts_with_one_workspace_of_their_own() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let mine = list(&app, &ayu).await;
    assert_eq!(mine.len(), 1);
    assert!(mine[0].personal && mine[0].role() == Role::Owner);
    assert_eq!(
        invite(&app, &ayu, &mine[0].id, "budi@example.com", Role::Member)
            .await
            .unwrap_err(),
        "personal_workspace"
    );
    assert_eq!(leave(&app, &ayu, &mine[0].id).await.unwrap_err(), "personal_workspace");
}

#[tokio::test]
async fn inviting_someone_and_working_together() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let toko = create(&app, &ayu).await;
    let invitation = invite(&app, &ayu, &toko, "Budi@Example.com", Role::Member)
        .await
        .unwrap();
    assert!(app.mailbox.last_for("budi@example.com").text.contains("Toko"));
    assert_eq!(members(&app, &ayu, &toko).await.unwrap().invitations.len(), 1);

    let budi = Person::sign_up(&app, "budi@example.com").await;
    let waiting: InvitationList = call(&app, &budi, "MyInvitations", MyInvitationsRequest {})
        .await
        .unwrap();
    assert_eq!(
        (waiting.items[0].id.as_str(), waiting.items[0].workspace_name.as_str()),
        (invitation.id.as_str(), "Toko")
    );
    let joined = accept(&app, &budi, &invitation).await.unwrap();
    assert_eq!((joined.id.as_str(), joined.role()), (toko.as_str(), Role::Member));
    assert_eq!(list(&app, &budi).await.len(), 2);

    let seen = members(&app, &budi, &toko).await.unwrap();
    assert_eq!(seen.items.len(), 2);
    assert!(seen.invitations.is_empty());
    assert_eq!(
        invite(&app, &ayu, &toko, "budi@example.com", Role::Member)
            .await
            .unwrap_err(),
        "already_member"
    );
}

#[tokio::test]
async fn an_invitation_is_for_one_address_once_and_for_seven_days() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let budi = Person::sign_up(&app, "budi@example.com").await;
    let citra = Person::sign_up(&app, "citra@example.com").await;
    let toko = create(&app, &ayu).await;

    let invitation = invite(&app, &ayu, &toko, &budi.email, Role::Member).await.unwrap();
    assert_eq!(accept(&app, &citra, &invitation).await.unwrap_err(), "not_found");
    accept(&app, &budi, &invitation).await.unwrap();
    leave(&app, &budi, &toko).await.unwrap();
    assert_eq!(accept(&app, &budi, &invitation).await.unwrap_err(), "not_found");

    let invitation = invite(&app, &ayu, &toko, &citra.email, Role::Member).await.unwrap();
    sqlx::query("UPDATE invitations SET expires_at = expires_at - interval '7 days'")
        .execute(&app.db)
        .await
        .unwrap();
    assert_eq!(accept(&app, &citra, &invitation).await.unwrap_err(), "not_found");
    // Asking again starts the seven days over.
    let invitation = invite(&app, &ayu, &toko, &citra.email, Role::Member).await.unwrap();
    accept(&app, &citra, &invitation).await.unwrap();
}

#[tokio::test]
async fn a_cancelled_invitation_is_gone() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let budi = Person::sign_up(&app, "budi@example.com").await;
    let toko = create(&app, &ayu).await;
    let invitation = invite(&app, &ayu, &toko, &budi.email, Role::Member).await.unwrap();
    let request = CancelInvitationRequest {
        workspace_id: toko.clone(),
        invitation_id: invitation.id.clone(),
    };
    let _: Done = call(&app, &ayu, "CancelInvitation", request).await.unwrap();
    assert_eq!(accept(&app, &budi, &invitation).await.unwrap_err(), "not_found");
}

#[tokio::test]
async fn outsiders_cannot_tell_that_a_workspace_exists() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let eve = Person::sign_up(&app, "eve@example.com").await;
    let toko = create(&app, &ayu).await;
    let invitation = invite(&app, &ayu, &toko, "budi@example.com", Role::Member)
        .await
        .unwrap();
    for id in [toko.as_str(), NOWHERE, "not-an-id"] {
        let rename = RenameRequest {
            workspace_id: id.into(),
            name: "Mine".into(),
        };
        let cancel = CancelInvitationRequest {
            workspace_id: id.into(),
            invitation_id: invitation.id.clone(),
        };
        let answers = [
            call::<_, Workspace>(&app, &eve, "Rename", rename).await.unwrap_err(),
            call::<_, Done>(&app, &eve, "CancelInvitation", cancel)
                .await
                .unwrap_err(),
            members(&app, &eve, id).await.unwrap_err(),
            invite(&app, &eve, id, "x@example.com", Role::Member).await.unwrap_err(),
            change(&app, &eve, id, &ayu, Role::Member).await.unwrap_err(),
            remove(&app, &eve, id, &ayu).await.unwrap_err(),
            leave(&app, &eve, id).await.unwrap_err(),
        ];
        assert!(answers.iter().all(|key| key == "not_found"), "{id}: {answers:?}");
    }
    // Nor may someone use their own workspace to cancel another one's invitation.
    let own = create(&app, &eve).await;
    let cancel = CancelInvitationRequest {
        workspace_id: own,
        invitation_id: invitation.id,
    };
    assert_eq!(
        call::<_, Done>(&app, &eve, "CancelInvitation", cancel)
            .await
            .unwrap_err(),
        "not_found"
    );
}

#[tokio::test]
async fn every_method_needs_someone_signed_in() {
    let app = app().await;
    for method in foundation_workspaces::METHODS {
        let answer = app.post(&format!("/api/workspaces/{method}"), None, vec![]).await;
        assert_eq!((answer.status, answer.key().as_str()), (401, "signed_out"), "{method}");
    }
}

#[tokio::test]
async fn what_each_role_may_do() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let toko = create(&app, &ayu).await;
    let admin = join(&app, &ayu, &toko, "admin@example.com", Role::Admin).await;
    let member = join(&app, &ayu, &toko, "member@example.com", Role::Member).await;
    let other = join(&app, &ayu, &toko, "other@example.com", Role::Member).await;

    let rename = |name: &str| RenameRequest {
        workspace_id: toko.clone(),
        name: name.into(),
    };
    assert_eq!(
        call::<_, Workspace>(&app, &member, "Rename", rename("No"))
            .await
            .unwrap_err(),
        "forbidden"
    );
    assert_eq!(
        invite(&app, &member, &toko, "x@example.com", Role::Member)
            .await
            .unwrap_err(),
        "forbidden"
    );
    assert_eq!(remove(&app, &member, &toko, &other).await.unwrap_err(), "forbidden");
    assert_eq!(
        change(&app, &member, &toko, &member, Role::Owner).await.unwrap_err(),
        "forbidden"
    );

    let renamed: Workspace = call(&app, &admin, "Rename", rename(" Toko Baru ")).await.unwrap();
    assert_eq!(renamed.name, "Toko Baru");
    invite(&app, &admin, &toko, "x@example.com", Role::Member)
        .await
        .unwrap();
    assert_eq!(
        invite(&app, &admin, &toko, "y@example.com", Role::Owner)
            .await
            .unwrap_err(),
        "forbidden"
    );
    // An open invitation as owner isn't an admin's to weaken.
    invite(&app, &ayu, &toko, "z@example.com", Role::Owner).await.unwrap();
    assert_eq!(
        invite(&app, &admin, &toko, "z@example.com", Role::Member)
            .await
            .unwrap_err(),
        "forbidden"
    );
    assert_eq!(
        change(&app, &admin, &toko, &admin, Role::Owner).await.unwrap_err(),
        "forbidden"
    );
    assert_eq!(
        change(&app, &admin, &toko, &ayu, Role::Member).await.unwrap_err(),
        "forbidden"
    );
    assert_eq!(remove(&app, &admin, &toko, &ayu).await.unwrap_err(), "forbidden");
    remove(&app, &admin, &toko, &other).await.unwrap();
    assert_eq!(members(&app, &other, &toko).await.unwrap_err(), "not_found");

    change(&app, &ayu, &toko, &admin, Role::Owner).await.unwrap();
    leave(&app, &ayu, &toko).await.unwrap();
    assert_eq!(
        change(&app, &admin, &toko, &member, Role::Unspecified)
            .await
            .unwrap_err(),
        "invalid_role"
    );
}

#[tokio::test]
async fn the_last_owner_stays() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let toko = create(&app, &ayu).await;
    join(&app, &ayu, &toko, "admin@example.com", Role::Admin).await;
    assert_eq!(leave(&app, &ayu, &toko).await.unwrap_err(), "last_owner");
    assert_eq!(remove(&app, &ayu, &toko, &ayu).await.unwrap_err(), "last_owner");
    assert_eq!(
        change(&app, &ayu, &toko, &ayu, Role::Member).await.unwrap_err(),
        "last_owner"
    );
}

#[tokio::test]
async fn two_owners_leaving_at_the_same_moment_leave_one_behind() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let budi = Person::sign_up(&app, "budi@example.com").await;
    for _ in 0..10 {
        let toko = create(&app, &ayu).await;
        let invitation = invite(&app, &ayu, &toko, &budi.email, Role::Owner).await.unwrap();
        accept(&app, &budi, &invitation).await.unwrap();
        let (first, second) = tokio::join!(leave(&app, &ayu, &toko), leave(&app, &budi, &toko));
        assert_eq!(
            usize::from(first.is_ok()) + usize::from(second.is_ok()),
            1,
            "{first:?} {second:?}"
        );
    }
}

#[tokio::test]
async fn inviting_is_limited_and_a_failed_email_leaves_nothing_behind() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let toko = create(&app, &ayu).await;
    app.mailbox.fail_next();
    assert_eq!(
        invite(&app, &ayu, &toko, "x@example.com", Role::Member)
            .await
            .unwrap_err(),
        "try_again"
    );
    assert!(members(&app, &ayu, &toko).await.unwrap().invitations.is_empty());
    let mut last = Ok(());
    for n in 0..30 {
        last = invite(&app, &ayu, &toko, &format!("p{n}@example.com"), Role::Member)
            .await
            .map(|_| ());
    }
    assert_eq!(last.unwrap_err(), "limited");
}

#[tokio::test]
async fn a_workspace_keeps_the_id_that_a_device_gave_it() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let budi = Person::sign_up(&app, "budi@example.com").await;
    let id = "0199f0aa-7c1e-7000-8000-0000000000aa";
    let request = |name: &str| CreateRequest {
        id: Some(id.into()),
        ..named(name)
    };
    let made: Workspace = call(&app, &ayu, "Create", request("Toko")).await.unwrap();
    assert_eq!((made.id.as_str(), made.name.as_str()), (id, "Toko"));
    // A very late repeat.
    let again: Workspace = call(&app, &ayu, "Create", request("Toko")).await.unwrap();
    assert_eq!(again, made);
    let taken = call::<_, Workspace>(&app, &budi, "Create", request("Mine")).await;
    assert_eq!(taken.unwrap_err(), "id_taken");
    let wrong = CreateRequest {
        id: Some("shop".into()),
        ..named("Toko")
    };
    assert!(call::<_, Workspace>(&app, &ayu, "Create", wrong).await.is_err());
}

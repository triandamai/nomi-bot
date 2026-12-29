use foundation_proto::projects::*;
use foundation_proto::tasks::*;
use foundation_test_support::{Person, app};
use uuid::Uuid;

#[tokio::test]
async fn project_create_and_assign_work_creates_plan_task() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;

    let project: Project = app
        .command(
            "projects/Create",
            &ayu.access_token,
            Uuid::now_v7(),
            &CreateProject {
                id: Uuid::now_v7().to_string(),
                workspace_id: ayu.workspace_id.clone(),
                name: "Launch Plan".into(),
                description: "Q1 launch".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(project.name, "Launch Plan");

    let assigned: WorkAssigned = app
        .command(
            "projects/AssignWork",
            &ayu.access_token,
            Uuid::now_v7(),
            &AssignWorkRequest {
                workspace_id: ayu.workspace_id.clone(),
                project_id: project.id.clone(),
                instruction: "Draft launch checklist".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(assigned.subtasks_created, 1);

    let tasks: TaskList = app
        .call(
            "tasks/List",
            Some(&ayu.access_token),
            &ListTasks {
                workspace_id: ayu.workspace_id.clone(),
                project_id: Some(project.id),
                after_id: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(tasks.items.len(), 1);
    assert_eq!(tasks.items[0].id, assigned.plan_task_id);
    assert!(tasks.items[0].is_plan);
}

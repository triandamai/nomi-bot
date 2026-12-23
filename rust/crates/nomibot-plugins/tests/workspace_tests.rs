use nomibot_plugins::{register_builtin_tools, resolve_safe_path, SkillEngine, ToolContext, ToolOutcome, ToolRegistry};
use nomibot_storage::Storage;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;

async fn run_tool(workspace: &Path, name: &str, input: Value) -> ToolOutcome {
    let storage = Storage::open_in_memory().unwrap();
    let registry = ToolRegistry::new();
    register_builtin_tools(&registry, storage.clone(), Arc::new(SkillEngine::new(storage, vec![])));
    let ctx = ToolContext {
        agent_id: "atlas".into(),
        agent_name: "Atlas".into(),
        conversation_id: "atlas".into(),
        thread_id: "t1".into(),
        workspace_dir: workspace.to_path_buf(),
        confined: true,
    };
    registry.execute(name, &ctx, input).await
}

#[test]
fn absolute_path_cannot_climb_out_of_the_workspace() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path().join("project");
    std::fs::create_dir(&workspace).unwrap();
    let climbing = workspace.join("../secret.txt");
    assert!(resolve_safe_path(&workspace, climbing.to_str().unwrap(), true).is_err());
    assert!(resolve_safe_path(&workspace, climbing.to_str().unwrap(), false).is_ok());
    let inside = workspace.join("src/new/main.rs");
    assert_eq!(resolve_safe_path(&workspace, inside.to_str().unwrap(), true).unwrap(), inside);
}

#[test]
fn workspace_that_does_not_exist_yet_can_be_written_to() {
    let root = tempfile::tempdir().unwrap();
    assert!(resolve_safe_path(&root.path().join("later"), "a.txt", true).is_ok());
}

#[cfg(unix)]
#[tokio::test]
async fn links_that_lead_out_of_the_workspace_are_refused() {
    use std::os::unix::fs::symlink;
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path().join("project");
    let outside = root.path().join("outside");
    std::fs::create_dir_all(workspace.join("src")).unwrap();
    std::fs::create_dir(&outside).unwrap();
    std::fs::write(outside.join("secret.txt"), "token").unwrap();
    symlink(&outside, workspace.join("out")).unwrap();
    symlink(outside.join("later.txt"), workspace.join("later.txt")).unwrap();
    symlink(workspace.join("src"), workspace.join("code")).unwrap();

    assert!(run_tool(&workspace, "read_file", json!({"path": "out/secret.txt"})).await.is_error);
    assert!(run_tool(&workspace, "write_file", json!({"path": "out/new/x.txt", "content": "x"})).await.is_error);
    assert!(run_tool(&workspace, "write_file", json!({"path": "later.txt", "content": "x"})).await.is_error);
    assert!(run_tool(&workspace, "list_files", json!({"path": "out"})).await.is_error);
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 1);
    assert!(!run_tool(&workspace, "write_file", json!({"path": "code/a.rs", "content": "x"})).await.is_error);
}

#[cfg(unix)]
#[tokio::test]
async fn long_output_with_wide_characters_is_shortened() {
    let workspace = tempfile::tempdir().unwrap();
    let text = format!("x{}", "é".repeat(20_000));
    std::fs::write(workspace.path().join("long.txt"), &text).unwrap();
    let command = run_tool(workspace.path(), "run_command", json!({"command": "cat long.txt"})).await;
    let read = run_tool(workspace.path(), "read_file", json!({"path": "long.txt"})).await;
    for out in [command, read] {
        assert!(!out.is_error && out.text.ends_with("…(truncated)"));
    }
}

#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn command_is_ended_when_it_times_out() {
    let workspace = tempfile::tempdir().unwrap();
    let out = run_tool(workspace.path(), "run_command", json!({"command": "sleep 1; touch late.txt"})).await;
    assert!(out.is_error && out.text.contains("timed out"), "{}", out.text);
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert!(!workspace.path().join("late.txt").exists());
}

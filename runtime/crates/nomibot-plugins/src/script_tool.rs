use crate::tool_plugin::{ToolContext, ToolOutcome, ToolPlugin, ToolSpec};
use async_trait::async_trait;
use nomibot_core::CustomToolManifest;
use serde_json::Value;
use std::process::Stdio;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

/// Tier 3 local CLI/script tool plugin (JSON stdin -> stdout/stderr, confined to agent workspace).
pub struct ScriptToolPlugin {
    manifest: CustomToolManifest,
}

impl ScriptToolPlugin {
    pub fn new(manifest: CustomToolManifest) -> Self {
        Self { manifest }
    }
}

#[async_trait]
impl ToolPlugin for ScriptToolPlugin {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: self.manifest.name.clone(),
            description: self.manifest.description.clone(),
            input_schema: self.manifest.input_schema.clone(),
            read_only: self.manifest.read_only,
            destructive: self.manifest.destructive,
            source: format!("custom:script:{}", self.manifest.id),
        }
    }

    async fn execute(&self, ctx: &ToolContext, input: Value) -> ToolOutcome {
        let Some(cmd_bin) = self.manifest.command.as_deref().filter(|s| !s.trim().is_empty()) else {
            return ToolOutcome::err("Script tool is missing its command.");
        };

        let _ = std::fs::create_dir_all(&ctx.workspace_dir);
        let mut child = match Command::new(cmd_bin)
            .args(&self.manifest.args)
            .current_dir(&ctx.workspace_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => return ToolOutcome::err(format!("Could not start script '{cmd_bin}': {e}")),
        };

        if let Some(mut stdin) = child.stdin.take() {
            let payload = serde_json::to_vec(&input).unwrap_or_default();
            let _ = stdin.write_all(&payload).await;
            let _ = stdin.shutdown().await;
        }

        match tokio::time::timeout(std::time::Duration::from_secs(30), child.wait_with_output()).await {
            Ok(Ok(out)) => {
                let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                if out.status.success() {
                    ToolOutcome::ok(if stdout.is_empty() { stderr } else { stdout })
                } else {
                    let msg = if stderr.is_empty() { stdout } else { stderr };
                    ToolOutcome::err(format!("Script exited with {}: {msg}", out.status))
                }
            }
            Ok(Err(e)) => ToolOutcome::err(format!("Script failed: {e}")),
            Err(_) => ToolOutcome::err("Script timed out after 30 seconds."),
        }
    }
}

use crate::http_tool::HttpToolPlugin;
use crate::mcp_client::sync_mcp_server_tools;
use crate::script_tool::ScriptToolPlugin;
use crate::secret_store::SecretStore;
use crate::skill_engine::SkillEngine;
use crate::tool_plugin::ToolRegistry;
use crate::wasm_tool::WasmToolPlugin;
use nomibot_core::{validate_plugin_bundle, CoreError, CustomToolKind, CustomToolManifest, PluginBundleManifest};
use nomibot_storage::Storage;
use std::sync::Arc;

pub fn register_custom_tool(
    registry: &ToolRegistry,
    manifest: CustomToolManifest,
    http: reqwest::Client,
    secrets: Arc<dyn SecretStore>,
) -> Result<(), CoreError> {
    if !manifest.enabled {
        registry.unregister(&manifest.name);
        return Ok(());
    }
    match manifest.kind {
        CustomToolKind::Http => registry.register(Arc::new(HttpToolPlugin::new(manifest, http, secrets))),
        CustomToolKind::Wasm => {
            let plugin = WasmToolPlugin::from_manifest(manifest)
                .map_err(|e| CoreError::plugin("wasm", e))?;
            registry.register(Arc::new(plugin));
        }
        CustomToolKind::Script => registry.register(Arc::new(ScriptToolPlugin::new(manifest))),
    }
    Ok(())
}

pub async fn install_plugin_bundle(
    storage: &Storage,
    registry: &ToolRegistry,
    skills: &SkillEngine,
    http: reqwest::Client,
    secrets: Arc<dyn SecretStore>,
    bundle: PluginBundleManifest,
) -> Result<(), CoreError> {
    validate_plugin_bundle(&bundle)?;

    for tool in &bundle.tools {
        storage.upsert_custom_tool(tool)?;
        let _ = register_custom_tool(registry, tool.clone(), http.clone(), secrets.clone());
    }
    for mcp in &bundle.mcp_servers {
        storage.upsert_mcp_server(mcp)?;
        let _ = sync_mcp_server_tools(registry, mcp.clone(), http.clone(), secrets.clone()).await;
    }
    for skill in &bundle.skills {
        skills.install_local_skill(&skill.slug, &skill.skill_md, &skill.references, None)?;
    }
    for routine in &bundle.routines {
        storage.upsert_routine(routine)?;
    }
    storage.upsert_installed_plugin(&bundle)?;
    Ok(())
}

pub fn uninstall_plugin_bundle(
    storage: &Storage,
    registry: &ToolRegistry,
    slug: &str,
) -> Result<bool, CoreError> {
    let removed = storage.delete_installed_plugin(slug)?;
    if removed {
        registry.clear_by_source(&format!("plugin:{slug}:"));
    }
    Ok(removed)
}

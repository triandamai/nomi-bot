use crate::tool_plugin::{ToolContext, ToolOutcome, ToolPlugin, ToolSpec};
use async_trait::async_trait;
use nomibot_core::CustomToolManifest;
use serde_json::Value;
use wasmi::{Engine, Linker, Module, Store};

pub const DEFAULT_WASM_FUEL: u64 = 5_000_000;

/// Tier 2 sandboxed WASM tool host using `wasmi` interpreter (cross-platform, zero JIT).
///
/// Supports two simple plugin ABIs:
/// 1. String/JSON ABI: exports `memory`, `alloc(len: i32) -> i32`, `call(ptr: i32, len: i32) -> i64`
///    where the returned i64 packs `(out_ptr << 32) | out_len`.
/// 2. Simple numeric smoke ABI: exports `run(a: i32, b: i32) -> i32`.
pub struct WasmToolPlugin {
    manifest: CustomToolManifest,
    wasm_bytes: Vec<u8>,
    fuel_limit: u64,
}

impl WasmToolPlugin {
    pub fn from_bytes(manifest: CustomToolManifest, wasm_bytes: Vec<u8>) -> Self {
        Self { manifest, wasm_bytes, fuel_limit: DEFAULT_WASM_FUEL }
    }

    pub fn from_manifest(manifest: CustomToolManifest) -> Result<Self, String> {
        let path = manifest.wasm_path.as_deref().ok_or("Missing wasm_path")?;
        let bytes = std::fs::read(path).map_err(|e| format!("Could not read WASM module '{path}': {e}"))?;
        Ok(Self::from_bytes(manifest, bytes))
    }

    pub fn with_fuel_limit(mut self, fuel: u64) -> Self {
        self.fuel_limit = fuel;
        self
    }

    fn run_sync(&self, input: &Value) -> Result<String, String> {
        let mut config = wasmi::Config::default();
        config.consume_fuel(true);
        let engine = Engine::new(&config);
        let module = Module::new(&engine, &self.wasm_bytes)
            .map_err(|e| format!("Invalid WASM module: {e}"))?;
        let mut store = Store::new(&engine, ());
        store.set_fuel(self.fuel_limit).map_err(|e| format!("Fuel error: {e}"))?;
        let linker = Linker::<()>::new(&engine);
        let instance = linker
            .instantiate_and_start(&mut store, &module)
            .map_err(|e| format!("Failed instantiating WASM module: {e}"))?;

        let export_name = self.manifest.wasm_export.as_deref().unwrap_or("call");

        // Try JSON ABI first
        if let (Some(memory), Ok(alloc), Ok(call_fn)) = (
            instance.get_memory(&store, "memory"),
            instance.get_typed_func::<i32, i32>(&store, "alloc"),
            instance.get_typed_func::<(i32, i32), i64>(&store, export_name),
        ) {
            let input_bytes = serde_json::to_vec(input).unwrap_or_default();
            let ptr = alloc
                .call(&mut store, input_bytes.len() as i32)
                .map_err(|e| format!("WASM alloc failed: {e}"))?;
            memory
                .write(&mut store, ptr as usize, &input_bytes)
                .map_err(|e| format!("WASM memory write failed: {e}"))?;
            let packed = call_fn
                .call(&mut store, (ptr, input_bytes.len() as i32))
                .map_err(|e| format!("WASM execution failed (or exceeded fuel): {e}"))?;
            let out_ptr = ((packed as u64) >> 32) as usize;
            let out_len = ((packed as u64) & 0xFFFF_FFFF) as usize;
            if out_len > 1_000_000 {
                return Err("WASM output exceeds 1 MB limit.".into());
            }
            let mut buf = vec![0u8; out_len];
            memory
                .read(&store, out_ptr, &mut buf)
                .map_err(|e| format!("WASM memory read failed: {e}"))?;
            return Ok(String::from_utf8_lossy(&buf).into_owned());
        }

        // Fallback numeric ABI (`run(a, b) -> i32`)
        if let Ok(run_fn) = instance.get_typed_func::<(i32, i32), i32>(&store, export_name) {
            let a = input.get("a").and_then(Value::as_i64).unwrap_or(0) as i32;
            let b = input.get("b").and_then(Value::as_i64).unwrap_or(0) as i32;
            let res = run_fn
                .call(&mut store, (a, b))
                .map_err(|e| format!("WASM execution failed (or exceeded fuel): {e}"))?;
            return Ok(res.to_string());
        }

        Err(format!("WASM module does not export supported function '{export_name}'."))
    }
}

#[async_trait]
impl ToolPlugin for WasmToolPlugin {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: self.manifest.name.clone(),
            description: self.manifest.description.clone(),
            input_schema: self.manifest.input_schema.clone(),
            read_only: self.manifest.read_only,
            destructive: self.manifest.destructive,
            source: format!("custom:wasm:{}", self.manifest.id),
        }
    }

    async fn execute(&self, _ctx: &ToolContext, input: Value) -> ToolOutcome {
        match self.run_sync(&input) {
            Ok(text) => ToolOutcome::ok(text),
            Err(err) => ToolOutcome::err(err),
        }
    }
}

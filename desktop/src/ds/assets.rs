use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

pub struct NomiAssets;

impl AssetSource for NomiAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        gpui_component_assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_component_assets::Assets.list(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_source_serves_bundled_icons() {
        let icons = NomiAssets.list("icons/").unwrap();
        assert!(!icons.is_empty());
    }
}

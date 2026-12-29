use serde::{Deserialize, Serialize};

pub const SUPPORTED_SCHEMA_VERSION: u32 = 1;
pub const SUPPORTED_API_VERSION: u32 = 1;
pub const ALLOWED_CAPABILITIES: [&str; 4] =
    ["session.read", "storage", "ui.toast", "ui.clipboard"];
const RESERVED_IDS: [&str; 1] = ["store"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginWindowSize {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginManifest {
    pub schema_version: u32,
    pub api_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub icon: String,
    pub tile: String,
    pub window: PluginWindowSize,
    #[serde(default)]
    pub capabilities: Vec<String>,
}

impl PluginManifest {
    pub fn supports(&self, capability: &str) -> bool {
        self.capabilities.iter().any(|item| item == capability)
    }
}

fn valid_slug(value: &str, max_len: usize) -> bool {
    let bytes = value.as_bytes();
    if bytes.is_empty() || bytes.len() > max_len {
        return false;
    }
    let first = bytes[0] as char;
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    bytes
        .iter()
        .all(|byte| matches!(*byte as char, 'a'..='z' | '0'..='9' | '-'))
}

fn valid_version(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > 32 || trimmed != value {
        return false;
    }
    trimmed
        .split('.')
        .all(|part| !part.is_empty() && part.chars().all(|ch| ch.is_ascii_digit()))
}

pub fn validate_manifest(manifest: &PluginManifest) -> Result<(), String> {
    if manifest.schema_version != SUPPORTED_SCHEMA_VERSION {
        return Err(format!(
            "不支持的插件清单版本：{}（需要 {}）",
            manifest.schema_version, SUPPORTED_SCHEMA_VERSION
        ));
    }
    if manifest.api_version != SUPPORTED_API_VERSION {
        return Err(format!(
            "不支持的插件 API 版本：{}（需要 {}）",
            manifest.api_version, SUPPORTED_API_VERSION
        ));
    }
    if !valid_slug(&manifest.id, 48) || RESERVED_IDS.contains(&manifest.id.as_str()) {
        return Err(format!("插件标识不合法或已被保留：{}", manifest.id));
    }
    let name = manifest.name.trim();
    if name.is_empty() || name.chars().count() > 40 || name != manifest.name {
        return Err("插件名称不合法".into());
    }
    if manifest.description.chars().count() > 120 {
        return Err("插件描述过长（最多 120 字）".into());
    }
    if !valid_version(&manifest.version) {
        return Err(format!("插件版本号不合法：{}", manifest.version));
    }
    if !valid_slug(&manifest.icon, 32) {
        return Err("插件图标标识不合法".into());
    }
    if !manifest.tile.starts_with("tile-") || !valid_slug(&manifest.tile, 40) {
        return Err("插件色块标识不合法（需要 tile- 前缀）".into());
    }
    if !(320..=2000).contains(&manifest.window.width)
        || !(240..=1400).contains(&manifest.window.height)
    {
        return Err("插件默认窗口尺寸超出范围".into());
    }
    let mut seen = std::collections::BTreeSet::new();
    for capability in &manifest.capabilities {
        if !ALLOWED_CAPABILITIES.contains(&capability.as_str()) {
            return Err(format!("未知插件能力：{capability}"));
        }
        if !seen.insert(capability.as_str()) {
            return Err(format!("重复声明的插件能力：{capability}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PluginManifest {
        PluginManifest {
            schema_version: 1,
            api_version: 1,
            id: "about".into(),
            name: "系统信息".into(),
            version: "1.0.0".into(),
            description: "硬件、系统与安全信息".into(),
            icon: "about".into(),
            tile: "tile-about".into(),
            window: PluginWindowSize { width: 780, height: 560 },
            capabilities: vec!["session.read".into(), "storage".into()],
        }
    }

    #[test]
    fn accepts_valid_manifest() {
        assert!(validate_manifest(&sample()).is_ok());
    }

    #[test]
    fn rejects_unknown_or_duplicate_capabilities() {
        let mut manifest = sample();
        manifest.capabilities.push("shell.exec".into());
        assert!(validate_manifest(&manifest).is_err());

        let mut manifest = sample();
        manifest.capabilities.push("session.read".into());
        assert!(validate_manifest(&manifest).is_err());
    }

    #[test]
    fn rejects_reserved_id_and_bad_paths() {
        let mut manifest = sample();
        manifest.id = "store".into();
        assert!(validate_manifest(&manifest).is_err());

        let mut manifest = sample();
        manifest.id = "../escape".into();
        assert!(validate_manifest(&manifest).is_err());

        let mut manifest = sample();
        manifest.version = "v1.0".into();
        assert!(validate_manifest(&manifest).is_err());
    }

    #[test]
    fn rejects_invalid_window_bounds() {
        let mut manifest = sample();
        manifest.window.width = 100;
        assert!(validate_manifest(&manifest).is_err());
        manifest.window.width = 780;
        manifest.window.height = 2000;
        assert!(validate_manifest(&manifest).is_err());
    }
}

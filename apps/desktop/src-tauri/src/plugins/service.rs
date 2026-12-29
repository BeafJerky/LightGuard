use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use super::manifest::{validate_manifest, PluginManifest};
use super::package::{extract_package, read_manifest_from_zip};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginInfo {
    pub manifest: PluginManifest,
    pub installed: bool,
    pub enabled: bool,
    pub builtin: bool,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct RegistryEntry {
    #[serde(default)]
    enabled: bool,
    #[serde(default = "default_source")]
    source: String,
}

fn default_source() -> String {
    "builtin".into()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Registry {
    #[serde(default)]
    plugins: BTreeMap<String, RegistryEntry>,
}

pub struct PluginService {
    root: PathBuf,
    installed_dir: PathBuf,
    data_dir: PathBuf,
    registry_file: PathBuf,
    builtin_dirs: Vec<PathBuf>,
    registry: Mutex<Registry>,
}

impl PluginService {
    pub fn new(local_root: &Path, builtin_dirs: Vec<PathBuf>) -> Self {
        let root = local_root.join("plugins");
        let installed_dir = root.join("installed");
        let data_dir = root.join("data");
        let registry_file = root.join("registry.json");
        let registry = load_registry(&registry_file);
        Self {
            root,
            installed_dir,
            data_dir,
            registry_file,
            builtin_dirs,
            registry: Mutex::new(registry),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn builtin_dirs(&self) -> &[PathBuf] {
        &self.builtin_dirs
    }

    fn persist(&self, registry: &Registry) -> Result<(), String> {
        fs::create_dir_all(&self.root).map_err(|error| format!("创建插件目录失败：{error}"))?;
        let raw = serde_json::to_vec_pretty(registry)
            .map_err(|error| format!("序列化插件注册表失败：{error}"))?;
        let temp = self.registry_file.with_extension("json.tmp");
        fs::write(&temp, raw).map_err(|error| format!("写入插件注册表失败：{error}"))?;
        fs::rename(&temp, &self.registry_file)
            .map_err(|error| format!("保存插件注册表失败：{error}"))
    }

    fn builtin_packages(&self) -> BTreeMap<String, (PluginManifest, PathBuf)> {
        let mut packages = BTreeMap::new();
        for dir in &self.builtin_dirs {
            let Ok(entries) = fs::read_dir(dir) else { continue };
            let mut paths: Vec<PathBuf> = entries
                .filter_map(|entry| entry.ok().map(|item| item.path()))
                .filter(|path| {
                    path.extension()
                        .and_then(|value| value.to_str())
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("lgp"))
                })
                .collect();
            paths.sort();
            for path in paths {
                match read_manifest_from_zip(&path) {
                    Ok(manifest) => {
                        packages.entry(manifest.id.clone()).or_insert((manifest, path));
                    }
                    Err(error) => {
                        eprintln!("[lightguard] 跳过无效内置插件包 {}：{error}", path.display());
                    }
                }
            }
        }
        packages
    }

    fn read_installed_manifest(&self, id: &str) -> Option<PluginManifest> {
        let path = self.installed_dir.join(id).join("manifest.json");
        let raw = fs::read_to_string(path).ok()?;
        let manifest: PluginManifest = serde_json::from_str(&raw).ok()?;
        validate_manifest(&manifest).ok()?;
        (manifest.id == id).then_some(manifest)
    }

    pub fn ensure_defaults(&self) -> Result<(), String> {
        let packages = self.builtin_packages();
        if packages.is_empty() {
            return Ok(());
        }
        if !self.registry_file.exists() {
            let mut errors = Vec::new();
            for id in packages.keys() {
                if let Err(error) = self.install_builtin(id) {
                    errors.push(format!("{id}: {error}"));
                }
            }
            return if errors.is_empty() {
                Ok(())
            } else {
                Err(format!("内置插件初始化失败：{}", errors.join("；")))
            };
        }
        // 升级后同步已安装的内置插件到随包版本；用户卸载过或本地覆盖的插件不自动装回。
        let installed: Vec<String> = self
            .registry
            .lock()
            .map_err(|_| "插件注册表被占用".to_string())?
            .plugins
            .iter()
            .filter(|(_, entry)| entry.source == "builtin")
            .map(|(id, _)| id.clone())
            .collect();
        let mut errors = Vec::new();
        for id in installed {
            let Some((bundled, path)) = packages.get(&id) else {
                continue;
            };
            let up_to_date = self
                .read_installed_manifest(&id)
                .is_some_and(|manifest| manifest.version == bundled.version);
            if up_to_date {
                continue;
            }
            if let Err(error) = self.install_package(path) {
                errors.push(format!("{id}: {error}"));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(format!("内置插件更新失败：{}", errors.join("；")))
        }
    }

    fn install_package(&self, path: &Path) -> Result<PluginManifest, String> {
        let manifest = read_manifest_from_zip(path)?;
        fs::create_dir_all(&self.installed_dir)
            .map_err(|error| format!("创建插件安装目录失败：{error}"))?;
        let staging = self
            .installed_dir
            .join(format!(".{}.staging", manifest.id));
        extract_package(path, &staging)?;
        let target = self.installed_dir.join(&manifest.id);
        if target.exists() {
            if let Err(error) = fs::remove_dir_all(&target) {
                let _ = fs::remove_dir_all(&staging);
                return Err(format!("替换旧插件文件失败：{error}"));
            }
        }
        if let Err(error) = fs::rename(&staging, &target) {
            let _ = fs::remove_dir_all(&staging);
            return Err(format!("落位插件文件失败：{error}"));
        }
        Ok(manifest)
    }

    pub fn list(&self) -> Result<Vec<PluginInfo>, String> {
        let builtin = self.builtin_packages();
        let registry = self.registry.lock().map_err(|_| "插件注册表被占用".to_string())?;
        let mut result: BTreeMap<String, PluginInfo> = BTreeMap::new();
        for (id, (manifest, _)) in &builtin {
            result.insert(
                id.clone(),
                PluginInfo {
                    manifest: manifest.clone(),
                    installed: false,
                    enabled: false,
                    builtin: true,
                    source: None,
                },
            );
        }
        for (id, entry) in &registry.plugins {
            let Some(manifest) = self.read_installed_manifest(id) else {
                continue;
            };
            let is_builtin = builtin.contains_key(id);
            result.insert(
                id.clone(),
                PluginInfo {
                    manifest,
                    installed: true,
                    enabled: entry.enabled,
                    builtin: is_builtin,
                    source: Some(entry.source.clone()),
                },
            );
        }
        let mut values: Vec<PluginInfo> = result.into_values().collect();
        values.sort_by(|a, b| a.manifest.name.cmp(&b.manifest.name));
        Ok(values)
    }

    pub fn install_builtin(&self, id: &str) -> Result<PluginInfo, String> {
        validate_plugin_id(id)?;
        let packages = self.builtin_packages();
        let (_, path) = packages
            .get(id)
            .ok_or_else(|| format!("内置源中不存在插件：{id}"))?;
        self.install_from_path(path, "builtin")
    }

    pub fn install_local(&self, path: &Path) -> Result<PluginInfo, String> {
        self.install_from_path(path, "local")
    }

    fn install_from_path(&self, path: &Path, source: &str) -> Result<PluginInfo, String> {
        let manifest = self.install_package(path)?;
        let target = self.installed_dir.join(&manifest.id);
        let mut registry = self.registry.lock().map_err(|_| "插件注册表被占用".to_string())?;
        registry.plugins.insert(
            manifest.id.clone(),
            RegistryEntry {
                enabled: true,
                source: source.to_string(),
            },
        );
        if let Err(error) = self.persist(&registry) {
            registry.plugins.remove(&manifest.id);
            let _ = fs::remove_dir_all(&target);
            return Err(error);
        }
        let builtin = source == "builtin" || self.builtin_packages().contains_key(&manifest.id);
        Ok(PluginInfo {
            manifest,
            installed: true,
            enabled: true,
            builtin,
            source: Some(source.to_string()),
        })
    }

    pub fn set_enabled(&self, id: &str, enabled: bool) -> Result<(), String> {
        validate_plugin_id(id)?;
        let mut registry = self.registry.lock().map_err(|_| "插件注册表被占用".to_string())?;
        let previous = {
            let entry = registry
                .plugins
                .get_mut(id)
                .ok_or_else(|| format!("插件未安装：{id}"))?;
            let previous = entry.enabled;
            entry.enabled = enabled;
            previous
        };
        if let Err(error) = self.persist(&registry) {
            if let Some(entry) = registry.plugins.get_mut(id) {
                entry.enabled = previous;
            }
            return Err(error);
        }
        Ok(())
    }

    pub fn uninstall(&self, id: &str) -> Result<(), String> {
        validate_plugin_id(id)?;
        let mut registry = self.registry.lock().map_err(|_| "插件注册表被占用".to_string())?;
        let directory = self.installed_dir.join(id);
        if !registry.plugins.contains_key(id) && !directory.exists() {
            return Err(format!("插件未安装：{id}"));
        }
        registry.plugins.remove(id);
        self.persist(&registry)?;
        if directory.exists() {
            fs::remove_dir_all(&directory)
                .map_err(|error| format!("删除插件文件失败：{error}"))?;
        }
        let data = self.data_dir.join(format!("{id}.json"));
        if data.exists() {
            let _ = fs::remove_file(data);
        }
        let webview_root = self.data_dir.join("webview");
        if let Ok(entries) = fs::read_dir(&webview_root) {
            let prefix = format!("{id}-");
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name == *id || name.starts_with(&prefix) {
                    let _ = fs::remove_dir_all(entry.path());
                }
            }
        }
        Ok(())
    }

    pub fn enabled_manifest(&self, id: &str) -> Result<(PluginManifest, PathBuf), String> {
        validate_plugin_id(id)?;
        let registry = self.registry.lock().map_err(|_| "插件注册表被占用".to_string())?;
        let entry = registry
            .plugins
            .get(id)
            .ok_or_else(|| format!("插件未安装：{id}"))?;
        if !entry.enabled {
            return Err(format!("插件已禁用：{id}"));
        }
        drop(registry);
        let manifest = self
            .read_installed_manifest(id)
            .ok_or_else(|| format!("插件文件缺失或损坏：{id}"))?;
        let assets = self.installed_dir.join(id);
        if !assets.join("index.html").is_file() {
            return Err(format!("插件缺少入口文件：{id}"));
        }
        Ok((manifest, assets))
    }

    pub fn installed_ids(&self) -> Vec<String> {
        self.registry
            .lock()
            .map(|registry| registry.plugins.keys().cloned().collect())
            .unwrap_or_default()
    }
}

fn load_registry(path: &Path) -> Registry {
    let Ok(raw) = fs::read_to_string(path) else {
        return Registry::default();
    };
    match serde_json::from_str::<Registry>(&raw) {
        Ok(registry) => registry,
        Err(error) => {
            eprintln!("[lightguard] 插件注册表损坏，已按空注册表启动：{error}");
            Registry::default()
        }
    }
}

pub fn validate_plugin_id(id: &str) -> Result<(), String> {
    let manifest = PluginManifest {
        schema_version: super::manifest::SUPPORTED_SCHEMA_VERSION,
        api_version: super::manifest::SUPPORTED_API_VERSION,
        id: id.to_string(),
        name: "x".into(),
        version: "0.0.1".into(),
        description: String::new(),
        icon: "about".into(),
        tile: "tile-about".into(),
        window: super::manifest::PluginWindowSize { width: 640, height: 420 },
        capabilities: Vec::new(),
    };
    validate_manifest(&manifest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::manifest::PluginWindowSize;
    use crate::plugins::package::test_support::write_test_package;
    use tempfile::tempdir;

    fn manifest(id: &str) -> PluginManifest {
        PluginManifest {
            schema_version: 1,
            api_version: 1,
            id: id.into(),
            name: format!("插件 {id}"),
            version: "1.0.0".into(),
            description: "测试".into(),
            icon: "about".into(),
            tile: "tile-about".into(),
            window: PluginWindowSize { width: 640, height: 420 },
            capabilities: vec!["session.read".into()],
        }
    }

    fn builtin_dir(dir: &Path) {
        fs::create_dir_all(dir).unwrap();
        write_test_package(&dir.join("about.lgp"), &manifest("about"), &[]);
    }

    #[test]
    fn installs_builtin_defaults_only_on_first_run() {
        let local = tempdir().unwrap();
        let builtin = tempdir().unwrap();
        builtin_dir(builtin.path());
        let service = PluginService::new(local.path(), vec![builtin.path().to_path_buf()]);
        service.ensure_defaults().unwrap();
        let list = service.list().unwrap();
        assert!(list[0].installed && list[0].enabled);

        service.uninstall("about").unwrap();
        let reloaded = PluginService::new(local.path(), vec![builtin.path().to_path_buf()]);
        reloaded.ensure_defaults().unwrap();
        let after = reloaded.list().unwrap();
        assert!(!after[0].installed, "用户卸载后不应在重启时自动恢复");
    }

    #[test]
    fn syncs_installed_builtin_plugins_on_upgrade_without_restoring_uninstalled() {
        let local = tempdir().unwrap();
        let builtin = tempdir().unwrap();
        fs::create_dir_all(builtin.path()).unwrap();
        let mut v1 = manifest("about");
        v1.version = "1.0.0".into();
        write_test_package(&builtin.path().join("about.lgp"), &v1, &[]);
        let service = PluginService::new(local.path(), vec![builtin.path().to_path_buf()]);
        service.ensure_defaults().unwrap();
        service.set_enabled("about", false).unwrap();

        let mut v2 = manifest("about");
        v2.version = "1.1.0".into();
        write_test_package(&builtin.path().join("about.lgp"), &v2, &[]);
        let upgraded = PluginService::new(local.path(), vec![builtin.path().to_path_buf()]);
        upgraded.ensure_defaults().unwrap();
        let list = upgraded.list().unwrap();
        assert_eq!(list[0].manifest.version, "1.1.0");
        assert!(list[0].installed);
        assert!(!list[0].enabled, "升级内置插件应保留禁用状态");

        upgraded.uninstall("about").unwrap();
        let mut v3 = manifest("about");
        v3.version = "1.2.0".into();
        write_test_package(&builtin.path().join("about.lgp"), &v3, &[]);
        let after_uninstall = PluginService::new(local.path(), vec![builtin.path().to_path_buf()]);
        after_uninstall.ensure_defaults().unwrap();
        let list = after_uninstall.list().unwrap();
        assert!(!list[0].installed, "用户卸载过的内置插件不应自动恢复");
    }

    #[test]
    fn lists_builtin_catalog_before_install() {
        let local = tempdir().unwrap();
        let builtin = tempdir().unwrap();
        builtin_dir(builtin.path());
        let service = PluginService::new(local.path(), vec![builtin.path().to_path_buf()]);
        let list = service.list().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].manifest.id, "about");
        assert!(!list[0].installed);
        assert!(list[0].builtin);
    }

    #[test]
    fn installs_disables_reinstalls_and_uninstalls_builtin() {
        let local = tempdir().unwrap();
        let builtin = tempdir().unwrap();
        builtin_dir(builtin.path());
        let service = PluginService::new(local.path(), vec![builtin.path().to_path_buf()]);

        let info = service.install_builtin("about").unwrap();
        assert!(info.installed && info.enabled && info.builtin);
        let (enabled, assets) = service.enabled_manifest("about").unwrap();
        assert_eq!(enabled.id, "about");
        assert!(assets.join("index.html").is_file());

        service.set_enabled("about", false).unwrap();
        assert!(service.enabled_manifest("about").is_err());

        service.uninstall("about").unwrap();
        assert!(service.enabled_manifest("about").is_err());
        let list = service.list().unwrap();
        assert_eq!(list.len(), 1);
        assert!(!list[0].installed);
        assert!(service.uninstall("about").is_err());

        service.install_builtin("about").unwrap();
        assert!(service.enabled_manifest("about").is_ok());
    }

    #[test]
    fn installs_local_package_and_records_source() {
        let local = tempdir().unwrap();
        let builtin = tempdir().unwrap();
        let packages = tempdir().unwrap();
        builtin_dir(builtin.path());
        let source = packages.path().join("custom.lgp");
        write_test_package(&source, &manifest("custom"), &[]);
        let service = PluginService::new(local.path(), vec![builtin.path().to_path_buf()]);

        let info = service.install_local(&source).unwrap();
        assert_eq!(info.manifest.id, "custom");
        assert!(!info.builtin);
        assert_eq!(info.source.as_deref(), Some("local"));
        let list = service.list().unwrap();
        let custom = list.iter().find(|item| item.manifest.id == "custom").unwrap();
        assert!(custom.installed && custom.enabled && !custom.builtin);
    }

    #[test]
    fn persists_registry_across_reload_and_resets_on_uninstall() {
        let local = tempdir().unwrap();
        let builtin = tempdir().unwrap();
        builtin_dir(builtin.path());
        let service = PluginService::new(local.path(), vec![builtin.path().to_path_buf()]);
        service.install_builtin("about").unwrap();
        service.set_enabled("about", false).unwrap();

        let reloaded = PluginService::new(local.path(), vec![builtin.path().to_path_buf()]);
        let list = reloaded.list().unwrap();
        assert!(list[0].installed);
        assert!(!list[0].enabled);
    }
}

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

use super::manifest::{validate_manifest, PluginManifest};

const MAX_FILES: usize = 2000;
const MAX_UNCOMPRESSED_BYTES: u64 = 256 * 1024 * 1024;

pub fn read_manifest_from_zip(path: &Path) -> Result<PluginManifest, String> {
    let file = File::open(path).map_err(|error| format!("无法打开插件包：{error}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|error| format!("插件包不是有效的 ZIP：{error}"))?;
    let mut entry = archive
        .by_name("manifest.json")
        .map_err(|_| "插件包缺少 manifest.json".to_string())?;
    let mut raw = String::new();
    entry
        .read_to_string(&mut raw)
        .map_err(|error| format!("读取插件清单失败：{error}"))?;
    let manifest: PluginManifest =
        serde_json::from_str(&raw).map_err(|error| format!("插件清单不是有效 JSON：{error}"))?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

fn safe_entry_path(name: &str) -> Result<PathBuf, String> {
    let path = Path::new(name);
    if path.is_absolute() {
        return Err(format!("插件包包含绝对路径：{name}"));
    }
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            _ => return Err(format!("插件包包含不安全路径：{name}")),
        }
    }
    if clean.as_os_str().is_empty() {
        return Err("插件包包含空路径".into());
    }
    Ok(clean)
}

pub fn extract_package(path: &Path, target: &Path) -> Result<PluginManifest, String> {
    let manifest = read_manifest_from_zip(path)?;
    if target.exists() {
        fs::remove_dir_all(target).map_err(|error| format!("清理旧插件目录失败：{error}"))?;
    }
    fs::create_dir_all(target).map_err(|error| format!("创建插件目录失败：{error}"))?;
    let result = extract_into(path, target);
    if result.is_err() {
        let _ = fs::remove_dir_all(target);
    }
    result?;
    Ok(manifest)
}

fn extract_into(path: &Path, target: &Path) -> Result<(), String> {
    let file = File::open(path).map_err(|error| format!("无法打开插件包：{error}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|error| format!("插件包不是有效的 ZIP：{error}"))?;
    if archive.len() > MAX_FILES {
        return Err("插件包文件数量超出限制".into());
    }
    let mut total: u64 = 0;
    let mut written: u64 = 0;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("读取插件包条目失败：{error}"))?;
        let name = entry
            .name()
            .map_err(|error| format!("读取插件包条目名失败：{error}"))?
            .to_string();
        let relative = safe_entry_path(&name)?;
        if entry.is_dir() {
            fs::create_dir_all(target.join(&relative))
                .map_err(|error| format!("创建插件目录失败：{error}"))?;
            continue;
        }
        total = total.saturating_add(entry.size());
        if total > MAX_UNCOMPRESSED_BYTES {
            return Err("插件解压后体积超出限制".into());
        }
        let destination = target.join(&relative);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|error| format!("创建插件目录失败：{error}"))?;
        }
        let mut output = File::create(&destination)
            .map_err(|error| format!("写入插件文件失败：{error}"))?;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let read = entry
                .read(&mut buffer)
                .map_err(|error| format!("解压插件文件失败：{error}"))?;
            if read == 0 {
                break;
            }
            written = written.saturating_add(read as u64);
            if written > MAX_UNCOMPRESSED_BYTES {
                return Err("插件解压后体积超出限制".into());
            }
            output
                .write_all(&buffer[..read])
                .map_err(|error| format!("写入插件文件失败：{error}"))?;
        }
    }
    let manifest_path = target.join("manifest.json");
    let raw = fs::read_to_string(&manifest_path).map_err(|_| "插件包缺少 manifest.json".to_string())?;
    let manifest: PluginManifest =
        serde_json::from_str(&raw).map_err(|error| format!("插件清单不是有效 JSON：{error}"))?;
    validate_manifest(&manifest)?;
    if !target.join("index.html").is_file() {
        return Err("插件包缺少 index.html".into());
    }
    Ok(())
}

pub fn write_package<W: Write + io::Seek>(
    writer: W,
    files: &[(&str, &[u8])],
) -> Result<(), String> {
    let mut archive = zip::ZipWriter::new(writer);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored);
    for (name, bytes) in files {
        archive
            .start_file(*name, options)
            .map_err(|error| format!("写入插件包条目失败：{error}"))?;
        archive
            .write_all(bytes)
            .map_err(|error| format!("写入插件包内容失败：{error}"))?;
    }
    archive
        .finish()
        .map_err(|error| format!("完成插件包写入失败：{error}"))?;
    Ok(())
}

#[cfg(test)]
pub mod test_support {
    use super::*;

    pub fn write_test_package(path: &Path, manifest: &PluginManifest, extra: &[(&str, &[u8])]) {
        let raw = serde_json::to_vec(manifest).unwrap();
        let mut files: Vec<(&str, &[u8])> = vec![
            ("manifest.json", raw.as_slice()),
            ("index.html", b"<!doctype html><div id=\"app\"></div>"),
        ];
        files.extend_from_slice(extra);
        let file = File::create(path).unwrap();
        write_package(file, &files).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::manifest::PluginWindowSize;
    use tempfile::tempdir;

    fn manifest() -> PluginManifest {
        PluginManifest {
            schema_version: 1,
            api_version: 1,
            id: "demo".into(),
            name: "示例".into(),
            version: "1.0.0".into(),
            description: "测试插件".into(),
            icon: "about".into(),
            tile: "tile-about".into(),
            window: PluginWindowSize { width: 640, height: 420 },
            capabilities: vec!["session.read".into()],
        }
    }

    #[test]
    fn reads_and_extracts_package() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("demo.lgp");
        test_support::write_test_package(&path, &manifest(), &[("assets/app.js", b"console.log(1)")]);

        let parsed = read_manifest_from_zip(&path).unwrap();
        assert_eq!(parsed.id, "demo");

        let target = dir.path().join("installed");
        let extracted = extract_package(&path, &target).unwrap();
        assert_eq!(extracted.name, "示例");
        assert!(target.join("index.html").is_file());
        assert_eq!(
            fs::read_to_string(target.join("assets/app.js")).unwrap(),
            "console.log(1)"
        );
    }

    #[test]
    fn rejects_path_traversal_entries() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("evil.lgp");
        let raw = serde_json::to_vec(&manifest()).unwrap();
        let file = File::create(&path).unwrap();
        write_package(
            file,
            &[
                ("manifest.json", raw.as_slice()),
                ("index.html", b"ok"),
                ("../escape.txt", b"no"),
            ],
        )
        .unwrap();

        let target = dir.path().join("installed");
        let error = extract_package(&path, &target).unwrap_err();
        assert!(error.contains("不安全路径"));
        assert!(!target.exists());
    }

    #[test]
    fn rejects_missing_entry_html() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("noidx.lgp");
        let raw = serde_json::to_vec(&manifest()).unwrap();
        let file = File::create(&path).unwrap();
        write_package(file, &[("manifest.json", raw.as_slice())]).unwrap();
        let target = dir.path().join("installed");
        let error = extract_package(&path, &target).unwrap_err();
        assert!(error.contains("index.html"));
    }
}

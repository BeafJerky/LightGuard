//! 拖入分类与拖出准备；per-drag 临时目录管理。
//!
//! 拖入：把资源管理器拖来的本地路径分类为文件 / 目录并校验上限。
//! 拖出：把远端文件 / 目录下载到临时目录（目录本地解压成文件夹），返回本地路径供 OLE 拖出。

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use tauri::ipc::Channel;

use crate::ssh::error::SshError;
use crate::ssh::sftp::{archive, commands, dto::FileKind, dto::TransferProgress};
use crate::ssh::state::AppState;

/// 顶层项上限，与现有上传一致。
const MAX_TOP: usize = 50;
/// 拖出准备前要求临时盘至少保留的空间（目录递归大小不做预计算）。
const MIN_FREE_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DragUploadItem {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
    pub file_count: usize,
}

fn transfer_err(error: impl std::fmt::Display) -> SshError {
    SshError::transfer_failed(error.to_string())
}

fn count_dir(dir: &Path) -> Result<(usize, u64), SshError> {
    let mut count = 0usize;
    let mut bytes = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).map_err(transfer_err)? {
            let entry = entry.map_err(transfer_err)?;
            let meta = entry.metadata().map_err(transfer_err)?;
            if meta.is_dir() {
                stack.push(entry.path());
            } else {
                count += 1;
                bytes += meta.len();
            }
        }
    }
    Ok((count, bytes))
}

/// 分类拖入路径并校验上限；返回前端用于选择上传对话框。
pub fn classify_drag_paths(paths: &[String]) -> Result<Vec<DragUploadItem>, SshError> {
    if paths.is_empty() || paths.len() > MAX_TOP {
        return Err(SshError::invalid_input(format!("一次最多拖入 {MAX_TOP} 项")));
    }
    let limits = archive::ArchiveLimits::default();
    let temp_root = drag_root();
    let handoff_root = crate::drag_out::handoff::placeholder_root();
    let mut items = Vec::new();
    let mut total = 0u64;
    let mut files = 0usize;
    for p in paths {
        let path = Path::new(p);
        // OLE 拖出可能被当前 Webview 当成拖入；临时项即使已清理也不能进入上传流程。
        if path.starts_with(&temp_root) || path.starts_with(&handoff_root) {
            continue;
        }
        let meta = std::fs::metadata(path)
            .map_err(|_| SshError::invalid_input(format!("路径不可读：{p}")))?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .ok_or_else(|| SshError::invalid_input("路径缺少名称"))?;
        let (size, is_dir, file_count) = if meta.is_dir() {
            let (c, b) = count_dir(path)?;
            (b, true, c)
        } else {
            (meta.len(), false, 1)
        };
        total += size;
        files += file_count;
        items.push(DragUploadItem { path: p.clone(), name, size, is_dir, file_count });
    }
    if files > limits.max_files {
        return Err(SshError::invalid_input("文件总数超过上限 2000"));
    }
    if total > limits.max_total_bytes {
        return Err(SshError::invalid_input("总大小超过上限 2 GiB"));
    }
    Ok(items)
}

/// per-drag 临时目录根：%LOCALAPPDATA%/com.lightguard.desktop/drag。
pub fn drag_root() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("com.lightguard.desktop").join("drag")
}

pub fn cleanup_drag_dir(transfer_id: &str) {
    let _ = std::fs::remove_dir_all(drag_root().join(transfer_id));
}

/// 启动时清理上次残留的拖拽临时目录。
pub fn cleanup_stale_drag_dirs() {
    if let Ok(entries) = std::fs::read_dir(drag_root()) {
        for entry in entries.flatten() {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DragOutEntry {
    pub path: String,
    pub kind: FileKind,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DragOutReady {
    pub transfer_id: String,
    pub local_paths: Vec<String>,
    pub fell_back_to_archive: bool,
}

/// 下载拖出项到临时目录；目录解压成文件夹，解压失败回退为 tar.gz。
pub async fn prepare_drag_out(
    app: &tauri::AppHandle,
    state: &AppState,
    server_id: &str,
    entries: &[DragOutEntry],
    on_event: &Channel<TransferProgress>,
) -> Result<DragOutReady, SshError> {
    if entries.is_empty() || entries.len() > MAX_TOP {
        return Err(SshError::invalid_input(format!("一次最多拖出 {MAX_TOP} 项")));
    }
    let transfer_id = format!("drag-{}", crate::alerts::now_ms());
    let dir = drag_root().join(&transfer_id);
    std::fs::create_dir_all(&dir).map_err(transfer_err)?;
    let free = fs2::free_space(&dir).map_err(transfer_err)?;
    if free < MIN_FREE_BYTES {
        cleanup_drag_dir(&transfer_id);
        return Err(SshError::invalid_input("临时盘剩余空间不足，无法准备拖拽"));
    }
    let mut local_paths = Vec::new();
    let mut fell_back = false;
    for entry in entries {
        let name = Path::new(&entry.path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .ok_or_else(|| SshError::invalid_input("路径缺少名称"))?;
        let cancel = Arc::new(AtomicBool::new(false));
        let result = commands::run_download_to(
            app,
            state,
            server_id,
            &entry.path,
            entry.kind,
            &dir,
            &transfer_id,
            &cancel,
            on_event,
            true,
        )
        .await;
        let result = match result {
            Ok(r) => r,
            Err(e) => {
                cleanup_drag_dir(&transfer_id);
                return Err(e);
            }
        };
        if result.status == crate::ssh::sftp::dto::DownloadStatus::Canceled {
            cleanup_drag_dir(&transfer_id);
            return Err(SshError::transfer_failed("拖出准备已取消"));
        }
        let saved = PathBuf::from(
            result
                .target_path
                .ok_or_else(|| SshError::transfer_failed("下载结果缺少本地路径"))?,
        );
        if entry.kind == FileKind::Dir {
            let extract_dir = dir.join(format!("{name}-extracted"));
            std::fs::create_dir_all(&extract_dir).map_err(transfer_err)?;
            match archive::extract_archive(&saved, &extract_dir, archive::ExtractPolicy::Overwrite) {
                Ok(_) => {
                    let _ = std::fs::remove_file(&saved);
                    local_paths.push(extract_dir.join(&name).to_string_lossy().to_string());
                }
                Err(_) => {
                    fell_back = true;
                    local_paths.push(saved.to_string_lossy().to_string());
                }
            }
        } else {
            local_paths.push(saved.to_string_lossy().to_string());
        }
    }
    Ok(DragOutReady { transfer_id, local_paths, fell_back_to_archive: fell_back })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lg-drag-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn classify_files_and_dirs() {
        let root = tmp("classify");
        std::fs::create_dir_all(root.join("d")).unwrap();
        std::fs::write(root.join("f.txt"), b"abc").unwrap();
        std::fs::write(root.join("d/inner.txt"), b"xy").unwrap();
        let items = classify_drag_paths(&[
            root.join("f.txt").to_string_lossy().to_string(),
            root.join("d").to_string_lossy().to_string(),
        ])
        .unwrap();
        assert_eq!(items.len(), 2);
        assert!(!items[0].is_dir);
        assert_eq!(items[0].size, 3);
        assert!(items[1].is_dir);
        assert_eq!(items[1].file_count, 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn classify_rejects_missing() {
        assert!(classify_drag_paths(&["Z:\\no\\such\\file".into()]).is_err());
    }

    #[test]
    fn classify_rejects_over_top_limit() {
        let paths: Vec<String> = (0..51).map(|i| format!("C:\\x\\{i}.txt")).collect();
        assert!(classify_drag_paths(&paths).is_err());
    }

    #[test]
    fn classify_ignores_drag_out_temp_paths() {
        let source = tmp("self-drop-source");
        let source_file = source.join("a.txt");
        std::fs::write(&source_file, b"abc").unwrap();
        let id = format!("test-self-drop-{}", std::process::id());
        let internal = drag_root().join(&id);
        std::fs::create_dir_all(&internal).unwrap();
        std::fs::write(internal.join("info.log"), b"log").unwrap();

        let items = classify_drag_paths(&[
            internal.join("info.log").to_string_lossy().to_string(),
            source_file.to_string_lossy().to_string(),
        ])
        .unwrap();

        assert_eq!(items.len(), 1);
        assert_eq!(items[0].path, source_file.to_string_lossy());
        cleanup_drag_dir(&id);
        let _ = std::fs::remove_dir_all(&source);
    }

    #[test]
    fn classify_ignores_handoff_placeholder_paths() {
        let source = tmp("handoff-source");
        let source_file = source.join("a.txt");
        std::fs::write(&source_file, b"abc").unwrap();
        let token = "0123456789abcdef0123456789abcdef";
        let internal = crate::drag_out::handoff::placeholder_root().join(token);
        std::fs::create_dir_all(&internal).unwrap();
        std::fs::write(internal.join(".lightguard-drag"), b"marker").unwrap();

        let items = classify_drag_paths(&[
            internal.to_string_lossy().to_string(),
            source_file.to_string_lossy().to_string(),
        ])
        .unwrap();

        assert_eq!(items.len(), 1);
        assert_eq!(items[0].path, source_file.to_string_lossy());
        let _ = std::fs::remove_dir_all(&internal);
        let _ = std::fs::remove_dir_all(&source);
    }

    #[test]
    fn classify_ignores_already_cleaned_drag_out_paths() {
        let missing = drag_root()
            .join(format!("test-cleaned-self-drop-{}", std::process::id()))
            .join("info.log");
        let items = classify_drag_paths(&[missing.to_string_lossy().to_string()]).unwrap();
        assert!(items.is_empty());
    }

    #[test]
    fn cleanup_removes_dir() {
        let id = "test-cleanup";
        let dir = drag_root().join(id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("x"), b"1").unwrap();
        cleanup_drag_dir(id);
        assert!(!dir.exists());
    }
}
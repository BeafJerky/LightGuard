//! Windows 拖出：CopyHook 交接、占位目录与 OLE 拖拽。

#[cfg(windows)]
pub mod direct;
#[cfg(windows)]
pub mod handoff;
#[cfg(windows)]
pub mod identity;
#[cfg(windows)]
pub mod pipe_server;
#[cfg(windows)]
pub mod windows;

#[cfg(windows)]
pub use handoff::HandoffRegistry;

#[cfg(windows)]
use std::path::PathBuf;


#[cfg(windows)]
#[derive(Debug)]
pub struct Placeholder {
    pub token: String,
    pub root: PathBuf,
}

#[cfg(windows)]
impl Drop for Placeholder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[cfg(windows)]
fn random_token() -> Result<String, crate::ssh::error::SshError> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| {
        crate::ssh::error::SshError::transfer_failed(format!("生成拖出令牌失败：{error}"))
    })?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

#[cfg(windows)]
pub fn create_placeholder() -> Result<Placeholder, crate::ssh::error::SshError> {
    let token = random_token()?;
    let root = handoff::placeholder_root().join(&token);
    std::fs::create_dir_all(&root).map_err(|error| {
        crate::ssh::error::SshError::transfer_failed(format!("无法创建拖出占位目录：{error}"))
    })?;
    if let Err(error) = std::fs::write(
        root.join(".lightguard-drag"),
        b"LightGuard drag handoff placeholder. Do not copy this folder directly.",
    ) {
        let _ = std::fs::remove_dir_all(&root);
        return Err(crate::ssh::error::SshError::transfer_failed(format!(
            "无法写入拖出标记：{error}"
        )));
    }
    Ok(Placeholder {
        token,
        root,
    })
}

#[cfg(windows)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DragOutDisposition {
    HandedOff(PathBuf),
    Canceled,
    UnsupportedTarget,
}

#[cfg(windows)]
pub fn classified_outcome(
    ole: windows::DragOutOutcome,
    destination: Option<PathBuf>,
) -> DragOutDisposition {
    match destination {
        Some(destination) => DragOutDisposition::HandedOff(destination),
        None => match ole {
            windows::DragOutOutcome::Canceled => DragOutDisposition::Canceled,
            windows::DragOutOutcome::Dropped => DragOutDisposition::UnsupportedTarget,
        },
    }
}

#[cfg(windows)]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DragOutFailure {
    pub name: String,
    pub message: String,
}

#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DragOutStatus {
    Saved,
    Canceled,
    Unsupported,
    Partial,
}

#[cfg(windows)]
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DragOutResult {
    pub status: DragOutStatus,
    pub destination: Option<String>,
    pub bytes: u64,
    pub saved: usize,
    pub failed: Vec<DragOutFailure>,
}

#[cfg(windows)]
impl DragOutResult {
    pub fn canceled() -> Self {
        Self {
            status: DragOutStatus::Canceled,
            destination: None,
            bytes: 0,
            saved: 0,
            failed: Vec::new(),
        }
    }

    pub fn unsupported() -> Self {
        Self {
            status: DragOutStatus::Unsupported,
            destination: None,
            bytes: 0,
            saved: 0,
            failed: Vec::new(),
        }
    }
}

#[cfg(windows)]
#[derive(Debug, Clone, Copy, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DragOutCapabilities {
    pub shell_hook: ShellHookStatus,
    pub protocol: u32,
}

#[cfg(windows)]
fn valid_transfer_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
}

#[cfg(windows)]
fn batch_status(_saved: usize, failed: usize, canceled: bool) -> DragOutStatus {
    if canceled {
        DragOutStatus::Canceled
    } else if failed == 0 {
        DragOutStatus::Saved
    } else {
        DragOutStatus::Partial
    }
}

#[cfg(windows)]
async fn run_batch(
    state: &crate::ssh::state::AppState,
    server_id: &str,
    entries: &[crate::ssh::sftp::drag::DragOutEntry],
    destination: &std::path::Path,
    transfer_id: &str,
    cancel: &std::sync::atomic::AtomicBool,
    on_event: &tauri::ipc::Channel<crate::ssh::sftp::dto::TransferProgress>,
) -> DragOutResult {
    use crate::ssh::sftp::dto::FileKind;
    use crate::ssh::sftp::path::basename;
    use std::sync::atomic::Ordering;

    let mut saved = 0usize;
    let mut bytes = 0u64;
    let mut failed = Vec::new();
    let mut canceled = false;
    for entry in entries {
        if cancel.load(Ordering::SeqCst) {
            canceled = true;
            break;
        }
        let outcome = match entry.kind {
            FileKind::Dir => {
                direct::direct_download_dir(
                    state,
                    server_id,
                    &entry.path,
                    destination,
                    transfer_id,
                    cancel,
                    |transferred, total| {
                        let _ = on_event.send(crate::ssh::sftp::dto::TransferProgress::Progress {
                            transferred,
                            total,
                        });
                    },
                )
                .await
            }
            _ => {
                direct::direct_download_file(
                    state,
                    server_id,
                    &entry.path,
                    entry.kind,
                    destination,
                    transfer_id,
                    cancel,
                    |transferred, total| {
                        let _ = on_event.send(crate::ssh::sftp::dto::TransferProgress::Progress {
                            transferred,
                            total,
                        });
                    },
                )
                .await
            }
        };
        match outcome {
            Ok(direct::DirectOutcome::Saved {
                target_path: _,
                bytes: item_bytes,
            }) => {
                saved += 1;
                bytes += item_bytes;
            }
            Ok(direct::DirectOutcome::Canceled { .. }) => {
                canceled = true;
                break;
            }
            Err(error) => failed.push(DragOutFailure {
                name: basename(&entry.path),
                message: error.to_string(),
            }),
        }
    }
    DragOutResult {
        status: batch_status(saved, failed.len(), canceled),
        destination: Some(destination.display().to_string()),
        bytes,
        saved,
        failed,
    }
}

#[cfg(windows)]
#[tauri::command]
pub async fn drag_out_capabilities() -> DragOutCapabilities {
    DragOutCapabilities {
        shell_hook: shell_hook_status(),
        protocol: 1,
    }
}

#[cfg(windows)]
#[tauri::command]
pub async fn start_drag_out(
    app: tauri::AppHandle,
    state: tauri::State<'_, std::sync::Arc<crate::ssh::state::AppState>>,
    handoff: tauri::State<'_, std::sync::Arc<HandoffRegistry>>,
    server_id: String,
    entries: Vec<crate::ssh::sftp::drag::DragOutEntry>,
    transfer_id: String,
    on_event: tauri::ipc::Channel<crate::ssh::sftp::dto::TransferProgress>,
) -> Result<DragOutResult, crate::ssh::error::SshError> {
    use crate::ssh::error::SshError;
    use crate::ssh::sftp::client::TransferHandle;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc as StdArc;
    use tauri::Manager;

    if entries.is_empty() || entries.len() > 50 {
        return Err(SshError::invalid_input("一次最多拖出 50 项"));
    }
    if !valid_transfer_id(&transfer_id) {
        return Err(SshError::invalid_input("传输标识无效"));
    }
    if shell_hook_status() != ShellHookStatus::Ready {
        return Err(SshError::invalid_input("拖出增强组件未就绪"));
    }
    let placeholder = create_placeholder()?;
    handoff.cleanup_expired();
    handoff.register(&placeholder.token, placeholder.root.clone());
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| SshError::invalid_input("无主窗口"))?;
    let hwnd = window
        .hwnd()
        .map_err(|error| SshError::transfer_failed(error.to_string()))?;
    let hwnd = hwnd.0 as isize;
    let root = placeholder.root.clone();
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let result = windows::drag_placeholder(hwnd, &root);
        let _ = tx.send(result);
    })
    .map_err(|error| SshError::transfer_failed(error.to_string()))?;
    let ole = match rx.await {
        Ok(result) => result?,
        Err(_) => {
            handoff.remove(&placeholder.token);
            return Err(SshError::transfer_failed("拖拽线程中断"));
        }
    };
    let mut destination = None;
    // Explorer 可能在 DoDragDrop 返回后才启动目录复制并调用 CopyHook；
    // 真正落下时给回调留出足够窗口，Esc / 无效目标仍快速返回。
    let poll_count = if matches!(ole, windows::DragOutOutcome::Dropped) {
        80
    } else {
        20
    };
    for _ in 0..poll_count {
        destination = handoff.take_destination(&placeholder.token);
        if destination.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    handoff.remove(&placeholder.token);
    let outcome = classified_outcome(ole, destination);
    drop(placeholder);
    let destination = match outcome {
        DragOutDisposition::HandedOff(destination) => destination,
        DragOutDisposition::Canceled => return Ok(DragOutResult::canceled()),
        DragOutDisposition::UnsupportedTarget => return Ok(DragOutResult::unsupported()),
    };

    let cancel = StdArc::new(AtomicBool::new(false));
    state.transfers.lock().await.insert(
        transfer_id.clone(),
        TransferHandle {
            server_id: server_id.clone(),
            cancel: cancel.clone(),
        },
    );
    if cancel.load(Ordering::SeqCst) {
        state.transfers.lock().await.remove(&transfer_id);
        return Ok(DragOutResult::canceled());
    }
    let result = run_batch(
        state.inner(),
        &server_id,
        &entries,
        &destination,
        &transfer_id,
        &cancel,
        &on_event,
    )
    .await;
    state.transfers.lock().await.remove(&transfer_id);
    Ok(result)
}

#[cfg(windows)]
#[tauri::command]
pub fn cleanup_drag_handoff(
    handoff: tauri::State<'_, std::sync::Arc<HandoffRegistry>>,
    request_id: String,
) {
    handoff.remove(&request_id);
    let _ = std::fs::remove_dir_all(handoff::placeholder_root().join(request_id));
}

#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ShellHookStatus {
    Ready,
    Missing,
    Stale,
}

#[cfg(windows)]
pub fn shell_hook_status() -> ShellHookStatus {
    use std::path::Path;
    use winreg::enums::HKEY_CLASSES_ROOT;
    use winreg::RegKey;

    const CLSID_TEXT: &str = "{2F3B7C8E-6D2A-4A4B-9C8E-1F0D2A7B6C31}";
    let hkcr = RegKey::predef(HKEY_CLASSES_ROOT);
    let Ok(handler) =
        hkcr.open_subkey(r"Directory\shellex\CopyHookHandlers\LightGuardDrag")
    else {
        return ShellHookStatus::Missing;
    };
    let Ok(handler_clsid) = handler.get_value::<String, _>("") else {
        return ShellHookStatus::Stale;
    };
    if !handler_clsid.eq_ignore_ascii_case(CLSID_TEXT) {
        return ShellHookStatus::Stale;
    }
    let Ok(clsid) = hkcr.open_subkey(format!(r"CLSID\{CLSID_TEXT}\InprocServer32")) else {
        return ShellHookStatus::Stale;
    };
    let Ok(path) = clsid.get_value::<String, _>("") else {
        return ShellHookStatus::Stale;
    };
    if !Path::new(&path).is_file() {
        return ShellHookStatus::Stale;
    }
    match clsid.get_value::<u32, _>("DragHookProtocol") {
        Ok(1) => ShellHookStatus::Ready,
        _ => ShellHookStatus::Stale,
    }
}
#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn placeholder_has_marker_and_unique_token() {
        let first = create_placeholder().unwrap();
        let root = first.root.clone();
        let second = create_placeholder().unwrap();
        assert_ne!(first.token, second.token);
        assert_eq!(first.token.len(), 32);
        assert!(first.root.join(".lightguard-drag").is_file());
        drop(first);
        assert!(!root.exists());
        drop(second);
    }

    #[test]
    fn handoff_wins_over_ole_canceled() {
        let outcome = classified_outcome(
            windows::DragOutOutcome::Canceled,
            Some(PathBuf::from("D:/target")),
        );
        assert_eq!(
            outcome,
            DragOutDisposition::HandedOff(PathBuf::from("D:/target"))
        );
    }

    #[test]
    fn drop_without_handoff_is_unsupported() {
        let outcome = classified_outcome(windows::DragOutOutcome::Dropped, None);
        assert_eq!(outcome, DragOutDisposition::UnsupportedTarget);
    }

    #[test]
    fn esc_without_handoff_is_canceled() {
        let outcome = classified_outcome(windows::DragOutOutcome::Canceled, None);
        assert_eq!(outcome, DragOutDisposition::Canceled);
    }

    #[test]
    fn partial_keeps_successes_and_lists_failures() {
        assert_eq!(batch_status(0, 0, false), DragOutStatus::Saved);
        assert_eq!(batch_status(1, 1, false), DragOutStatus::Partial);
        assert_eq!(batch_status(0, 1, false), DragOutStatus::Partial);
        assert_eq!(batch_status(1, 0, true), DragOutStatus::Canceled);
    }

    #[test]
    fn validates_transfer_ids() {
        assert!(valid_transfer_id("dabc_123-xy"));
        assert!(!valid_transfer_id(""));
        assert!(!valid_transfer_id("../bad"));
        assert!(!valid_transfer_id(&"a".repeat(65)));
    }

    #[test]
    fn placeholder_path_matches_filter_prefix() {
        let placeholder = create_placeholder().unwrap();
        let source = placeholder.root.to_string_lossy();
        assert!(source.contains("drag-handoff"));
        assert_eq!(placeholder.root.file_name().unwrap().to_string_lossy(), placeholder.token);
    }
}

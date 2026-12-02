use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use crate::ssh::error::SshError;
use crate::ssh::state::AppState;
use crate::ssh::sftp::archive::{self, ArchiveLimits};
use crate::ssh::sftp::client;
use crate::ssh::sftp::dto::FileKind;
use crate::ssh::sftp::path::{basename, sanitize_local_name};
use crate::ssh::sftp::transfer::{self, TransferOutcome};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DirectOutcome {
    Saved { target_path: PathBuf, bytes: u64 },
    Canceled { bytes: u64 },
}

pub fn unique_destination(dir: &Path, name: &str, is_dir: bool) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let path = Path::new(name);
    let stem = if is_dir {
        name
    } else {
        path.file_stem().and_then(|value| value.to_str()).unwrap_or(name)
    };
    let ext = if is_dir {
        ""
    } else {
        path.extension().and_then(|value| value.to_str()).unwrap_or("")
    };
    for index in 1..=9999 {
        let candidate = if ext.is_empty() {
            format!("{stem} ({index})")
        } else {
            format!("{stem} ({index}).{ext}")
        };
        let target = dir.join(candidate);
        if !target.exists() {
            return target;
        }
    }
    dir.join(format!("{stem} ({})", std::process::id()))
}

pub async fn direct_download_file(
    state: &AppState,
    server_id: &str,
    remote_path: &str,
    kind: FileKind,
    target_dir: &Path,
    transfer_id: &str,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<DirectOutcome, SshError> {
    let _ = kind;
    if !target_dir.is_dir() {
        return Err(SshError::invalid_input("目标目录不存在"));
    }
    let name = sanitize_local_name(&basename(remote_path), "download");
    let target = unique_destination(target_dir, &name, false);
    let client = client::acquire(state, server_id).await?;
    let outcome = transfer::download_file(
        &client,
        remote_path,
        &target,
        transfer_id,
        cancel,
        &mut progress,
    )
    .await?;
    Ok(match outcome {
        TransferOutcome::Saved { bytes } => DirectOutcome::Saved {
            target_path: target,
            bytes,
        },
        TransferOutcome::Canceled { bytes } => DirectOutcome::Canceled { bytes },
    })
}

pub async fn direct_download_dir(
    state: &AppState,
    server_id: &str,
    remote_path: &str,
    target_dir: &Path,
    transfer_id: &str,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<DirectOutcome, SshError> {
    if !target_dir.is_dir() {
        return Err(SshError::invalid_input("目标目录不存在"));
    }
    let name = sanitize_local_name(&basename(remote_path), "download");
    let target = unique_destination(target_dir, &name, true);
    std::fs::create_dir_all(&target).map_err(|error| {
        SshError::transfer_failed(format!("无法创建目标文件夹：{error}"))
    })?;

    let client = client::acquire(state, server_id).await?;
    let handle = client::session_handle(state, server_id).await?;
    let (reader, writer) = tokio::io::duplex(64 * 1024);
    let extract_target = target.clone();
    let extraction = tokio::task::spawn_blocking(move || {
        let mut reader = tokio_util::io::SyncIoBridge::new(reader);
        archive::extract_tar_gz_stream(
            &mut reader,
            &extract_target,
            &ArchiveLimits::default(),
            true,
        )
    });
    let streamed = transfer::stream_remote_dir(
        &handle,
        &client,
        remote_path,
        writer,
        transfer_id,
        cancel,
        &mut progress,
    )
    .await;
    let extracted = extraction
        .await
        .map_err(|error| SshError::transfer_failed(format!("解包线程中断：{error}")))?;
    match (streamed, extracted) {
        (Ok(TransferOutcome::Saved { bytes }), Ok(_)) => {
            Ok(DirectOutcome::Saved { target_path: target, bytes })
        }
        (Ok(TransferOutcome::Canceled { bytes }), _) => {
            let _ = std::fs::remove_dir_all(&target);
            Ok(DirectOutcome::Canceled { bytes })
        }
        (Err(error), _) => {
            let _ = std::fs::remove_dir_all(&target);
            Err(error)
        }
        (Ok(TransferOutcome::Saved { bytes }), Err(error)) => {
            let _ = std::fs::remove_dir_all(&target);
            Err(SshError::transfer_failed(format!(
                "解包失败（已接收 {bytes} B）：{error}"
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lg-direct-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn keeps_name_when_free() {
        let dir = tmp("free");
        assert_eq!(
            unique_destination(&dir, "a.txt", false),
            dir.join("a.txt")
        );
    }

    #[test]
    fn adds_number_before_extension() {
        let dir = tmp("conflict");
        std::fs::write(dir.join("a.txt"), b"old").unwrap();
        assert_eq!(
            unique_destination(&dir, "a.txt", false),
            dir.join("a (1).txt")
        );
        std::fs::write(dir.join("a (1).txt"), b"old").unwrap();
        assert_eq!(
            unique_destination(&dir, "a.txt", false),
            dir.join("a (2).txt")
        );
    }

    #[test]
    fn handles_directories_without_extension() {
        let dir = tmp("dir");
        std::fs::create_dir(dir.join("docs")).unwrap();
        assert_eq!(
            unique_destination(&dir, "docs", true),
            dir.join("docs (1)")
        );
    }

    #[test]
    fn directory_with_dot_keeps_full_name_as_stem() {
        let dir = tmp("dir-dot");
        std::fs::create_dir(dir.join("release.2026")).unwrap();
        assert_eq!(
            unique_destination(&dir, "release.2026", true),
            dir.join("release.2026 (1)")
        );
    }
}
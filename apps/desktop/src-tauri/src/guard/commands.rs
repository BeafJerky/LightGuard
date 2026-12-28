//! 写操作的前端命令：执行、回退与审计读取。
//!
//! 这里只做参数校验、顺序编排与错误码映射，真正的远端改动全部在 [`super::write`]。
//! 执行顺序：会话 → 写锁 → 执行前校验 → 执行 → 审计。

use std::sync::Arc;

use serde_json::Value;
use tauri::ipc::Channel;
use tauri::State;

use crate::db::{AuditRow, Database, DbError, DbState};
use crate::docker::validate as docker_validate;
use crate::docker::write::{self as docker_write, WritePayload};
use crate::ssh::error::SshError;
use crate::ssh::sftp::dto::FileListing;
use crate::ssh::sftp::{client, list};
use crate::ssh::state::AppState;

use super::write::{self, WriteResult};
use super::GuardService;

fn db_error(error: DbError) -> SshError {
    SshError {
        code: error.code,
        message: error.message,
        hint: error.hint,
        stage: None,
        retryable: false,
    }
}

fn database(state: &State<'_, DbState>) -> Result<Arc<Database>, SshError> {
    state
        .handle()
        .ok_or_else(|| db_error(DbError::unavailable("本地数据库未就绪")))
}

fn validate_failed(error: SshError) -> SshError {
    SshError::invalid_input(error.message)
}

/// 回退请求：容器启停从审计参数还原全 ID；Compose/网络/卷按名称还原。
fn docker_rollback_payload(row: &AuditRow) -> Option<WritePayload> {
    let (action, _) = docker_write::rollback_plan(&row.op)?;
    let params: Value = serde_json::from_str(&row.params).ok()?;
    if row.op.starts_with("docker.compose.") {
        let name = params.get("target")?.as_str()?;
        let name = docker_validate::docker_name(name, "Compose 项目名").ok()?;
        return Some(WritePayload {
            server_id: row.server_id.clone(),
            kind: format!("compose.{action}"),
            target: name.clone(),
            display: name,
            audit_op: format!("{}.rollback", row.op),
            extra: serde_json::json!({}),
        });
    }
    if matches!(row.op.as_str(), "docker.network.create" | "docker.volume.create") {
        let (prefix, label) = if row.op == "docker.network.create" {
            ("network", "网络名")
        } else {
            ("volume", "数据卷名")
        };
        let name = params.get("target")?.as_str()?;
        let name = docker_validate::docker_name(name, label).ok()?;
        return Some(WritePayload {
            server_id: row.server_id.clone(),
            kind: format!("{prefix}.{action}"),
            target: name.clone(),
            display: name,
            audit_op: format!("{}.rollback", row.op),
            extra: serde_json::json!({}),
        });
    }
    let container_id = params.get("containerId")?.as_str()?;
    let container_id = docker_validate::container_id(container_id).ok()?;
    let display = params
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(&container_id)
        .to_string();
    Some(WritePayload {
        server_id: row.server_id.clone(),
        kind: format!("container.{action}"),
        target: container_id,
        display,
        audit_op: format!("{}.rollback", row.op),
        extra: serde_json::json!({}),
    })
}

/// 命令边界上的目录校验：空串与相对路径一律拒绝，避免远端把它解析到主目录，
/// 也避免审计里出现不是用户当前所在目录的目标。
fn absolute_dir(dir: &str) -> Result<String, SshError> {
    let trimmed = dir.trim();
    if trimmed.is_empty() {
        return Err(SshError::invalid_input("目标目录不能为空"));
    }
    if !trimmed.starts_with('/') {
        return Err(SshError::invalid_input("目标目录必须是绝对路径"));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(SshError::invalid_input("目标目录包含非法字符"));
    }
    Ok(trimmed.to_string())
}

pub fn page_bounds(limit: i64, offset: i64) -> (i64, i64) {
    (limit.clamp(1, 500), offset.max(0))
}

/// 回退的前置条件：目标仍是当初创建的那个目录，并且已经为空。
///
/// 规范只允许回退"本应用创建的空目录"：这里先确认目录存在、仍是原路径（父目录没被
/// 换成符号链接）且没有内容，再交给 `rmdir` 做最终判定。预先检查不是为了替代
/// `rmdir` 的原子拒绝，而是为了让拒绝有明确原因，也不会在审计里留下一次从未发生
/// 过的远端尝试。判定是纯函数，测试可以直接喂各种列举结果。
pub(crate) fn empty_original_dir(
    path: &str,
    listed: Result<FileListing, SshError>,
) -> Result<(), SshError> {
    let listing = match listed {
        Ok(listing) => listing,
        Err(error) if error.code == "FILE_NOT_FOUND" => {
            return Err(SshError::invalid_input("目标目录已不存在，无法回退"));
        }
        Err(error) => return Err(error),
    };
    if listing.canonical_path != path {
        return Err(SshError::invalid_input("目标路径已变更，无法回退"));
    }
    if !listing.entries.is_empty() {
        return Err(SshError::invalid_input("目标目录非空，无法回退"));
    }
    Ok(())
}

async fn original_dir_still_empty(
    state: &AppState,
    server_id: &str,
    path: &str,
) -> Result<(), SshError> {
    empty_original_dir(path, list::list(state, server_id, path).await)
}

#[tauri::command]
pub async fn write_execute(
    state: State<'_, Arc<AppState>>,
    guard: State<'_, Arc<GuardService>>,
    db_state: State<'_, DbState>,
    server_id: String,
    kind: String,
    payload: Value,
    transfer_id: Option<String>,
    on_event: Channel<write::WriteProgress>,
) -> Result<WriteResult, SshError> {
    client::session_handle(state.inner(), &server_id).await?;
    let db = database(&db_state)?;
    let lock = guard.begin_write(&server_id)?;
    let source = write::SOURCE_DIRECT;
    let outcome = match kind.as_str() {
        "mkdir" => {
            let dir = payload_str(&payload, "dir")?;
            let name = payload_str(&payload, "name")?;
            let dir = absolute_dir(dir)?;
            let name = write::validate_folder_name(name)?;
            let parent = client::canonicalize(state.inner(), &server_id, &dir)
                .await
                .map_err(validate_failed)?;
            let target = write::join_target(&parent, &name)?;
            if client::try_exists(state.inner(), &server_id, &target)
                .await
                .map_err(validate_failed)?
            {
                return Err(SshError::invalid_input(format!("目标已存在：{target}")));
            }
            write::execute_mkdir(state.inner(), &db, &server_id, &target, source).await
        }
        "rename" => {
            let path = payload_str(&payload, "path")?;
            let new_name = payload_str(&payload, "newName")?;
            let (from, to) = write::rename_targets(path, new_name)?;
            if !client::try_exists(state.inner(), &server_id, &from)
                .await
                .map_err(validate_failed)?
            {
                return Err(SshError::invalid_input("目标已不存在，请刷新后重试"));
            }
            if client::try_exists(state.inner(), &server_id, &to)
                .await
                .map_err(validate_failed)?
            {
                return Err(SshError::invalid_input(format!("目标已存在：{to}")));
            }
            write::execute_rename(state.inner(), &db, &server_id, &from, &to, source).await
        }
        "chmod" => {
            let path = payload_str(&payload, "path")?;
            let mode = write::parse_mode(payload_str(&payload, "mode")?)?;
            let entry = client::stat_entry(state.inner(), &server_id, path)
                .await
                .map_err(validate_failed)?;
            if entry.kind == crate::ssh::sftp::dto::FileKind::Symlink {
                return Err(SshError::invalid_input("不支持修改符号链接的权限"));
            }
            let previous_mode = entry.mode & 0o7777;
            if previous_mode == mode {
                return Err(SshError::invalid_input("目标权限与当前一致"));
            }
            write::execute_chmod(
                state.inner(),
                &db,
                &server_id,
                path,
                mode,
                previous_mode,
                source,
                write::CHMOD_OP,
                None,
            )
            .await
        }
        "delete" => {
            let path = payload_str(&payload, "path")?;
            write::absolute_target(path)?;
            let entry = client::stat_entry(state.inner(), &server_id, path)
                .await
                .map_err(validate_failed)?;
            let kind = if entry.kind == crate::ssh::sftp::dto::FileKind::Dir {
                "dir"
            } else {
                "file"
            };
            write::execute_delete(state.inner(), &db, &server_id, path, kind, source).await
        }
        "upload" => {
            let transfer_id = transfer_id
                .filter(|value| write::valid_transfer_id(value))
                .ok_or_else(|| SshError::invalid_input("上传缺少有效的传输标识"))?;
            let dir = payload_str(&payload, "dir")?;
            let policy = payload
                .get("conflictPolicy")
                .and_then(Value::as_str)
                .unwrap_or("skip");
            let files = payload
                .get("files")
                .and_then(Value::as_array)
                .ok_or_else(|| SshError::invalid_input("缺少上传文件清单"))?;
            if files.is_empty() || files.len() > 50 {
                return Err(SshError::invalid_input("一次最多上传 50 个文件"));
            }
            let dir = client::canonicalize(state.inner(), &server_id, dir)
                .await
                .map_err(validate_failed)?;
            let mut jobs: Vec<write::UploadJob> = Vec::new();
            for file in files {
                let local = file
                    .get("path")
                    .and_then(Value::as_str)
                    .ok_or_else(|| SshError::invalid_input("上传项缺少本地路径"))?;
                let raw_name = file
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| SshError::invalid_input("上传项缺少文件名"))?;
                let meta = std::fs::metadata(local)
                    .map_err(|_| SshError::invalid_input("本地文件不可读"))?;
                if !meta.is_file() {
                    return Err(SshError::invalid_input("只支持上传普通文件"));
                }
                let name = write::validate_folder_name(raw_name)?;
                let mut target = write::join_target(&dir, &name)?;
                let exists = client::try_exists(state.inner(), &server_id, &target)
                    .await
                    .map_err(validate_failed)?;
                let action = write::plan_upload(&name, exists, policy);
                let (label, overwrite) = match action {
                    write::UploadAction::Create => ("create", false),
                    write::UploadAction::Overwrite => ("overwrite", true),
                    write::UploadAction::Skip => ("skip", false),
                    write::UploadAction::Rename(_) => {
                        let mut chosen = false;
                        for index in 1..=999 {
                            let candidate = write::renamed_name(&name, index);
                            let candidate_path = write::join_target(&dir, &candidate)?;
                            if !client::try_exists(state.inner(), &server_id, &candidate_path)
                                .await
                                .map_err(validate_failed)?
                            {
                                target = candidate_path;
                                chosen = true;
                                break;
                            }
                        }
                        if !chosen {
                            return Err(SshError::invalid_input("无法为重名文件找到可用名称"));
                        }
                        ("rename", false)
                    }
                };
                if label == "skip" {
                    continue;
                }
                jobs.push(write::UploadJob {
                    local_path: local.to_string(),
                    remote_path: target,
                    overwrite,
                    size: meta.len(),
                });
            }
            if jobs.is_empty() {
                return Err(SshError::invalid_input("没有可上传的文件（全部被跳过）"));
            }
            let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            {
                let mut transfers = state.transfers.lock().await;
                if transfers.contains_key(&transfer_id) {
                    return Err(SshError::write_busy());
                }
                transfers.insert(
                    transfer_id.clone(),
                    crate::ssh::sftp::client::TransferHandle {
                        server_id: server_id.clone(),
                        cancel: cancel.clone(),
                    },
                );
            }
            let outcome = write::execute_upload(
                state.inner(),
                &db,
                &server_id,
                &transfer_id,
                &jobs,
                source,
                cancel,
                |progress| {
                    let _ = on_event.send(progress);
                },
            )
            .await;
            state.transfers.lock().await.remove(&transfer_id);
            outcome
        }
        "upload-dir" => {
            let transfer_id = transfer_id
                .filter(|value| write::valid_transfer_id(value))
                .ok_or_else(|| SshError::invalid_input("上传缺少有效的传输标识"))?;
            let dir = payload_str(&payload, "dir")?;
            let archive_path = payload_str(&payload, "archivePath")?;
            let policy = payload.get("policy").and_then(Value::as_str).unwrap_or("skip");
            if policy != "skip" && policy != "overwrite" {
                return Err(SshError::invalid_input("目录冲突策略只支持 skip / overwrite"));
            }
            let dir = client::canonicalize(state.inner(), &server_id, dir)
                .await
                .map_err(validate_failed)?;
            let report =
                crate::ssh::sftp::archive::inspect_archive(std::path::Path::new(archive_path))
                    .map_err(|error| SshError::invalid_input(error.to_string()))?;
            if report.file_count > 2000 || report.total_bytes > 2 * 1024 * 1024 * 1024 {
                return Err(SshError::invalid_input("目录内容超过上限"));
            }
            let mut top: Vec<String> = Vec::new();
            for entry in &report.entries {
                let first = entry.split('/').next().unwrap_or("");
                if !first.is_empty() && !top.contains(&first.to_string()) {
                    top.push(first.to_string());
                }
            }
            let mut new_top: Vec<String> = Vec::new();
            for name in &top {
                let target = write::join_target(&dir, name)?;
                if !client::try_exists(state.inner(), &server_id, &target)
                    .await
                    .map_err(validate_failed)?
                {
                    new_top.push(name.clone());
                }
            }
            let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            {
                let mut transfers = state.transfers.lock().await;
                if transfers.contains_key(&transfer_id) {
                    return Err(SshError::write_busy());
                }
                transfers.insert(
                    transfer_id.clone(),
                    crate::ssh::sftp::client::TransferHandle {
                        server_id: server_id.clone(),
                        cancel: cancel.clone(),
                    },
                );
            }
            let outcome = write::execute_upload_dir(
                state.inner(),
                &db,
                &server_id,
                &dir,
                archive_path,
                policy,
                &new_top,
                report.file_count,
                report.total_bytes,
                source,
                &transfer_id,
                cancel,
                |progress| {
                    let _ = on_event.send(progress);
                },
            )
            .await;
            state.transfers.lock().await.remove(&transfer_id);
            outcome
        }
        other => Err(SshError::invalid_input(format!("不支持的写操作：{other}"))),
    };
    drop(lock);
    outcome
}

fn payload_str<'a>(payload: &'a Value, key: &str) -> Result<&'a str, SshError> {
    payload
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| SshError::invalid_input(format!("缺少参数：{key}")))
}

#[tauri::command]
pub async fn write_rollback(
    state: State<'_, Arc<AppState>>,
    guard: State<'_, Arc<GuardService>>,
    db_state: State<'_, DbState>,
    audit_id: i64,
) -> Result<WriteResult, SshError> {
    let db = database(&db_state)?;
    let row = db
        .audit_get(audit_id)
        .map_err(db_error)?
        .ok_or_else(|| SshError::invalid_input("审计记录不存在"))?;
    let has_rollback = db.audit_has_rollback(audit_id).map_err(db_error)?;
    if let Some(reason) = write::rollback_block_reason(&row, has_rollback) {
        return Err(SshError::invalid_input(reason));
    }
    if row.op.starts_with("docker.") {
        let payload = docker_rollback_payload(&row)
            .ok_or_else(|| SshError::invalid_input("审计记录缺少回退所需的目标信息"))?;
        client::session_handle(state.inner(), &row.server_id).await?;
        let source = write::SOURCE_DIRECT;
        let lock = guard.begin_write(&row.server_id)?;
        let outcome = docker_write::execute(
            state.inner(),
            &db,
            &payload,
            source,
            Some(audit_id),
            &mut |_| {},
            None,
        )
        .await;
        drop(lock);
        let outcome = outcome?;
        if outcome.result != "success" {
            // 执行已落审计；失败按错误返回，避免前端误报“已回退”。
            return Err(SshError::docker_failed(outcome.message));
        }
        // 复用 WriteResult.path 承载目标展示名；前端只关心是否成功。
        return Ok(WriteResult {
            audit_id: outcome.audit_id,
            path: outcome.target,
        });
    }

    if row.op == write::UPLOAD_OP {
        let value: Value = serde_json::from_str(&row.params)
            .map_err(|_| SshError::invalid_input("审计记录缺少上传信息"))?;
        let path = value
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| SshError::invalid_input("审计记录缺少上传目标"))?;
        // 旧记录没有 overwrite 字段时按“不可回退”处理，避免误删覆盖前的同名文件。
        let overwrite = value
            .get("overwrite")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        client::session_handle(state.inner(), &row.server_id).await?;
        let source = write::SOURCE_DIRECT;
        let lock = guard.begin_write(&row.server_id)?;
        let outcome = write::rollback_upload(
            state.inner(),
            &db,
            &row.server_id,
            audit_id,
            path,
            overwrite,
            source,
        )
        .await;
        drop(lock);
        return outcome;
    }

    if row.op == write::UPLOAD_DIR_OP {
        let value: Value = serde_json::from_str(&row.params)
            .map_err(|_| SshError::invalid_input("审计记录缺少目录上传信息"))?;
        let dir = value.get("dir").and_then(Value::as_str)
            .ok_or_else(|| SshError::invalid_input("审计记录缺少目录目标"))?;
        let new_top: Vec<String> = serde_json::from_value(
            value.get("newTopLevel").cloned().unwrap_or(Value::Array(Vec::new())),
        )
        .unwrap_or_default();
        if new_top.is_empty() {
            return Err(SshError::invalid_input("该目录上传没有可回滚的新增项"));
        }
        client::session_handle(state.inner(), &row.server_id).await?;
        let source = write::SOURCE_DIRECT;
        let lock = guard.begin_write(&row.server_id)?;
        let outcome = write::rollback_upload_dir(
            state.inner(), &db, &row.server_id, dir, &new_top, source, audit_id,
        )
        .await;
        drop(lock);
        return outcome;
    }

    if row.op == write::CHMOD_OP {
        let value: Value = serde_json::from_str(&row.params)
            .map_err(|_| SshError::invalid_input("审计记录缺少权限信息"))?;
        let path = value
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| SshError::invalid_input("审计记录缺少权限目标"))?;
        let previous_mode = value
            .get("previousMode")
            .and_then(Value::as_u64)
            .ok_or_else(|| SshError::invalid_input("审计记录缺少原权限"))?
            as u32;
        client::session_handle(state.inner(), &row.server_id).await?;
        let source = write::SOURCE_DIRECT;
        let lock = guard.begin_write(&row.server_id)?;
        let outcome = write::rollback_chmod(
            state.inner(),
            &db,
            &row.server_id,
            audit_id,
            path,
            previous_mode,
            source,
        )
        .await;
        drop(lock);
        return outcome;
    }

    if row.op == write::RENAME_OP {
        let (from, to) = write::audit_rename_paths(&row.params)
            .ok_or_else(|| SshError::invalid_input("审计记录缺少重命名路径"))?;
        client::session_handle(state.inner(), &row.server_id).await?;
        let source = write::SOURCE_DIRECT;
        let lock = guard.begin_write(&row.server_id)?;
        let outcome = write::rollback_rename(
            state.inner(),
            &db,
            &row.server_id,
            audit_id,
            &from,
            &to,
            source,
        )
        .await;
        drop(lock);
        return outcome;
    }

    let path = write::audit_path(&row.params)
        .ok_or_else(|| SshError::invalid_input("审计记录缺少目标路径"))?;
    client::session_handle(state.inner(), &row.server_id).await?;
    let source = write::SOURCE_DIRECT;
    let lock = guard.begin_write(&row.server_id)?;
    let outcome = match original_dir_still_empty(state.inner(), &row.server_id, &path).await {
        Ok(()) => {
            write::rollback_mkdir(
                state.inner(),
                &db,
                &row.server_id,
                audit_id,
                &path,
                source,
            )
            .await
        }
        // 前置条件不满足时不落审计行：那不是一次远端尝试，只是拒绝。
        Err(error) => Err(error),
    };
    drop(lock);
    outcome
}

#[tauri::command]
pub fn audit_list(
    db_state: State<'_, DbState>,
    limit: i64,
    offset: i64,
) -> Result<Vec<AuditRow>, SshError> {
    let db = database(&db_state)?;
    let (limit, offset) = page_bounds(limit, offset);
    db.audit_list(limit, offset).map_err(db_error)
}

#[cfg(test)]
mod tests {
    use super::{absolute_dir, docker_rollback_payload, empty_original_dir, page_bounds};
    use crate::db::AuditRow;
    use crate::ssh::error::SshError;
    use crate::ssh::sftp::dto::{FileEntry, FileKind, FileListing};

    #[test]
    fn audit_page_bounds_are_clamped() {
        assert_eq!(page_bounds(0, -5), (1, 0));
        assert_eq!(page_bounds(200, 400), (200, 400));
        assert_eq!(page_bounds(1000, 0), (500, 0));
    }

    #[test]
    fn absolute_dir_is_strict() {
        assert_eq!(absolute_dir("/data/reports").unwrap(), "/data/reports");
        assert_eq!(absolute_dir("/").unwrap(), "/");
        assert_eq!(absolute_dir("  /data  ").unwrap(), "/data");
        for dir in ["", "   ", "data", "./data", "~/data", "/data/\0x"] {
            assert_eq!(
                absolute_dir(dir).unwrap_err().code,
                "INVALID_INPUT",
                "dir {dir:?}"
            );
        }
    }

    fn listing(canonical_path: &str, entries: Vec<FileEntry>) -> FileListing {
        FileListing {
            path: "/data/x".to_string(),
            canonical_path: canonical_path.to_string(),
            entries,
            truncated: false,
        }
    }

    fn file_entry(name: &str) -> FileEntry {
        FileEntry {
            name: name.to_string(),
            path: format!("/data/x/{name}"),
            kind: FileKind::File,
            size: 1,
            mtime: None,
            mode: 0o644,
            mode_text: "-rw-r--r--".to_string(),
            uid: None,
            gid: None,
            symlink_target: None,
            target_kind: None,
        }
    }

    #[test]
    fn rollback_refuses_a_missing_original_dir() {
        let error =
            empty_original_dir("/data/x", Err(SshError::file_not_found("/data/x"))).unwrap_err();
        assert_eq!(error.code, "INVALID_INPUT");
        assert_eq!(error.message, "目标目录已不存在，无法回退");
    }

    #[test]
    fn rollback_refuses_non_empty_or_moved_dirs() {
        assert!(empty_original_dir("/data/x", Ok(listing("/data/x", vec![]))).is_ok());

        let filled = empty_original_dir(
            "/data/x",
            Ok(listing("/data/x", vec![file_entry("a.txt")])),
        )
        .unwrap_err();
        assert_eq!(filled.code, "INVALID_INPUT");
        assert_eq!(filled.message, "目标目录非空，无法回退");

        // 父目录被换成符号链接等情况下，服务端返回的规范路径不再等于原路径。
        let moved = empty_original_dir("/data/x", Ok(listing("/data/y", vec![]))).unwrap_err();
        assert_eq!(moved.code, "INVALID_INPUT");
        assert_eq!(moved.message, "目标路径已变更，无法回退");

        // 其它读取错误原样透出，不伪装成"拒绝回退"。
        let denied =
            empty_original_dir("/data/x", Err(SshError::permission_denied("/data/x"))).unwrap_err();
        assert_eq!(denied.code, "PERMISSION_DENIED");
    }

    #[test]
    fn docker_rollback_payload_reverses_the_action() {
        let id = "a".repeat(64);
        let row = AuditRow {
            id: 1,
            at_ms: 0,
            server_id: "srv".to_string(),
            server_name: "nas".to_string(),
            op: "docker.container.start".to_string(),
            params: format!(r#"{{"action":"start","containerId":"{id}","name":"web（aaaaaaaaaaaa）"}}"#),
            result: "success".to_string(),
            duration_ms: 1,
            permit_source: crate::guard::write::SOURCE_DIRECT.to_string(),
            rollback_of: None,
        };
        let payload = docker_rollback_payload(&row).unwrap();
        assert_eq!(payload.kind, "container.stop");
        assert_eq!(payload.audit_op, "docker.container.start.rollback");
        assert_eq!(payload.target, id);
        assert_eq!(payload.display, "web（aaaaaaaaaaaa）");

        let restart = AuditRow { op: "docker.container.restart".to_string(), ..row.clone() };
        assert!(docker_rollback_payload(&restart).is_none());
        let empty = AuditRow { params: "{}".to_string(), ..row.clone() };
        assert!(docker_rollback_payload(&empty).is_none());
        let malformed = AuditRow {
            params: r#"{"containerId":"../../../etc/passwd"}"#.to_string(),
            ..row
        };
        assert!(docker_rollback_payload(&malformed).is_none());
    }

    /// 执行方向与落库 op 相反：回退一条 stop 实际执行 start，审计仍记在原 op 上。
    #[test]
    fn docker_rollback_of_a_stop_starts_the_container() {
        let id = "a".repeat(64);
        let stop = AuditRow {
            id: 2,
            at_ms: 0,
            server_id: "srv".to_string(),
            server_name: "nas".to_string(),
            op: "docker.container.stop".to_string(),
            params: format!(r#"{{"action":"stop","containerId":"{id}","name":"web（aaaaaaaaaaaa）"}}"#),
            result: "success".to_string(),
            duration_ms: 1,
            permit_source: crate::guard::write::SOURCE_DIRECT.to_string(),
            rollback_of: None,
        };
        let reversed = docker_rollback_payload(&stop).unwrap();
        assert_eq!(reversed.kind, "container.start");
        assert_eq!(reversed.audit_op, "docker.container.stop.rollback");
        assert_eq!(reversed.target, id);
        assert_eq!(reversed.display, "web（aaaaaaaaaaaa）");
    }
}

//! 远程系统设置应用：只读探测 + 受控修改（写锁、sudo 提权、校验回滚、审计）。

pub mod ops;

use std::sync::Arc;
use std::time::Instant;

use serde::Serialize;
use serde_json::Value;
use tauri::State;

use crate::db::{Database, DbError, DbState};
use crate::guard::write::{audit_lost_after_success, audit_write_failed, record, SOURCE_SYSTEM};
use crate::guard::GuardService;
use crate::ssh::error::SshError;
use crate::ssh::session;
use crate::ssh::state::AppState;

use ops::SystemSettingsSnapshot;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplySettingsResult {
    pub audit_id: i64,
    pub message: String,
}

fn database(state: &State<'_, DbState>) -> Result<Arc<Database>, SshError> {
    let error = DbError::unavailable("本地数据库未就绪");
    state.handle().ok_or_else(|| SshError {
        code: error.code,
        message: error.message,
        hint: error.hint,
        stage: None,
        retryable: false,
    })
}

fn apply_failed(message: impl Into<String>) -> SshError {
    let mut error = SshError::write_failed(message);
    error.hint = "请检查设置项与服务器状态后重试。".to_string();
    error
}

#[tauri::command]
pub async fn system_settings_get(
    state: State<'_, Arc<AppState>>,
    server_id: String,
) -> Result<SystemSettingsSnapshot, SshError> {
    crate::ssh::commands::validate_server_id(&server_id)?;
    ops::read_overview(state.inner(), &server_id).await
}

#[tauri::command]
pub async fn system_settings_apply(
    state: State<'_, Arc<AppState>>,
    guard: State<'_, Arc<GuardService>>,
    db_state: State<'_, DbState>,
    server_id: String,
    kind: String,
    payload: Value,
) -> Result<ApplySettingsResult, SshError> {
    crate::ssh::commands::validate_server_id(&server_id)?;
    let handle = crate::ssh::sftp::client::session_handle(state.inner(), &server_id).await?;
    let snapshot = ops::read_overview(state.inner(), &server_id).await?;
    let prepared = ops::prepare(&kind, &payload, &snapshot)?;
    let elevation = session::elevation_of(state.inner(), &server_id).await;
    if !elevation.active() {
        return Err(SshError::sudo_required());
    }
    let db = database(&db_state)?;
    let _write = guard.begin_write(&server_id)?;
    let started = Instant::now();
    let params = serde_json::to_string(&prepared.params).unwrap_or_else(|_| "{}".to_string());
    let server_name = db
        .server_name(&server_id)
        .unwrap_or_else(|_| server_id.clone());

    let outcome = ops::run_script(&handle, &prepared.script, &elevation, prepared.timeout).await;
    let (result, message, operation_error): (&str, String, Option<SshError>) = match outcome {
        Ok(output) if output.code == Some(0) => ("success", prepared.message.clone(), None),
        Ok(output) => (
            "failed",
            ops::failure_message(&output, &prepared.message),
            Some(apply_failed(ops::failure_message(&output, &prepared.message))),
        ),
        Err(error) => {
            let result = if error.code == "TIMEOUT" { "unknown" } else { "failed" };
            let message = error.message.clone();
            let mapped = if result == "unknown" {
                let mut e = SshError::write_failed(format!("{}结果未知：{message}", prepared.message));
                e.hint = "操作可能已执行，请刷新设置核对。".to_string();
                e
            } else {
                apply_failed(message.clone())
            };
            (result, message, Some(mapped))
        }
    };

    let audit = record(
        &db,
        &server_id,
        &server_name,
        prepared.op,
        &params,
        result,
        started,
        SOURCE_SYSTEM,
        None,
    );
    match audit {
        Ok(audit_id) => {
            if let Some(error) = operation_error {
                Err(error)
            } else {
                Ok(ApplySettingsResult { audit_id, message })
            }
        }
        Err(audit_error) => {
            if let Some(error) = operation_error {
                Err(audit_write_failed(error, &audit_error, result == "unknown"))
            } else {
                Err(audit_lost_after_success(&prepared.message, &audit_error))
            }
        }
    }
}

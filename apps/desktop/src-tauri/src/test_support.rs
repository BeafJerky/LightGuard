//! 测试专用的 `AppState` 装配。
//!
//! 生产构建里这个模块不存在（`lib.rs` 用 `#[cfg(test)]` 声明它）。这里把告警服务
//! 与写锁服务接到"没有 Tauri 句柄、没有 SQLite 句柄"的形态，让命令层之外的用例也能
//! 拿到完整的 `AppState`，同时不碰磁盘、网络或应用清单。

use std::path::PathBuf;
use std::sync::Arc;

use crate::alerts::AlertService;
use crate::guard::GuardService;
use crate::ssh::state::AppState;

/// 测试用 `AppState`：服务永远不会发出事件，也不会读写数据库。
pub fn headless_state(config_dir: PathBuf) -> Arc<AppState> {
    let alerts = AlertService::new(None, None);
    let guard = GuardService::new();
    AppState::new(config_dir, alerts, guard)
}

/// 真实服务器测试的夹具根目录。Git Bash 会把路径型环境变量改写成 Windows
/// 路径（`/tmp` → `C:/Users/.../Temp`），让测试在错误的相对目录上运行；这里
/// 直接拒绝非 POSIX 绝对路径，并提示用户用 `MSYS2_ENV_CONV_EXCL` 排除。
pub fn remote_fixture_dir() -> Option<String> {
    let value = std::env::var("LG_TEST_REMOTE_DIR").ok()?;
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    assert!(
        value.starts_with('/'),
        "LG_TEST_REMOTE_DIR 必须是 POSIX 绝对路径，实际为 {value:?}；\
         Git Bash 会改写路径型环境变量，请设置 MSYS2_ENV_CONV_EXCL=LG_TEST_REMOTE_DIR 后重跑"
    );
    Some(value.trim_end_matches('/').to_string())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::headless_state;
    use crate::alerts::AlertService;
    use crate::guard::GuardService;
    use crate::ssh::state::AppState;

    #[test]
    fn headless_state_wires_guard_and_empty_alerts() {
        let dir = tempfile::tempdir().unwrap();
        let state = headless_state(dir.path().to_path_buf());
        assert!(!state.guard.is_write_active("srv"));
        assert_eq!(state.alerts.active_count(), 0);
        assert_eq!(state.config_dir, dir.path());
    }

    #[test]
    fn headless_state_keeps_the_service_handles_it_was_given() {
        let dir = tempfile::tempdir().unwrap();
        let alerts = AlertService::new(None, None);
        let guard = GuardService::new();
        let state = AppState::new(dir.path().to_path_buf(), alerts.clone(), guard.clone());
        assert!(Arc::ptr_eq(&state.alerts, &alerts));
        assert!(Arc::ptr_eq(&state.guard, &guard));
        let _lock = guard.begin_write("srv").unwrap();
        assert!(state.guard.is_write_active("srv"));
    }
}

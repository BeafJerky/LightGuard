//! 写操作互斥：同一服务器同一时刻只允许一个写操作，不落库、不写日志。

pub mod commands;
pub mod write;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

use crate::ssh::error::SshError;

fn lock_map<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

#[derive(Debug)]
pub struct GuardService {
    /// 每台服务器一把异步互斥量；只按需创建，条目数由服务器数量决定。
    locks: Mutex<HashMap<String, Arc<AsyncMutex<()>>>>,
    /// 当前有写操作在跑的服务器集合，用于 `WRITE_BUSY` 判定。
    active: Mutex<HashSet<String>>,
}

/// 持有写锁期间一直存活；析构（含 panic 展开）即清标记。
#[derive(Debug)]
pub struct WriteLock {
    server_id: String,
    service: Arc<GuardService>,
    _guard: OwnedMutexGuard<()>,
}

impl Drop for WriteLock {
    fn drop(&mut self) {
        lock_map(&self.service.active).remove(&self.server_id);
    }
}

impl GuardService {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            locks: Mutex::new(HashMap::new()),
            active: Mutex::new(HashSet::new()),
        })
    }

    pub fn begin_write(self: &Arc<Self>, server_id: &str) -> Result<WriteLock, SshError> {
        let lock = {
            let mut locks = lock_map(&self.locks);
            Arc::clone(
                locks
                    .entry(server_id.to_string())
                    .or_insert_with(|| Arc::new(AsyncMutex::new(()))),
            )
        };
        let guard = lock.try_lock_owned().map_err(|_| SshError::write_busy())?;
        lock_map(&self.active).insert(server_id.to_string());
        Ok(WriteLock {
            server_id: server_id.to_string(),
            service: Arc::clone(self),
            _guard: guard,
        })
    }

    pub fn is_write_active(&self, server_id: &str) -> bool {
        lock_map(&self.active).contains(server_id)
    }
}

#[cfg(test)]
mod tests {
    use super::GuardService;

    #[test]
    fn second_write_is_busy_until_first_drops() {
        let guard = GuardService::new();
        let first = guard.begin_write("srv").unwrap();
        assert!(guard.is_write_active("srv"));
        assert_eq!(guard.begin_write("srv").unwrap_err().code, "WRITE_BUSY");
        drop(first);
        assert!(!guard.is_write_active("srv"));
        assert!(guard.begin_write("srv").is_ok());
    }

    #[test]
    fn distinct_servers_write_concurrently() {
        let guard = GuardService::new();
        let first = guard.begin_write("srv_a").unwrap();
        let second = guard.begin_write("srv_b").unwrap();
        assert!(guard.is_write_active("srv_a"));
        assert!(guard.is_write_active("srv_b"));
        drop(first);
        assert!(!guard.is_write_active("srv_a"));
        assert!(guard.is_write_active("srv_b"));
        drop(second);
        assert!(!guard.is_write_active("srv_b"));
    }

    #[test]
    fn write_lock_releases_on_panic() {
        let guard = GuardService::new();
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _hold = guard.begin_write("srv").unwrap();
            panic!("写操作内部 panic");
        }));
        std::panic::set_hook(previous);
        assert!(outcome.is_err());
        assert!(!guard.is_write_active("srv"));
        assert!(guard.begin_write("srv").is_ok());
    }
}

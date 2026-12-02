use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TTL: Duration = Duration::from_secs(60);

#[derive(Debug, Clone)]
pub struct HandoffRecord {
    pub placeholder_root: PathBuf,
    pub destination: Option<PathBuf>,
    expires_at: Instant,
}

#[derive(Default)]
pub struct HandoffRegistry {
    inner: Mutex<HashMap<String, HandoffRecord>>, // token -> record
}

fn same_windows_path(left: &Path, right: &Path) -> bool {
    let normalize = |path: &Path| {
        path.to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .replace('/', "\\")
            .to_ascii_lowercase()
    };
    normalize(left) == normalize(right)
}

impl HandoffRegistry {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn register(&self, token: &str, root: PathBuf) {
        self.inner.lock().unwrap().insert(
            token.to_string(),
            HandoffRecord {
                placeholder_root: root,
                destination: None,
                expires_at: Instant::now() + TTL,
            },
        );
    }

    pub fn accept(&self, token: &str, source: &str, destination: &str) -> bool {
        let mut inner = self.inner.lock().unwrap();
        let Some(record) = inner.get_mut(token) else {
            return false;
        };
        if record.destination.is_some() || Instant::now() >= record.expires_at {
            return false;
        }
        let source = Path::new(source);
        let destination = Path::new(destination);
        let placeholder_name = record.placeholder_root.file_name();
        let destination_name = destination.file_name();
        let Some(parent) = destination.parent() else {
            return false;
        };
        if !same_windows_path(source, &record.placeholder_root)
            || placeholder_name != destination_name
            || !parent.is_absolute()
            || !parent.is_dir()
        {
            return false;
        }
        record.destination = Some(parent.to_path_buf());
        true
    }

    pub fn take_destination(&self, token: &str) -> Option<PathBuf> {
        self.inner
            .lock()
            .unwrap()
            .get(token)
            .and_then(|record| record.destination.clone())
    }

    pub fn remove(&self, token: &str) {
        self.inner.lock().unwrap().remove(token);
    }

    pub fn cleanup_expired(&self) {
        let now = Instant::now();
        self.inner.lock().unwrap().retain(|_, record| now < record.expires_at);
    }

    #[cfg(test)]
    pub fn expire_for_test(&self, after: Duration) {
        let mut inner = self.inner.lock().unwrap();
        for record in inner.values_mut() {
            record.expires_at = Instant::now() + after;
        }
    }
}

pub fn placeholder_root() -> PathBuf {
    std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("com.lightguard.desktop")
        .join("drag-handoff")
}

pub fn cleanup_stale_placeholder_roots() {
    if let Ok(entries) = std::fs::read_dir(placeholder_root()) {
        for entry in entries.flatten() {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(id: &str) -> PathBuf {
        PathBuf::from(format!("C:/x/drag-handoff/{id}"))
    }

    #[test]
    fn accepts_only_the_registered_token_once() {
        let registry = HandoffRegistry::new();
        let dest = tempfile::tempdir().unwrap();
        let destination = dest
            .path()
            .join("0123456789abcdef0123456789abcdef")
            .to_string_lossy()
            .to_string();
        registry.register("0123456789abcdef0123456789abcdef", root("0123456789abcdef0123456789abcdef"));
        assert!(registry.accept(
            "0123456789abcdef0123456789abcdef",
            "C:/x/drag-handoff/0123456789abcdef0123456789abcdef",
            &destination,
        ));
        assert!(!registry.accept(
            "0123456789abcdef0123456789abcdef",
            "C:/x/drag-handoff/0123456789abcdef0123456789abcdef",
            &destination,
        ));
    }

    #[test]
    fn rejects_wrong_source_and_missing_request() {
        let registry = HandoffRegistry::new();
        let dest = tempfile::tempdir().unwrap();
        let destination = dest
            .path()
            .join("0123456789abcdef0123456789abcdef")
            .to_string_lossy()
            .to_string();
        registry.register("0123456789abcdef0123456789abcdef", root("0123456789abcdef0123456789abcdef"));
        assert!(!registry.accept(
            "0123456789abcdef0123456789abcdef",
            "C:/x/drag-handoff/other",
            &destination,
        ));
        assert!(!registry.accept(
            "ffffffffffffffffffffffffffffffff",
            "C:/x",
            &destination
        ));
    }

    #[test]
    fn stores_destination_parent_not_placeholder_child() {
        let registry = HandoffRegistry::new();
        let dest = tempfile::tempdir().unwrap();
        let token = "0123456789abcdef0123456789abcdef";
        let destination = dest.path().join(token).to_string_lossy().to_string();
        registry.register(token, root(token));
        assert!(registry.accept(token, "C:/x/drag-handoff/0123456789abcdef0123456789abcdef", &destination));
        assert_eq!(registry.take_destination(token), Some(dest.path().to_path_buf()));
    }

    #[test]
    fn expires_old_requests() {
        let registry = HandoffRegistry::new();
        let dest = tempfile::tempdir().unwrap();
        let destination = dest
            .path()
            .join("0123456789abcdef0123456789abcdef")
            .to_string_lossy()
            .to_string();
        registry.register("0123456789abcdef0123456789abcdef", root("0123456789abcdef0123456789abcdef"));
        registry.expire_for_test(Duration::ZERO);
        assert!(!registry.accept(
            "0123456789abcdef0123456789abcdef",
            "C:/x/drag-handoff/0123456789abcdef0123456789abcdef",
            &destination,
        ));
    }
}
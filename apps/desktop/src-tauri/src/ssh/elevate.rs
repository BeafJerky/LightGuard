//! 会话级 sudo 提权状态与内存密码。
//!
//! 密码只在当前会话的内存中保存，服务端命令通过 stdin 交给 `sudo -S`；
//! 不写入磁盘、审计、日志或备份。断开、重连、退出提权或会话销毁时释放并清零。

use std::fmt;
use std::sync::{Arc, RwLock};

use super::dto::ElevateStatus;
use super::sftp::path::shell_quote;

pub struct Secret(Vec<u8>);

impl Secret {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Secret(***)")
    }
}

pub fn wipe(bytes: &mut [u8]) {
    for byte in bytes.iter_mut() {
        *byte = 0;
    }
    std::hint::black_box(bytes);
}

struct Inner {
    password: Option<Arc<Secret>>,
    files_path: Option<String>,
    docker_path: Option<String>,
    reasons: Vec<String>,
}

/// 会话提权快照。内部是 Arc，克隆廉价；会话状态变化时由 [`ElevationRef`] 统一替换。
#[derive(Clone, Default)]
pub struct Elevation {
    inner: Option<Arc<Inner>>,
}

pub type ElevationRef = Arc<RwLock<Elevation>>;

pub fn new_elevation_ref(elevation: Elevation) -> ElevationRef {
    Arc::new(RwLock::new(elevation))
}

pub fn snapshot(reference: &ElevationRef) -> Elevation {
    reference
        .read()
        .map(|elevation| elevation.clone())
        .unwrap_or_default()
}

pub fn replace(reference: &ElevationRef, elevation: Elevation) {
    if let Ok(mut guard) = reference.write() {
        *guard = elevation;
    }
}

/// 构造好的远端命令：`command` 交给 SSH exec；`stdin` 需要发送后清零。
pub struct RemoteCommand {
    pub command: String,
    pub stdin: Option<Vec<u8>>,
}

impl Drop for RemoteCommand {
    fn drop(&mut self) {
        if let Some(bytes) = self.stdin.as_mut() {
            wipe(bytes);
        }
    }
}

impl Elevation {
    pub fn inactive() -> Self {
        Self::default()
    }

    pub fn build(
        password: Option<Vec<u8>>,
        files_path: Option<String>,
        docker_path: Option<String>,
        reasons: Vec<String>,
    ) -> Self {
        Self {
            inner: Some(Arc::new(Inner {
                password: password.map(|bytes| Arc::new(Secret::new(bytes))),
                files_path,
                docker_path,
                reasons,
            })),
        }
    }

    pub fn with_capabilities(
        &self,
        files_path: Option<String>,
        docker_path: Option<String>,
        reasons: Vec<String>,
    ) -> Self {
        let Some(inner) = &self.inner else {
            return Self::default();
        };
        Self {
            inner: Some(Arc::new(Inner {
                password: inner.password.clone(),
                files_path,
                docker_path,
                reasons,
            })),
        }
    }

    pub fn active(&self) -> bool {
        self.inner.is_some()
    }

    pub fn passwordless(&self) -> bool {
        self.inner
            .as_ref()
            .is_some_and(|inner| inner.password.is_none())
    }

    pub fn files_path(&self) -> Option<&str> {
        self.inner.as_ref()?.files_path.as_deref()
    }

    pub fn docker_active(&self) -> bool {
        self.inner
            .as_ref()
            .is_some_and(|inner| inner.docker_path.is_some())
    }

    pub fn reasons(&self) -> &[String] {
        self.inner
            .as_ref()
            .map(|inner| inner.reasons.as_slice())
            .unwrap_or(&[])
    }

    pub fn status(&self) -> ElevateStatus {
        ElevateStatus {
            active: self.active(),
            passwordless: self.passwordless(),
            files: self.files_path().is_some(),
            docker: self.docker_active(),
            reasons: self.reasons().to_vec(),
        }
    }

    /// 供 Docker 链路使用：只有探测到 docker 命令的提权会话才走 Docker 提权路径。
    pub fn docker_elevation(&self) -> Elevation {
        if self.docker_active() {
            self.clone()
        } else {
            Self::inactive()
        }
    }

    pub(crate) fn password_text(&self) -> Option<&str> {
        let secret = self.inner.as_ref()?.password.as_ref()?;
        std::str::from_utf8(secret.as_bytes()).ok()
    }

    pub fn password_line(&self) -> Option<Vec<u8>> {
        let secret = self.inner.as_ref()?.password.as_ref()?;
        let mut bytes = secret.as_bytes().to_vec();
        bytes.push(b'\n');
        Some(bytes)
    }

    /// 把任意 shell 脚本包装成 exec 命令；激活提权时通过 sudo 执行。
    pub fn wrap(&self, script: &str) -> RemoteCommand {
        let quoted = shell_quote(script);
        if !self.active() {
            return RemoteCommand {
                command: format!("sh -c {quoted}"),
                stdin: None,
            };
        }
        if self.passwordless() {
            RemoteCommand {
                command: format!("sudo -n sh -c {quoted}"),
                stdin: None,
            }
        } else {
            RemoteCommand {
                command: format!("sudo -S -p '' sh -c {quoted}"),
                stdin: self.password_line(),
            }
        }
    }

    /// 固定命令的提权包装：不额外套一层 `sh -c`，用于交互式或已带参数的固定命令。
    pub fn direct_command(&self, command: &str) -> RemoteCommand {
        if !self.active() {
            return RemoteCommand {
                command: command.to_string(),
                stdin: None,
            };
        }
        if self.passwordless() {
            RemoteCommand {
                command: format!("sudo -n {command}"),
                stdin: None,
            }
        } else {
            RemoteCommand {
                command: format!("sudo -S -p '' {command}"),
                stdin: self.password_line(),
            }
        }
    }

    /// 交互式固定命令（如容器终端）：密码模式先关闭回显，验证后恢复再 exec。
    pub fn terminal_command_for(&self, command: &str) -> RemoteCommand {
        if !self.active() {
            return RemoteCommand {
                command: command.to_string(),
                stdin: None,
            };
        }
        if self.passwordless() {
            return RemoteCommand {
                command: format!("sudo -n {command}"),
                stdin: None,
            };
        }
        let inner = format!("stty echo 2>/dev/null; exec {command}");
        let sudo = format!("sudo -S -p '' -H sh -c {}", shell_quote(&inner));
        let script = format!("stty -echo 2>/dev/null; {sudo}");
        RemoteCommand {
            command: format!("sh -c {}", shell_quote(&script)),
            stdin: self.password_line(),
        }
    }

    /// 交互式 root shell 的启动命令；密码模式先关闭回显并立即在启动前写入密码。
    pub fn terminal_command(&self) -> RemoteCommand {
        if !self.active() {
            return RemoteCommand {
                command: String::new(),
                stdin: None,
            };
        }
        if self.passwordless() {
            return RemoteCommand {
                command: "sudo -n -i".to_string(),
                stdin: None,
            };
        }
        let inner = "stty echo 2>/dev/null; exec \"${SHELL:-/bin/bash}\" -l";
        let sudo = format!("sudo -S -p '' -H sh -c {}", shell_quote(inner));
        let script = format!("stty -echo 2>/dev/null; {sudo}");
        RemoteCommand {
            command: format!("sh -c {}", shell_quote(&script)),
            stdin: self.password_line(),
        }
    }

    /// 以 root 身份启动远端 sftp-server；密码通过首行 stdin 交给 sudo。
    pub fn sftp_command(&self, path: &str) -> RemoteCommand {
        let quoted = shell_quote(path);
        if !self.active() {
            return RemoteCommand {
                command: String::new(),
                stdin: None,
            };
        }
        if self.passwordless() {
            return RemoteCommand {
                command: format!("sudo -n {quoted}"),
                stdin: None,
            };
        }
        RemoteCommand {
            command: format!("sudo -S -p '' {quoted}"),
            stdin: self.password_line(),
        }
    }
}

impl fmt::Debug for Elevation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.inner {
            Some(inner) => formatter
                .debug_struct("Elevation")
                .field("passwordless", &inner.password.is_none())
                .field("files", &inner.files_path.is_some())
                .field("docker", &inner.docker_path.is_some())
                .finish(),
            None => formatter.write_str("Elevation(inactive)"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inactive_wraps_a_plain_shell_without_sudo() {
        let elevation = Elevation::inactive();
        assert!(!elevation.active());
        assert!(!elevation.docker_elevation().active());
        let remote = elevation.wrap("true");
        assert_eq!(remote.command, "sh -c 'true'");
        assert!(remote.stdin.is_none());
        assert_eq!(elevation.status().reasons.len(), 0);
    }

    #[test]
    fn passwordless_elevation_uses_non_interactive_sudo() {
        let elevation = Elevation::build(
            None,
            Some("/usr/libexec/openssh/sftp-server".to_string()),
            Some("/usr/bin/docker".to_string()),
            Vec::new(),
        );
        assert!(elevation.active());
        assert!(elevation.passwordless());
        assert!(elevation.docker_elevation().active());
        assert_eq!(elevation.wrap("true").command, "sudo -n sh -c 'true'");
        assert_eq!(
            elevation.sftp_command("/usr/libexec/openssh/sftp-server").command,
            "sudo -n '/usr/libexec/openssh/sftp-server'"
        );
        assert_eq!(elevation.terminal_command().command, "sudo -n -i");
        assert_eq!(
            elevation.terminal_command_for("docker exec -it 'x' '/bin/sh'").command,
            "sudo -n docker exec -it 'x' '/bin/sh'"
        );
        assert!(elevation.password_line().is_none());
        let status = elevation.status();
        assert!(status.active && status.passwordless && status.files && status.docker);
        assert!(status.reasons.is_empty());
    }

    #[test]
    fn password_elevation_feeds_sudo_via_stdin_and_redacts_debug() {
        let elevation = Elevation::build(
            Some(b"s3cret".to_vec()),
            Some("/usr/lib/openssh/sftp-server".to_string()),
            None,
            vec!["未找到 docker 命令，容器操作不提权".to_string()],
        );
        assert!(elevation.active());
        assert!(!elevation.passwordless());
        assert!(!elevation.docker_active());
        assert!(!elevation.docker_elevation().active());
        assert_eq!(elevation.password_text(), Some("s3cret"));

        let remote = elevation.wrap("echo hi");
        assert_eq!(remote.command, "sudo -S -p '' sh -c 'echo hi'");
        assert_eq!(remote.stdin.as_deref(), Some(b"s3cret\n".as_slice()));

        let sftp = elevation.sftp_command("/usr/lib/openssh/sftp-server");
        assert_eq!(sftp.command, "sudo -S -p '' '/usr/lib/openssh/sftp-server'");
        assert_eq!(sftp.stdin.as_deref(), Some(b"s3cret\n".as_slice()));

        let shell = elevation.terminal_command();
        assert!(shell.command.contains("stty -echo"));
        assert!(shell.command.contains("sudo -S -p"));
        assert!(shell.command.contains("-H sh -c"));
        assert!(shell.command.contains("stty echo"));
        assert_eq!(shell.stdin.as_deref(), Some(b"s3cret\n".as_slice()));

        let container = elevation.terminal_command_for("docker exec -it 'c' '/bin/sh'");
        assert!(container.command.contains("stty -echo"));
        assert!(container.command.contains("sudo -S -p"));
        assert!(container.command.contains("-H sh -c"));
        assert!(container.command.contains("exec docker exec -it"));
        assert_eq!(container.stdin.as_deref(), Some(b"s3cret\n".as_slice()));

        let debug = format!("{elevation:?}");
        assert!(!debug.contains("s3cret"));
        let status = elevation.status();
        assert!(status.active && !status.passwordless && status.files && !status.docker);
        assert_eq!(status.reasons, vec!["未找到 docker 命令，容器操作不提权"]);
    }

    #[test]
    fn wipe_zeroes_secret_bytes() {
        let mut bytes = b"s3cret\n".to_vec();
        wipe(&mut bytes);
        assert!(bytes.iter().all(|byte| *byte == 0));
    }
}

pub mod archive;
pub mod client;
pub mod commands;
pub mod delete;
pub mod dto;
pub mod drag;
pub mod list;
pub mod path;
pub mod preview;
pub mod search;
pub mod transfer;

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use super::client;
    use super::dto::FileKind;
    use super::list;
    use super::path::shell_quote;
    use super::preview;
    use super::transfer;
    use crate::ssh::credentials::CredentialStore;
    use crate::ssh::dto::{AuthKind, ConnectInput};
    use crate::ssh::session;

    /// Credentials for the real-server test. All three of `LG_SSH_HOST`,
    /// `LG_SSH_USER` and `LG_SSH_PASSWORD` must be non-empty; `LG_SSH_PORT`
    /// defaults to 22.
    fn env() -> Option<(String, String, String, u16)> {
        let host = std::env::var("LG_SSH_HOST").ok()?;
        let user = std::env::var("LG_SSH_USER").ok()?;
        let password = std::env::var("LG_SSH_PASSWORD").ok()?;
        if host.is_empty() || user.is_empty() || password.is_empty() {
            return None;
        }
        let port = std::env::var("LG_SSH_PORT")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(22);
        Some((host, user, password, port))
    }

    /// Opt-in round trip against a real server: home, listing, stat, text
    /// preview, single-file download and directory download all go through the
    /// production code paths. Everything is read-only; the only writes are the
    /// downloads inside a local temporary directory. Without `LG_SSH_*` the test
    /// prints a skip line and passes, so CI stays offline-friendly.
    #[tokio::test]
    async fn real_sftp_readonly_roundtrip() {
        let Some((host, user, password, port)) = env() else {
            eprintln!("skipping: LG_SSH_* not set");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let store = CredentialStore::with_master_key(dir.path().to_path_buf(), [7u8; 32]);
        let outcome = session::connect(
            ConnectInput {
                server_id: "sftp-it".to_string(),
                host,
                port,
                user,
                auth: AuthKind::Password,
                secret: password,
                passphrase: None,
                remember: false,
                verify_host_key: false,
                elevate: Default::default(),
            },
            dir.path(),
            &store,
        )
        .await
        .expect("connect");

        let state = crate::test_support::headless_state(dir.path().to_path_buf());
        state.sessions.lock().await.insert(
            "sftp-it".to_string(),
            Arc::new(tokio::sync::Mutex::new(outcome.entry)),
        );

        let home = list::home(&state, "sftp-it").await.expect("home");
        assert!(home.starts_with('/'), "home must be absolute: {home}");
        let listing = list::list(&state, "sftp-it", &home).await.expect("list home");
        assert_eq!(listing.canonical_path, home);
        assert!(PathBuf::from(&listing.path).has_root());

        // /etc/hostname 在部分 NAS 镜像上是 0 字节文件；/etc/passwd 始终存在、
        // 可读且非空，才能验证"预览与下载都有内容"。
        let text_file = "/etc/passwd";
        let stat = list::stat(&state, "sftp-it", text_file)
            .await
            .expect("stat");
        assert_eq!(stat.kind, FileKind::File);
        assert!(stat.size > 0, "{text_file} must not be empty");

        let text = preview::text(&state, "sftp-it", text_file)
            .await
            .expect("preview");
        assert!(
            !text.content.trim().is_empty(),
            "empty text preview for {text_file} ({} bytes)",
            text.bytes
        );

        let client = client::acquire(&state, "sftp-it").await.expect("client");
        let cancel = AtomicBool::new(false);
        let file = dir.path().join("passwd.txt");
        let outcome = transfer::download_file(
            &client,
            text_file,
            &file,
            "it-file",
            &cancel,
            |_, _| {},
        )
        .await
        .expect("download");
        assert!(matches!(outcome, transfer::TransferOutcome::Saved { .. }));
        assert!(!std::fs::read(&file).unwrap().is_empty());

        // 默认用登录用户的家目录：按定义可读，且不像 /etc/apt 那样依赖具体发行版。
        let source = std::env::var("LG_SSH_DIR").unwrap_or_else(|_| home.clone());
        let archive = dir.path().join("dir.tar.gz");
        let handle = client::session_handle(&state, "sftp-it")
            .await
            .expect("handle");
        let outcome = transfer::download_dir(
            &handle,
            &client,
            &source,
            &archive,
            "it-archive",
            &cancel,
            |_, _| {},
        )
        .await
        .expect("tar");
        assert!(matches!(outcome, transfer::TransferOutcome::Saved { .. }));
        let bytes = std::fs::read(&archive).unwrap();
        assert_eq!(&bytes[..2], &[0x1f, 0x8b]);

        if let Ok(denied_source) = std::env::var("LG_SSH_DENIED_DIR") {
            let denied = dir.path().join("denied.tar.gz");
            let error = transfer::download_dir(
                &handle,
                &client,
                &denied_source,
                &denied,
                "it-denied",
                &cancel,
                |_, _| {},
            )
            .await
            .expect_err("unreadable subtree must fail");
            assert_eq!(error.code, "TRANSFER_FAILED");
            assert!(error.message.contains("退出码"));
            assert!(!std::fs::read_dir(dir.path())
                .unwrap()
                .any(|entry| entry
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .contains(".lgpart")));
        }

        let missing = list::stat(&state, "sftp-it", "/definitely-not-here-12345").await;
        assert_eq!(missing.unwrap_err().code, "FILE_NOT_FOUND");

        client::drop_for_server(&state, "sftp-it").await;
    }

    /// Runs one remote shell command over `handle` and returns its exit status
    /// plus the merged stdout/stderr bytes as lossy text. Some servers send
    /// EOF/close before the exit-status; a late status gets the same short
    /// grace window as the tar path in `transfer`.
    async fn exec(
        handle: &russh::client::Handle<session::ClientHandler>,
        command: &str,
    ) -> (u32, String) {
        use russh::ChannelMsg;

        let mut channel = handle.channel_open_session().await.expect("channel");
        channel.exec(true, command).await.expect("exec");
        let mut code = None;
        let mut output = Vec::new();
        loop {
            match channel.wait().await {
                Some(ChannelMsg::Data { data }) => output.extend_from_slice(&data),
                Some(ChannelMsg::ExtendedData { data, .. }) => output.extend_from_slice(&data),
                Some(ChannelMsg::ExitStatus { exit_status }) => code = Some(exit_status),
                Some(ChannelMsg::ExitSignal {
                    signal_name,
                    error_message,
                    ..
                }) => output.extend_from_slice(
                    format!("\n[exit-signal] {signal_name:?} {error_message}").as_bytes(),
                ),
                Some(ChannelMsg::Eof) | Some(ChannelMsg::Close) | None => break,
                _ => {}
            }
        }
        if code.is_none() {
            let deadline = tokio::time::Instant::now() + Duration::from_secs(1);
            loop {
                let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
                if remaining.is_zero() {
                    break;
                }
                match tokio::time::timeout(remaining, channel.wait()).await {
                    Err(_) => break,
                    Ok(Some(ChannelMsg::Data { data })) => output.extend_from_slice(&data),
                    Ok(Some(ChannelMsg::ExtendedData { data, .. })) => {
                        output.extend_from_slice(&data)
                    }
                    Ok(Some(ChannelMsg::ExitStatus { exit_status })) => {
                        code = Some(exit_status);
                        break;
                    }
                    Ok(Some(ChannelMsg::ExitSignal {
                        signal_name,
                        error_message,
                        ..
                    })) => {
                        output.extend_from_slice(
                            format!("\n[exit-signal] {signal_name:?} {error_message}").as_bytes(),
                        );
                        break;
                    }
                    Ok(Some(ChannelMsg::Close)) | Ok(Some(ChannelMsg::Eof)) | Ok(None) => break,
                    Ok(Some(_)) => {}
                }
            }
        }
        (
            code.unwrap_or(255),
            String::from_utf8_lossy(&output).to_string(),
        )
    }

    /// Edge checks that only make sense against a real server: a 20 000 entry
    /// listing, a GB18030 text preview, a 10 MiB image preview, an SFTP
    /// reconnect, and a pre-canceled download that must leave no residue.
    /// Failures are collected instead of asserted so the caller always gets to
    /// run the cleanup command.
    async fn run_edge_checks(
        state: &crate::ssh::state::AppState,
        handle: &russh::client::Handle<session::ClientHandler>,
        fixture: &str,
        local: &Path,
    ) -> Vec<String> {
        let mut failures = Vec::new();

        macro_rules! record {
            ($label:expr, $result:expr) => {
                match $result {
                    Ok(value) => Some(value),
                    Err(error) => {
                        failures.push(format!("{}: {:?}", $label, error));
                        None
                    }
                }
            };
        }

        let started = Instant::now();
        if let Some(listing) = record!(
            "list 20k",
            list::list(state, "sftp-edge", &format!("{fixture}/many")).await
        ) {
            if listing.entries.len() != 20_000 {
                failures.push(format!(
                    "20k listing returned {} entries",
                    listing.entries.len()
                ));
            }
            if listing.truncated {
                failures.push("20k listing was truncated".to_string());
            }
            let elapsed = started.elapsed();
            if elapsed > Duration::from_secs(60) {
                failures.push(format!("20k listing took {elapsed:?}"));
            }
        }

        if let Some(text) = record!(
            "gb18030 preview",
            preview::text(state, "sftp-edge", &format!("{fixture}/gb18030.txt")).await
        ) {
            if text.encoding != "gb18030" {
                failures.push(format!("gb18030 preview decoded as {}", text.encoding));
            }
            if !text.content.contains("中文测试") {
                failures.push("gb18030 preview lost the text".to_string());
            }
        }

        if let Some(image) = record!(
            "10 MiB image preview",
            preview::image(state, "sftp-edge", &format!("{fixture}/big.png")).await
        ) {
            if image.bytes != 10 * 1024 * 1024 {
                failures.push(format!("image preview returned {} bytes", image.bytes));
            }
            if image.base64.is_empty() {
                failures.push("image preview returned no data".to_string());
            }
        }

        client::drop_for_server(state, "sftp-edge").await;
        if let Some(listing) = record!(
            "list after reconnect",
            list::list(state, "sftp-edge", fixture).await
        ) {
            if !listing
                .entries
                .iter()
                .any(|entry| entry.name == "gb18030.txt")
            {
                failures.push("reconnected listing missed the fixture file".to_string());
            }
        }

        let client = match record!(
            "re-acquire client",
            client::acquire(state, "sftp-edge").await
        ) {
            Some(client) => client,
            None => return failures,
        };
        let cancel = AtomicBool::new(true);
        let target = local.join("cancel.bin");
        if let Some(outcome) = record!(
            "pre-cancel download",
            transfer::download_file(
                &client,
                &format!("{fixture}/big.png"),
                &target,
                "edge-cancel",
                &cancel,
                |_, _| {},
            )
            .await
        ) {
            if !matches!(outcome, transfer::TransferOutcome::Canceled { bytes: 0 }) {
                failures.push(format!("pre-cancel download returned {outcome:?}"));
            }
            if target.exists() {
                failures.push("cancelled download left the target file".to_string());
            }
            if transfer::part_path(&target, "edge-cancel").exists() {
                failures.push("cancelled download left a .lgpart file".to_string());
            }
        }

        let (status, output) =
            exec(handle, &format!("test -f {}/big.png", shell_quote(fixture))).await;
        if status != 0 {
            failures.push(format!("fixture disappeared before cleanup: {output}"));
        }
        failures
    }

    /// Opt-in edge run against a real server. The fixture lives in a fresh
    /// `LG_TEST_REMOTE_DIR/lg-edge-<stamp>` directory, is never written outside
    /// it, and is removed with `rm -rf` on every exit path. Without `LG_SSH_*`
    /// or `LG_TEST_REMOTE_DIR` the test prints a skip line and returns, so it is
    /// never mistaken for a real-server pass.
    #[tokio::test]
    async fn real_sftp_edges() {
        let Some((host, user, password, port)) = env() else {
            eprintln!("skipping: LG_SSH_* not set");
            return;
        };
        let Some(root) = crate::test_support::remote_fixture_dir() else {
            eprintln!("skipping: LG_TEST_REMOTE_DIR not set");
            return;
        };

        let dir = tempfile::tempdir().unwrap();
        let store = CredentialStore::with_master_key(dir.path().to_path_buf(), [8u8; 32]);
        let outcome = session::connect(
            ConnectInput {
                server_id: "sftp-edge".to_string(),
                host,
                port,
                user,
                auth: AuthKind::Password,
                secret: password,
                passphrase: None,
                remember: false,
                verify_host_key: false,
                elevate: Default::default(),
            },
            dir.path(),
            &store,
        )
        .await
        .expect("connect");

        let state = crate::test_support::headless_state(dir.path().to_path_buf());
        state.sessions.lock().await.insert(
            "sftp-edge".to_string(),
            Arc::new(tokio::sync::Mutex::new(outcome.entry)),
        );
        let handle = client::session_handle(&state, "sftp-edge")
            .await
            .expect("handle");

        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let fixture = format!("{}/lg-edge-{stamp}", root.trim_end_matches('/'));
        let quoted = shell_quote(&fixture);
        // 只依赖 POSIX sh 与 coreutils/BusyBox 都提供的命令：不假设 `dd
        // status=none`、`seq` 或 `xargs` 存在。stage 标记让失败时能看出停在哪一步。
        let setup = format!(
            "set -e; mkdir -p {quoted}/many; echo 'stage=mkdir'; \
             printf '\\326\\320\\316\\304\\262\\342\\312\\324\\n' > {quoted}/gb18030.txt; echo 'stage=gb18030'; \
             dd if=/dev/zero of={quoted}/big.png bs=1024 count=10240; echo 'stage=big'; \
             i=0; while [ $i -lt 20000 ]; do : > {quoted}/many/file$i; i=$((i+1)); done; echo 'stage=many'"
        );
        let (status, output) = exec(&handle, &setup).await;
        if status != 0 {
            let _ = exec(&handle, &format!("rm -rf {quoted}")).await;
            panic!("fixture setup failed: {output}");
        }

        let failures = run_edge_checks(&state, &handle, &fixture, dir.path()).await;
        let (status, output) = exec(&handle, &format!("rm -rf {quoted}")).await;
        client::drop_for_server(&state, "sftp-edge").await;

        assert_eq!(status, 0, "fixture cleanup failed: {output}");
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// 提权探测：只读列出非 root 账户、wheel 组、sudo 与 sftp-server 位置。
    /// 带 `LG_SSH_*` 运行；不设置时跳过。
    #[tokio::test]
    async fn real_sudo_discovery() {
        let Some((host, user, password, port)) = env() else {
            eprintln!("skipping: LG_SSH_* not set");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let store = CredentialStore::with_master_key(dir.path().to_path_buf(), [9u8; 32]);
        let outcome = session::connect(
            ConnectInput {
                server_id: "sudo-probe".to_string(),
                host,
                port,
                user,
                auth: AuthKind::Password,
                secret: password,
                passphrase: None,
                remember: false,
                verify_host_key: false,
                elevate: Default::default(),
            },
            dir.path(),
            &store,
        )
        .await
        .expect("connect");
        let state = crate::test_support::headless_state(dir.path().to_path_buf());
        state.sessions.lock().await.insert(
            "sudo-probe".to_string(),
            Arc::new(tokio::sync::Mutex::new(outcome.entry)),
        );
        let handle = client::session_handle(&state, "sudo-probe")
            .await
            .expect("handle");
        let command = "id -u; \
            getent passwd | awk -F: '$3>=1000 && $3<65534 {print \"user:\"$1}'; \
            getent group wheel || true; \
            for p in /usr/libexec/openssh/sftp-server /usr/lib/openssh/sftp-server; do [ -x \"$p\" ] && echo \"sftp:$p\"; done; \
            sudo -n true; echo \"sudo:$?\"";
        let (status, output) = exec(&handle, command).await;
        eprintln!("probe status={status}\n{output}");
        assert_eq!(status, 0, "{output}");
        client::drop_for_server(&state, "sudo-probe").await;
    }

    /// 提权最小验证：以 wheel 账户 `beafjerky` 的身份，
    /// 1) PTY + exec `sudo -n -i` 得到可交互 root shell；
    /// 2) exec `sudo -n sftp-server` 承载 SFTP 握手与 /root 读写。
    #[tokio::test]
    async fn real_sudo_minimal_probe() {
        use tokio::io::AsyncWriteExt;

        let Some((host, user, password, port)) = env() else {
            eprintln!("skipping: LG_SSH_* not set");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let store = CredentialStore::with_master_key(dir.path().to_path_buf(), [9u8; 32]);
        let outcome = session::connect(
            ConnectInput {
                server_id: "sudo-min".to_string(),
                host,
                port,
                user,
                auth: AuthKind::Password,
                secret: password,
                passphrase: None,
                remember: false,
                verify_host_key: false,
                elevate: Default::default(),
            },
            dir.path(),
            &store,
        )
        .await
        .expect("connect");
        let state = crate::test_support::headless_state(dir.path().to_path_buf());
        state.sessions.lock().await.insert(
            "sudo-min".to_string(),
            Arc::new(tokio::sync::Mutex::new(outcome.entry)),
        );
        let handle = client::session_handle(&state, "sudo-min")
            .await
            .expect("handle");
        // 默认用 root 的 sudo 验证通道机制；设置 LG_SSH_ELEVATE_USER 时切到该账户。
        let elevate_user = std::env::var("LG_SSH_ELEVATE_USER").ok();
        let (term_command, sftp_command) = match elevate_user.as_deref() {
            Some(name) if !name.is_empty() => (
                format!("sudo -n -u {name} sudo -n -i"),
                format!("sudo -n -u {name} sudo -n /usr/libexec/openssh/sftp-server"),
            ),
            _ => (
                "sudo -n -i".to_string(),
                "sudo -n /usr/libexec/openssh/sftp-server".to_string(),
            ),
        };

        // 1) PTY + exec：外层 sudo 切到 beafjerky，内层 sudo -i 以 wheel 免密提权。
        let (terminal_entry, mut terminal_read) = crate::ssh::terminal::open_exec(
            &handle,
            "sudo-min",
            "sudo -i",
            100,
            30,
            &term_command,
        )
        .await
        .expect("open elevated terminal");
        crate::ssh::terminal::write(&terminal_entry, "echo LGUID:$(id -u)\n")
            .await
            .expect("write terminal");

        let mut output = String::new();
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(12);
        loop {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                break;
            }
            match tokio::time::timeout(remaining, terminal_read.read.wait()).await {
                Ok(Some(russh::ChannelMsg::Data { data })) => {
                    output.push_str(&String::from_utf8_lossy(&data));
                    if output.contains("LGUID:0") {
                        break;
                    }
                }
                Ok(Some(russh::ChannelMsg::Close)) | Ok(None) => break,
                Ok(Some(_)) => {}
                Err(_) => break,
            }
        }
        let _ = crate::ssh::terminal::write(&terminal_entry, "exit\n").await;
        crate::ssh::terminal::close(terminal_entry).await;
        assert!(output.contains("LGUID:0"), "terminal output: {output}");

        // 2) exec `sudo -n sftp-server`：直接交给 SftpSession 握手并在 /root 读写。
        let channel = handle.channel_open_session().await.expect("channel");
        channel
            .exec(true, sftp_command.as_str())
            .await
            .expect("exec sftp-server");
        let sftp = russh_sftp::client::SftpSession::new(channel.into_stream())
            .await
            .expect("sftp handshake");
        assert_eq!(
            sftp.canonicalize("/root").await.expect("canonicalize"),
            "/root"
        );
        let probe = format!("/root/lg-sudo-probe-{}.txt", crate::alerts::now_ms());
        let mut file = sftp.create(&probe).await.expect("create");
        file.write_all(b"sudo-sftp-ok").await.expect("write");
        file.close().await.expect("close");
        let meta = sftp.metadata(&probe).await.expect("metadata");
        assert_eq!(meta.uid, Some(0), "uploaded as root");
        sftp.remove_file(&probe).await.expect("remove");

        client::drop_for_server(&state, "sudo-min").await;
    }

    /// 临时 sudoers 验证：创建 → 以 beafjerky 验证 PTY/SFTP → 无条件删除。
    /// 只在用户明确授权的测试机上运行；清理先于断言。
    #[tokio::test]
    async fn real_elevation_verify_temp_sudoers() {
        use tokio::io::AsyncWriteExt;

        if std::env::var("LG_ALLOW_TEMP_SUDOERS").ok().as_deref() != Some("1") {
            eprintln!("skipping: LG_ALLOW_TEMP_SUDOERS not set");
            return;
        }
        let Some((host, user, password, port)) = env() else {
            eprintln!("skipping: LG_SSH_* not set");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let store = CredentialStore::with_master_key(dir.path().to_path_buf(), [9u8; 32]);
        let outcome = session::connect(
            ConnectInput {
                server_id: "elev-verify".to_string(),
                host,
                port,
                user,
                auth: AuthKind::Password,
                secret: password,
                passphrase: None,
                remember: false,
                verify_host_key: false,
                elevate: Default::default(),
            },
            dir.path(),
            &store,
        )
        .await
        .expect("connect");
        let state = crate::test_support::headless_state(dir.path().to_path_buf());
        state.sessions.lock().await.insert(
            "elev-verify".to_string(),
            Arc::new(tokio::sync::Mutex::new(outcome.entry)),
        );
        let handle = client::session_handle(&state, "elev-verify")
            .await
            .expect("handle");

        let setup = "printf '%s\\n' 'beafjerky ALL=(ALL) NOPASSWD:ALL' > /etc/sudoers.d/lightguard-test \
            && chmod 0440 /etc/sudoers.d/lightguard-test \
            && visudo -cf /etc/sudoers.d/lightguard-test";
        let cleanup = "rm -f /etc/sudoers.d/lightguard-test";

        let (setup_status, setup_output) = exec(&handle, setup).await;
        let result: Result<(), String> = async {
            if setup_status != 0 {
                return Err(format!("sudoers setup failed: {setup_output}"));
            }
            let (status, output) = exec(
                &handle,
                "sudo -n -u beafjerky sudo -n true; echo ELEV:$?",
            )
            .await;
            if status != 0 || !output.contains("ELEV:0") {
                return Err(format!("non-root sudo failed: {output}"));
            }

            let (entry, mut reader) = crate::ssh::terminal::open_exec(
                &handle,
                "elev-verify",
                "sudo -i",
                100,
                30,
                "sudo -n -u beafjerky sudo -n -i",
            )
            .await
            .map_err(|error| format!("open terminal: {error:?}"))?;
            crate::ssh::terminal::write(&entry, "echo LGUID:$(id -u)\n")
                .await
                .map_err(|error| format!("write: {error:?}"))?;
            let mut output = String::new();
            let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(12);
            loop {
                let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
                if remaining.is_zero() {
                    break;
                }
                match tokio::time::timeout(remaining, reader.read.wait()).await {
                    Ok(Some(russh::ChannelMsg::Data { data })) => {
                        output.push_str(&String::from_utf8_lossy(&data));
                        if output.contains("LGUID:0") {
                            break;
                        }
                    }
                    Ok(Some(russh::ChannelMsg::Close)) | Ok(None) => break,
                    Ok(Some(_)) => {}
                    Err(_) => break,
                }
            }
            let _ = crate::ssh::terminal::write(&entry, "exit\n").await;
            crate::ssh::terminal::close(entry).await;
            if !output.contains("LGUID:0") {
                return Err(format!("terminal output: {output}"));
            }

            let channel = handle
                .channel_open_session()
                .await
                .map_err(|error| format!("channel: {error}"))?;
            channel
                .exec(
                    true,
                    "sudo -n -u beafjerky sudo -n /usr/libexec/openssh/sftp-server",
                )
                .await
                .map_err(|error| format!("exec sftp-server: {error}"))?;
            let sftp = russh_sftp::client::SftpSession::new(channel.into_stream())
                .await
                .map_err(|error| format!("sftp handshake: {error}"))?;
            sftp.canonicalize("/root")
                .await
                .map_err(|error| format!("canonicalize: {error}"))?;
            let probe = format!("/root/lg-elev-probe-{}.txt", crate::alerts::now_ms());
            let mut file = sftp
                .create(&probe)
                .await
                .map_err(|error| format!("create: {error}"))?;
            file.write_all(b"elevation-ok")
                .await
                .map_err(|error| format!("write: {error}"))?;
            file.close().await.map_err(|error| format!("close: {error}"))?;
            let meta = sftp
                .metadata(&probe)
                .await
                .map_err(|error| format!("metadata: {error}"))?;
            sftp.remove_file(&probe)
                .await
                .map_err(|error| format!("remove: {error}"))?;
            if meta.uid != Some(0) {
                return Err(format!("uploaded uid mismatch: {:?}", meta.uid));
            }
            Ok(())
        }
        .await;

        let (cleanup_status, cleanup_output) = exec(&handle, cleanup).await;
        client::drop_for_server(&state, "elev-verify").await;

        assert_eq!(cleanup_status, 0, "sudoers cleanup failed: {cleanup_output}");
        result.unwrap();
    }
}

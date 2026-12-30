//! 远程系统设置的只读探测、参数校验与固定脚本生成。
//! 所有远端变更脚本都在这里构造，命令层不拼 shell；验证失败或执行失败时脚本自行回滚。

use std::net::IpAddr;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use russh::client::Handle;
use serde::{Deserialize, Serialize};

use crate::ssh::elevate::Elevation;
use crate::ssh::error::SshError;
use crate::ssh::session::{self, ClientHandler};
use crate::ssh::sftp::path::shell_quote;
use crate::ssh::state::AppState;

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DnsSnapshot {
    pub servers: Vec<String>,
    pub managed: bool,
    pub editable: bool,
    pub reason: String,
    #[serde(skip)]
    pub raw_lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SshSnapshot {
    pub editable: bool,
    pub reason: String,
    pub port: u16,
    pub permit_root_login: String,
    pub password_authentication: bool,
    pub pubkey_authentication: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct KernelSnapshot {
    pub swappiness: u8,
    pub bbr_enabled: bool,
    pub bbr_supported: bool,
    pub congestion_control: String,
    pub default_qdisc: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SwapEntry {
    pub path: String,
    pub kind: String,
    pub size_mb: u64,
    pub used_mb: u64,
    pub priority: i32,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SwapSnapshot {
    pub swaps: Vec<SwapEntry>,
    pub total_mb: u64,
    pub free_mb: u64,
    pub managed_exists: bool,
    pub managed_active: bool,
    pub managed_size_mb: Option<u64>,
    pub managed_in_fstab: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SystemSettingsSnapshot {
    pub hostname: String,
    pub os_name: String,
    pub timezone: String,
    pub ntp_enabled: bool,
    pub ntp_synchronized: bool,
    pub time_sync_supported: bool,
    pub timezones: Vec<String>,
    pub dns: DnsSnapshot,
    pub ssh: SshSnapshot,
    pub kernel: KernelSnapshot,
    pub swap: SwapSnapshot,
}

pub struct ExecResult {
    pub code: Option<u32>,
    pub stdout: String,
    pub stderr: String,
}

pub struct PreparedChange {
    pub script: String,
    pub timeout: Duration,
    pub op: &'static str,
    pub params: serde_json::Value,
    pub message: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HostPayload {
    hostname: String,
    timezone: String,
    ntp: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DnsPayload {
    servers: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SshPayload {
    port: u16,
    permit_root_login: String,
    password_authentication: bool,
    pubkey_authentication: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct KernelPayload {
    swappiness: u8,
    bbr: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SwapCreatePayload {
    size_mb: u64,
}

fn failed(message: impl Into<String>) -> SshError {
    let mut error = SshError::write_failed(message);
    error.hint = "请检查设置项与服务器状态后重试。".to_string();
    error
}

fn section<'a>(text: &'a str, name: &str) -> &'a str {
    let marker = format!("###{name}###");
    let Some(start) = text.find(&marker) else {
        return "";
    };
    let rest = &text[start + marker.len()..];
    let end = rest.find("###").unwrap_or(rest.len());
    rest[..end].trim()
}

fn line_value<'a>(section: &'a str, key: &str) -> &'a str {
    section
        .lines()
        .find_map(|line| line.trim().strip_prefix(&format!("{key}=")))
        .unwrap_or("")
        .trim()
}

fn yes_no(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

fn parse_u64(value: &str) -> u64 {
    value.trim().parse::<u64>().unwrap_or(0)
}

pub fn validate_hostname(value: &str) -> Result<String, SshError> {
    let value = value.trim();
    if value.is_empty() || value.len() > 63 {
        return Err(SshError::invalid_input("主机名长度需为 1–63 个字符"));
    }
    if value.starts_with('-') || value.ends_with('-') {
        return Err(SshError::invalid_input("主机名不能以 - 开头或结尾"));
    }
    if !value
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || character == '-')
    {
        return Err(SshError::invalid_input(
            "主机名只能包含字母、数字与连字符",
        ));
    }
    Ok(value.to_string())
}

pub fn validate_timezone(value: &str, available: &[String]) -> Result<String, SshError> {
    let value = value.trim();
    if value.is_empty() {
        return Err(SshError::invalid_input("时区不能为空"));
    }
    if value.len() > 64
        || value.starts_with('/')
        || value.ends_with('/')
        || value.contains("..")
        || !value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '/' | '_' | '-' | '+'))
    {
        return Err(SshError::invalid_input("时区名称无效"));
    }
    if !available.is_empty() && !available.iter().any(|item| item == value) {
        return Err(SshError::invalid_input("服务器不支持该时区"));
    }
    Ok(value.to_string())
}

pub fn validate_ip_list(servers: &[String]) -> Result<Vec<String>, SshError> {
    let mut result = Vec::new();
    for raw in servers {
        let value = raw.trim();
        if value.is_empty() {
            continue;
        }
        if !value.parse::<IpAddr>().is_ok() {
            return Err(SshError::invalid_input(format!("DNS 地址无效：{value}")));
        }
        if !result.iter().any(|item| item == value) {
            result.push(value.to_string());
        }
    }
    if result.is_empty() {
        return Err(SshError::invalid_input("至少保留一个 DNS 服务器"));
    }
    if result.len() > 3 {
        return Err(SshError::invalid_input("最多配置 3 个 DNS 服务器"));
    }
    Ok(result)
}

pub fn validate_ssh(
    port: u16,
    permit_root_login: &str,
    password_authentication: bool,
    pubkey_authentication: bool,
) -> Result<(u16, String), SshError> {
    if port == 0 {
        return Err(SshError::invalid_input("SSH 端口需为 1–65535"));
    }
    let permit = permit_root_login.trim().to_ascii_lowercase();
    if !matches!(permit.as_str(), "yes" | "no" | "prohibit-password") {
        return Err(SshError::invalid_input("root 登录策略无效"));
    }
    if !password_authentication && !pubkey_authentication {
        return Err(SshError::invalid_input("密码登录与公钥登录不能同时关闭"));
    }
    Ok((port, permit))
}

pub fn validate_swappiness(value: u8) -> Result<u8, SshError> {
    if value > 100 {
        return Err(SshError::invalid_input("swappiness 需为 0–100"));
    }
    Ok(value)
}

pub fn validate_swap_size(size_mb: u64) -> Result<u64, SshError> {
    if !(256..=65536).contains(&size_mb) {
        return Err(SshError::invalid_input("Swap 大小需为 256–65536 MB"));
    }
    Ok(size_mb)
}

pub async fn run_script(
    handle: &Handle<ClientHandler>,
    script: &str,
    elevation: &Elevation,
    timeout: Duration,
) -> Result<ExecResult, SshError> {
    let remote = elevation.wrap(&format!("LC_ALL=C; {script}"));
    let mut channel = handle
        .channel_open_session()
        .await
        .map_err(|error| failed(format!("打开设置通道失败：{error}")))?;
    channel
        .exec(true, remote.command.clone())
        .await
        .map_err(|error| failed(format!("执行设置脚本失败：{error}")))?;
    if let Some(stdin) = remote.stdin.as_ref() {
        channel
            .data_bytes(stdin.clone())
            .await
            .map_err(|error| failed(format!("发送设置授权失败：{error}")))?;
        channel
            .eof()
            .await
            .map_err(|error| failed(format!("结束设置输入失败：{error}")))?;
    }
    let read = async {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let mut code = None;
        loop {
            match channel.wait().await {
                Some(russh::ChannelMsg::Data { data }) => stdout.extend_from_slice(&data),
                Some(russh::ChannelMsg::ExtendedData { data, .. }) => stderr.extend_from_slice(&data),
                Some(russh::ChannelMsg::ExitStatus { exit_status }) => {
                    code = Some(exit_status);
                    break;
                }
                Some(russh::ChannelMsg::Close | russh::ChannelMsg::Eof) | None => break,
                Some(_) => {}
            }
        }
        let code = session::settle_exit_status(&mut channel, code).await;
        Ok::<(Option<u32>, Vec<u8>, Vec<u8>), SshError>((code, stdout, stderr))
    };
    let (code, stdout, stderr) = match tokio::time::timeout(timeout, read).await {
        Ok(result) => result?,
        Err(_) => return Err(SshError::timeout("系统设置操作超时")),
    };
    Ok(ExecResult {
        code,
        stdout: String::from_utf8_lossy(&stdout).trim().to_string(),
        stderr: String::from_utf8_lossy(&stderr).trim().to_string(),
    })
}

const READ_SCRIPT: &str = r#"echo '###hostname###'
hostname 2>/dev/null || cat /proc/sys/kernel/hostname 2>/dev/null
echo '###os###'
if [ -r /etc/os-release ]; then . /etc/os-release 2>/dev/null; printf '%s\n' "${PRETTY_NAME:-}"; fi
echo '###hostctl###'
command -v timedatectl >/dev/null 2>&1 && echo 1 || echo 0
echo '###timezone###'
if command -v timedatectl >/dev/null 2>&1; then
  timedatectl show -p Timezone --value 2>/dev/null
elif [ -L /etc/localtime ]; then
  readlink -f /etc/localtime 2>/dev/null | sed 's#.*/zoneinfo/##'
elif [ -r /etc/timezone ]; then
  cat /etc/timezone 2>/dev/null
fi
echo '###ntp###'
if command -v timedatectl >/dev/null 2>&1; then
  timedatectl show -p NTP --value 2>/dev/null
  timedatectl show -p NTPSynchronized --value 2>/dev/null
fi
echo '###timezones###'
if command -v timedatectl >/dev/null 2>&1; then timedatectl list-timezones 2>/dev/null | head -n 600; fi
echo '###resolv_meta###'
if [ -L /etc/resolv.conf ]; then echo "link=$(readlink /etc/resolv.conf 2>/dev/null)"; else echo "link="; fi
if [ -f /etc/resolv.conf ]; then echo "file=1"; else echo "file=0"; fi
if [ -r /etc/resolv.conf ]; then echo "readable=1"; else echo "readable=0"; fi
echo '###resolv###'
cat /etc/resolv.conf 2>/dev/null || true
echo '###sshd_bin###'
SSHD=$(command -v sshd 2>/dev/null || true)
if [ -z "$SSHD" ] && [ -x /usr/sbin/sshd ]; then SSHD=/usr/sbin/sshd; fi
echo "$SSHD"
echo '###ssh_include###'
if [ -r /etc/ssh/sshd_config ] && grep -Eq '^[[:space:]]*Include[[:space:]]+/etc/ssh/sshd_config\.d/\*\.conf([[:space:]]|$)' /etc/ssh/sshd_config; then echo 1; else echo 0; fi
echo '###sshd_t###'
if [ -n "$SSHD" ]; then "$SSHD" -T 2>/dev/null | grep -E '^(port|permitrootlogin|passwordauthentication|pubkeyauthentication) ' || true; fi
echo '###swappiness###'
cat /proc/sys/vm/swappiness 2>/dev/null || true
echo '###cc###'
cat /proc/sys/net/ipv4/tcp_congestion_control 2>/dev/null || true
echo '###qdisc###'
cat /proc/sys/net/core/default_qdisc 2>/dev/null || true
echo '###available_cc###'
cat /proc/sys/net/ipv4/tcp_available_congestion_control 2>/dev/null || true
echo '###swaps###'
cat /proc/swaps 2>/dev/null || true
echo '###meminfo###'
grep -E '^(MemTotal|SwapTotal|SwapFree):' /proc/meminfo 2>/dev/null || true
echo '###swapfile###'
if [ -L /swapfile ]; then echo symlink; elif [ -f /swapfile ]; then echo file; else echo missing; fi
stat -c '%s' /swapfile 2>/dev/null || true
echo '###fstab_marker###'
grep -q '^# lightguard:swap$' /etc/fstab 2>/dev/null && echo 1 || echo 0"#;

pub async fn read_overview(state: &AppState, server_id: &str) -> Result<SystemSettingsSnapshot, SshError> {
    let handle = crate::ssh::sftp::client::session_handle(state, server_id).await?;
    let inactive = Elevation::inactive();
    let output = run_script(&handle, READ_SCRIPT, &inactive, Duration::from_secs(20)).await?;
    if output.code != Some(0) {
        return Err(failed(if output.stderr.is_empty() {
            "读取系统设置失败".to_string()
        } else {
            output.stderr
        }));
    }
    Ok(parse_overview(&output.stdout))
}

pub fn parse_overview(text: &str) -> SystemSettingsSnapshot {
    let hostname = section(text, "hostname")
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    let os_name = section(text, "os").trim().to_string();
    let time_sync_supported = section(text, "hostctl").trim() == "1";
    let timezone = section(text, "timezone")
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    let ntp_lines: Vec<&str> = section(text, "ntp").lines().map(str::trim).collect();
    let ntp_enabled = ntp_lines.first().and_then(|value| yes_no(value)).unwrap_or(false);
    let ntp_synchronized = ntp_lines.get(1).and_then(|value| yes_no(value)).unwrap_or(false);
    let timezones: Vec<String> = section(text, "timezones")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect();

    let resolv_meta = section(text, "resolv_meta");
    let link = line_value(resolv_meta, "link");
    let file_exists = line_value(resolv_meta, "file") == "1";
    let readable = line_value(resolv_meta, "readable") == "1";
    let raw_resolv = section(text, "resolv");
    let raw_lines: Vec<String> = raw_resolv.lines().map(str::to_string).collect();
    let lower = raw_resolv.to_ascii_lowercase();
    let header_managed = lower.contains("generated by networkmanager")
        || lower.contains("managed by systemd-resolved")
        || lower.contains("generated by resolvconf");
    let managed = !link.is_empty() || header_managed;
    let servers: Vec<String> = raw_resolv
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            let mut parts = trimmed.split_whitespace();
            match (parts.next(), parts.next()) {
                (Some("nameserver"), Some(address)) => Some(address.to_string()),
                _ => None,
            }
        })
        .collect();
    let mut dns_reason = String::new();
    let editable = if !file_exists {
        dns_reason = "服务器不存在 /etc/resolv.conf".to_string();
        false
    } else if !readable {
        dns_reason = "当前账号无法读取 /etc/resolv.conf".to_string();
        false
    } else if managed {
        dns_reason = if !link.is_empty() {
            format!("/etc/resolv.conf 由系统服务接管（符号链接 -> {link}）")
        } else {
            "/etc/resolv.conf 由系统网络服务生成，无法直接修改".to_string()
        };
        false
    } else {
        true
    };

    let ssh_bin = section(text, "sshd_bin").trim().to_string();
    let include_ok = section(text, "ssh_include").trim() == "1";
    let ssh_t = section(text, "sshd_t");
    let mut ssh_port = 22u16;
    let mut permit_root = String::new();
    let mut password = None;
    let mut pubkey = None;
    for line in ssh_t.lines() {
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else { continue };
        let Some(value) = parts.next() else { continue };
        match key {
            "port" => {
                if let Ok(port) = value.parse::<u16>() {
                    ssh_port = port;
                }
            }
            "permitrootlogin" => permit_root = value.to_string(),
            "passwordauthentication" => password = yes_no(value),
            "pubkeyauthentication" => pubkey = yes_no(value),
            _ => {}
        }
    }
    let ssh_reason = if ssh_bin.is_empty() {
        "未找到 sshd 服务端命令".to_string()
    } else if ssh_t.is_empty() {
        "无法读取 sshd 生效配置".to_string()
    } else if !include_ok {
        "sshd_config 未包含 sshd_config.d/*.conf，无法安全写入独立配置".to_string()
    } else {
        String::new()
    };
    let ssh_editable = ssh_reason.is_empty() && password.is_some() && pubkey.is_some() && !permit_root.is_empty();
    let ssh = SshSnapshot {
        editable: ssh_editable,
        reason: if ssh_editable { String::new() } else if ssh_reason.is_empty() { "无法解析 SSH 配置".to_string() } else { ssh_reason },
        port: ssh_port,
        permit_root_login: if permit_root.is_empty() { "prohibit-password".to_string() } else { permit_root },
        password_authentication: password.unwrap_or(true),
        pubkey_authentication: pubkey.unwrap_or(true),
    };

    let swappiness = parse_u64(section(text, "swappiness")).min(100) as u8;
    let cc = section(text, "cc").trim().to_string();
    let qdisc = section(text, "qdisc").trim().to_string();
    let available_cc = section(text, "available_cc");
    let bbr_supported = available_cc
        .split_whitespace()
        .any(|item| item == "bbr");
    let kernel = KernelSnapshot {
        swappiness,
        bbr_enabled: cc == "bbr",
        bbr_supported,
        congestion_control: cc,
        default_qdisc: qdisc,
    };

    let mut swaps = Vec::new();
    for line in section(text, "swaps").lines().skip(1) {
        let columns: Vec<&str> = line.split_whitespace().collect();
        if columns.len() < 3 {
            continue;
        }
        let size_mb = parse_u64(columns.get(2).copied().unwrap_or("")) / 1024;
        let used_mb = parse_u64(columns.get(3).copied().unwrap_or("")) / 1024;
        let priority = columns.get(4).and_then(|value| value.parse::<i32>().ok()).unwrap_or(0);
        swaps.push(SwapEntry {
            path: columns[0].to_string(),
            kind: columns[1].to_string(),
            size_mb,
            used_mb,
            priority,
        });
    }
    let mut total_mb = 0;
    let mut free_mb = 0;
    for line in section(text, "meminfo").lines() {
        let mut parts = line.split_whitespace();
        match (parts.next(), parts.next()) {
            (Some("SwapTotal:"), Some(value)) => total_mb = parse_u64(value) / 1024,
            (Some("SwapFree:"), Some(value)) => free_mb = parse_u64(value) / 1024,
            _ => {}
        }
    }
    let swapfile_lines: Vec<&str> = section(text, "swapfile").lines().map(str::trim).collect();
    let managed_exists = swapfile_lines.first().copied() == Some("file");
    let managed_size_mb = if managed_exists {
        swapfile_lines
            .get(1)
            .and_then(|value| value.parse::<u64>().ok())
            .map(|bytes| (bytes / (1024 * 1024)).max(1))
    } else {
        None
    };
    let managed_active = swaps.iter().any(|item| item.path == "/swapfile");
    let managed_in_fstab = section(text, "fstab_marker").trim() == "1";

    SystemSettingsSnapshot {
        hostname,
        os_name,
        timezone,
        ntp_enabled,
        ntp_synchronized,
        time_sync_supported,
        timezones,
        dns: DnsSnapshot {
            servers,
            managed,
            editable,
            reason: dns_reason,
            raw_lines,
        },
        ssh,
        kernel,
        swap: SwapSnapshot {
            swaps,
            total_mb,
            free_mb,
            managed_exists,
            managed_active,
            managed_size_mb,
            managed_in_fstab,
        },
    }
}

fn encode(text: &str) -> String {
    BASE64.encode(text.as_bytes())
}

fn replace_nameservers(snapshot: &DnsSnapshot, servers: &[String]) -> String {
    let mut lines: Vec<String> = servers
        .iter()
        .map(|server| format!("nameserver {server}"))
        .collect();
    for line in &snapshot.raw_lines {
        let trimmed = line.trim();
        if trimmed.starts_with("nameserver ") || trimmed == "nameserver" {
            continue;
        }
        lines.push(line.clone());
    }
    let mut content = lines.join("\n");
    if !content.ends_with('\n') {
        content.push('\n');
    }
    content
}

pub fn prepare(
    kind: &str,
    payload: &serde_json::Value,
    snapshot: &SystemSettingsSnapshot,
) -> Result<PreparedChange, SshError> {
    match kind {
        "host" => {
            let input: HostPayload = serde_json::from_value(payload.clone())
                .map_err(|error| SshError::invalid_input(format!("参数格式错误：{error}")))?;
            let hostname = validate_hostname(&input.hostname)?;
            if !snapshot.time_sync_supported {
                return Err(SshError::invalid_input("服务器未安装 timedatectl，暂不支持修改时区与 NTP"));
            }
            let timezone = validate_timezone(&input.timezone, &snapshot.timezones)?;
            if hostname == snapshot.hostname
                && timezone == snapshot.timezone
                && input.ntp == snapshot.ntp_enabled
            {
                return Err(SshError::invalid_input("设置没有变化"));
            }
            let q_host = shell_quote(&hostname);
            let q_tz = shell_quote(&timezone);
            let ntp_yes = if input.ntp { "yes" } else { "no" };
            let script = format!(
                r#"set -eu
OLD_HOST=$(hostname 2>/dev/null || cat /proc/sys/kernel/hostname)
OLD_TZ=$(timedatectl show -p Timezone --value 2>/dev/null || true)
OLD_NTP=$(timedatectl show -p NTP --value 2>/dev/null || true)
restore() {{
  if [ "$OLD_HOST" != {q_host} ]; then hostnamectl set-hostname "$OLD_HOST" >/dev/null 2>&1 || true; fi
  if [ -n "$OLD_TZ" ]; then timedatectl set-timezone "$OLD_TZ" >/dev/null 2>&1 || true; fi
  if [ -n "$OLD_NTP" ]; then timedatectl set-ntp "$OLD_NTP" >/dev/null 2>&1 || true; fi
}}
if [ "$OLD_HOST" != {q_host} ]; then hostnamectl set-hostname {q_host} || {{ restore; exit 2; }}; fi
if [ "$OLD_TZ" != {q_tz} ]; then timedatectl set-timezone {q_tz} || {{ restore; exit 3; }}; fi
if [ "$OLD_NTP" != "{ntp_yes}" ]; then timedatectl set-ntp {ntp_yes} || {{ restore; exit 4; }}; fi
NEW_HOST=$(hostname 2>/dev/null || cat /proc/sys/kernel/hostname)
NEW_TZ=$(timedatectl show -p Timezone --value 2>/dev/null || true)
NEW_NTP=$(timedatectl show -p NTP --value 2>/dev/null || true)
if [ "$NEW_HOST" != {q_host} ] || [ "$NEW_TZ" != {q_tz} ] || [ "$NEW_NTP" != "{ntp_yes}" ]; then
  restore; echo '设置写入后校验不一致，已回滚' >&2; exit 5
fi"#
            );
            Ok(PreparedChange {
                script,
                timeout: Duration::from_secs(45),
                op: "system.host.update",
                params: serde_json::json!({
                    "before": { "hostname": snapshot.hostname, "timezone": snapshot.timezone, "ntp": snapshot.ntp_enabled },
                    "after": { "hostname": hostname, "timezone": timezone, "ntp": input.ntp },
                }),
                message: "主机名、时区与时间同步设置已更新".to_string(),
            })
        }
        "dns" => {
            let input: DnsPayload = serde_json::from_value(payload.clone())
                .map_err(|error| SshError::invalid_input(format!("参数格式错误：{error}")))?;
            let servers = validate_ip_list(&input.servers)?;
            if !snapshot.dns.editable {
                return Err(SshError::invalid_input(if snapshot.dns.reason.is_empty() {
                    "当前环境无法修改 /etc/resolv.conf".to_string()
                } else {
                    snapshot.dns.reason.clone()
                }));
            }
            if snapshot.dns.servers == servers {
                return Err(SshError::invalid_input("DNS 设置没有变化"));
            }
            let content = replace_nameservers(&snapshot.dns, &servers);
            let encoded = encode(&content);
            let first = shell_quote(&servers[0]);
            let script = format!(
                r#"set -eu
FILE=/etc/resolv.conf
TMP=$(mktemp)
BAK=$(mktemp)
trap 'rm -f "$TMP" "$BAK"' EXIT
cp -p "$FILE" "$BAK" || exit 2
printf '%s' '{encoded}' | base64 -d > "$TMP" || exit 2
cat "$TMP" > "$FILE" || {{ cp -p "$BAK" "$FILE"; exit 3; }}
if ! grep -Eq '^nameserver[[:space:]]+{first}$' "$FILE"; then cp -p "$BAK" "$FILE"; echo 'DNS 写入校验失败，已恢复' >&2; exit 4; fi"#
            );
            Ok(PreparedChange {
                script,
                timeout: Duration::from_secs(30),
                op: "system.dns.update",
                params: serde_json::json!({
                    "before": { "servers": snapshot.dns.servers },
                    "after": { "servers": servers },
                }),
                message: "DNS 服务器设置已更新".to_string(),
            })
        }
        "ssh" => {
            let input: SshPayload = serde_json::from_value(payload.clone())
                .map_err(|error| SshError::invalid_input(format!("参数格式错误：{error}")))?;
            let (port, permit) = validate_ssh(
                input.port,
                &input.permit_root_login,
                input.password_authentication,
                input.pubkey_authentication,
            )?;
            if !snapshot.ssh.editable {
                return Err(SshError::invalid_input(if snapshot.ssh.reason.is_empty() {
                    "当前环境无法修改 SSH 配置".to_string()
                } else {
                    snapshot.ssh.reason.clone()
                }));
            }
            if port == snapshot.ssh.port
                && permit == snapshot.ssh.permit_root_login.to_ascii_lowercase()
                && input.password_authentication == snapshot.ssh.password_authentication
                && input.pubkey_authentication == snapshot.ssh.pubkey_authentication
            {
                return Err(SshError::invalid_input("SSH 设置没有变化"));
            }
            let yes_no = |value: bool| if value { "yes" } else { "no" };
            let content = format!(
                "# Managed by LightGuard\nPort {port}\nPermitRootLogin {permit}\nPasswordAuthentication {}\nPubkeyAuthentication {}\n",
                yes_no(input.password_authentication),
                yes_no(input.pubkey_authentication)
            );
            let encoded = encode(&content);
            let password = yes_no(input.password_authentication);
            let pubkey = yes_no(input.pubkey_authentication);
            let permit_check = if permit == "prohibit-password" {
                "grep -Eqi '^permitrootlogin (prohibit-password|without-password)$'".to_string()
            } else {
                format!("grep -Eqi '^permitrootlogin {permit}$'")
            };
            let script = format!(
                r#"set -eu
FILE=/etc/ssh/sshd_config.d/99-lightguard.conf
DIR=/etc/ssh/sshd_config.d
mkdir -p "$DIR" || exit 2
BAK=$(mktemp)
ERR=$(mktemp)
HAD=0
if [ -f "$FILE" ]; then cp -p "$FILE" "$BAK" || exit 2; HAD=1; fi
cleanup() {{ rm -f "$BAK" "$ERR"; }}
restore() {{
  if [ "$HAD" = 1 ]; then cp -p "$BAK" "$FILE" 2>/dev/null || true; else rm -f "$FILE" 2>/dev/null || true; fi
}}
reload_ssh() {{
  if command -v systemctl >/dev/null 2>&1; then
    systemctl reload sshd 2>/dev/null || systemctl reload ssh 2>/dev/null
  else
    service sshd reload 2>/dev/null || service ssh reload 2>/dev/null
  fi
}}
trap cleanup EXIT
printf '%s' '{encoded}' | base64 -d > "$FILE" || {{ restore; echo '写入 SSH 配置失败' >&2; exit 2; }}
chmod 644 "$FILE" || {{ restore; echo '设置 SSH 配置权限失败' >&2; exit 2; }}
if ! sshd -t 2>"$ERR"; then restore; cat "$ERR" >&2; exit 3; fi
CHECK=$(sshd -T 2>/dev/null || true)
PORTS=$(printf '%s\n' "$CHECK" | awk '$1=="port"{{print $2}}' | sort -u | tr '\n' ' ')
if [ "$PORTS" != "{port} " ]; then restore; echo 'SSH 端口未生效：配置中可能存在其他 Port 指令' >&2; exit 4; fi
printf '%s\n' "$CHECK" | grep -Eqi '^passwordauthentication {password}$' || {{ restore; echo 'SSH 密码登录策略未生效' >&2; exit 4; }}
printf '%s\n' "$CHECK" | grep -Eqi '^pubkeyauthentication {pubkey}$' || {{ restore; echo 'SSH 公钥登录策略未生效' >&2; exit 4; }}
printf '%s\n' "$CHECK" | {permit_check} >/dev/null || {{ restore; echo 'SSH root 登录策略未生效' >&2; exit 4; }}
if ! reload_ssh >/dev/null 2>&1; then restore; reload_ssh >/dev/null 2>&1 || true; echo 'SSH 服务重载失败，已恢复原配置' >&2; exit 5; fi
rm -f "$BAK" "$ERR""#
            );
            let port_changed = port != snapshot.ssh.port;
            Ok(PreparedChange {
                script,
                timeout: Duration::from_secs(60),
                op: "system.ssh.update",
                params: serde_json::json!({
                    "before": {
                        "port": snapshot.ssh.port,
                        "permitRootLogin": snapshot.ssh.permit_root_login,
                        "passwordAuthentication": snapshot.ssh.password_authentication,
                        "pubkeyAuthentication": snapshot.ssh.pubkey_authentication,
                    },
                    "after": {
                        "port": port,
                        "permitRootLogin": permit,
                        "passwordAuthentication": input.password_authentication,
                        "pubkeyAuthentication": input.pubkey_authentication,
                    },
                }),
                message: if port_changed {
                    "SSH 登录策略已更新；若修改了端口，请确认防火墙/安全组已放行新端口".to_string()
                } else {
                    "SSH 登录策略已更新".to_string()
                },
            })
        }
        "kernel" => {
            let input: KernelPayload = serde_json::from_value(payload.clone())
                .map_err(|error| SshError::invalid_input(format!("参数格式错误：{error}")))?;
            let swappiness = validate_swappiness(input.swappiness)?;
            if input.bbr && !snapshot.kernel.bbr_supported {
                return Err(SshError::invalid_input("当前内核不支持 BBR 拥塞控制"));
            }
            if swappiness == snapshot.kernel.swappiness && input.bbr == snapshot.kernel.bbr_enabled {
                return Err(SshError::invalid_input("内核参数没有变化"));
            }
            let mut lines = vec!["# Managed by LightGuard".to_string(), format!("vm.swappiness = {swappiness}")];
            let reset_bbr = !input.bbr && snapshot.kernel.bbr_enabled;
            if input.bbr {
                lines.push("net.core.default_qdisc = fq".to_string());
                lines.push("net.ipv4.tcp_congestion_control = bbr".to_string());
            } else if reset_bbr {
                lines.push("net.core.default_qdisc = fq_codel".to_string());
                lines.push("net.ipv4.tcp_congestion_control = cubic".to_string());
            }
            let content = format!("{}\n", lines.join("\n"));
            let encoded = encode(&content);
            let bbr_check = if input.bbr {
                "if [ \"$(cat /proc/sys/net/ipv4/tcp_congestion_control)\" != \"bbr\" ] || [ \"$(cat /proc/sys/net/core/default_qdisc)\" != \"fq\" ]; then restore; echo 'BBR 参数未生效，已回滚' >&2; exit 5; fi"
            } else if reset_bbr {
                "if [ \"$(cat /proc/sys/net/ipv4/tcp_congestion_control)\" != \"cubic\" ]; then restore; echo 'BBR 关闭未生效，已回滚' >&2; exit 5; fi"
            } else {
                ""
            };
            let load_bbr = if input.bbr { "modprobe tcp_bbr 2>/dev/null || true\n" } else { "" };
            let script = format!(
                r#"set -eu
FILE=/etc/sysctl.d/99-lightguard.conf
BAK=$(mktemp)
HAD=0
if [ -f "$FILE" ]; then cp -p "$FILE" "$BAK" || exit 2; HAD=1; fi
OLD_SW=$(cat /proc/sys/vm/swappiness 2>/dev/null || true)
OLD_CC=$(cat /proc/sys/net/ipv4/tcp_congestion_control 2>/dev/null || true)
OLD_QD=$(cat /proc/sys/net/core/default_qdisc 2>/dev/null || true)
restore() {{
  if [ "$HAD" = 1 ]; then cp -p "$BAK" "$FILE" 2>/dev/null || true; else rm -f "$FILE" 2>/dev/null || true; fi
  [ -n "$OLD_SW" ] && sysctl -w vm.swappiness="$OLD_SW" >/dev/null 2>&1 || true
  [ -n "$OLD_CC" ] && sysctl -w net.ipv4.tcp_congestion_control="$OLD_CC" >/dev/null 2>&1 || true
  [ -n "$OLD_QD" ] && sysctl -w net.core.default_qdisc="$OLD_QD" >/dev/null 2>&1 || true
}}
cleanup() {{ rm -f "$BAK"; }}
trap cleanup EXIT
{load_bbr}printf '%s' '{encoded}' | base64 -d > "$FILE" || {{ restore; exit 2; }}
chmod 644 "$FILE" || {{ restore; exit 2; }}
if ! sysctl -p "$FILE" >/dev/null 2>&1; then restore; echo '应用内核参数失败，已回滚' >&2; exit 3; fi
if [ "$(cat /proc/sys/vm/swappiness)" != "{swappiness}" ]; then restore; echo 'swappiness 未生效，已回滚' >&2; exit 4; fi
{bbr_check}
rm -f "$BAK""#
            );
            Ok(PreparedChange {
                script,
                timeout: Duration::from_secs(45),
                op: "system.kernel.update",
                params: serde_json::json!({
                    "before": { "swappiness": snapshot.kernel.swappiness, "bbr": snapshot.kernel.bbr_enabled },
                    "after": { "swappiness": swappiness, "bbr": input.bbr },
                }),
                message: "内核参数已更新".to_string(),
            })
        }
        "swap.create" => {
            let input: SwapCreatePayload = serde_json::from_value(payload.clone())
                .map_err(|error| SshError::invalid_input(format!("参数格式错误：{error}")))?;
            let size_mb = validate_swap_size(input.size_mb)?;
            if snapshot.swap.managed_exists {
                return Err(SshError::invalid_input("服务器已存在 /swapfile，请先移除或手动处理"));
            }
            if snapshot.swap.managed_in_fstab {
                return Err(SshError::invalid_input("fstab 中已存在 LightGuard 的 swap 记录，请先清理"));
            }
            let script = format!(
                r#"set -eu
FILE=/swapfile
FSTAB=/etc/fstab
if [ -L "$FILE" ]; then echo '/swapfile 是符号链接，拒绝操作' >&2; exit 2; fi
if [ -e "$FILE" ]; then echo '/swapfile 已存在，拒绝覆盖' >&2; exit 2; fi
if grep -Eq '^[[:space:]]*/swapfile[[:space:]]' "$FSTAB" 2>/dev/null; then echo 'fstab 中已存在 /swapfile 记录' >&2; exit 2; fi
if ! fallocate -l {size_mb}M "$FILE" 2>/dev/null; then dd if=/dev/zero of="$FILE" bs=1M count={size_mb} status=none || {{ rm -f "$FILE"; exit 3; }}; fi
chmod 600 "$FILE" || {{ rm -f "$FILE"; exit 3; }}
if ! mkswap "$FILE" >/dev/null 2>&1; then rm -f "$FILE"; echo 'mkswap 失败' >&2; exit 4; fi
if ! swapon "$FILE" 2>/dev/null; then rm -f "$FILE"; echo '启用 swap 失败' >&2; exit 5; fi
FBAK=$(mktemp)
cp -p "$FSTAB" "$FBAK" || {{ swapoff "$FILE" 2>/dev/null || true; rm -f "$FILE"; exit 6; }}
if ! printf '\n# lightguard:swap\n/swapfile none swap sw 0 0\n' >> "$FSTAB"; then cp -p "$FBAK" "$FSTAB" 2>/dev/null || true; rm -f "$FBAK"; swapoff "$FILE" 2>/dev/null || true; rm -f "$FILE"; echo '写入 fstab 失败，已清理' >&2; exit 6; fi
rm -f "$FBAK"
if ! swapon --show=NAME --noheadings 2>/dev/null | grep -qx "$FILE"; then swapoff "$FILE" 2>/dev/null || true; rm -f "$FILE"; echo 'Swap 校验失败，已清理' >&2; exit 7; fi"#
            );
            Ok(PreparedChange {
                script,
                timeout: Duration::from_secs(300),
                op: "system.swap.create",
                params: serde_json::json!({
                    "path": "/swapfile",
                    "sizeMb": size_mb,
                    "before": { "totalMb": snapshot.swap.total_mb, "freeMb": snapshot.swap.free_mb },
                }),
                message: format!("已创建 {size_mb} MB Swap 文件"),
            })
        }
        "swap.remove" => {
            if !snapshot.swap.managed_in_fstab || !snapshot.swap.managed_exists {
                return Err(SshError::invalid_input("没有由 LightGuard 管理的 /swapfile"));
            }
            let script = r#"set -eu
FILE=/swapfile
FSTAB=/etc/fstab
if [ -L "$FILE" ]; then echo '/swapfile 是符号链接，拒绝删除' >&2; exit 2; fi
if [ ! -f "$FILE" ]; then echo '/swapfile 不存在' >&2; exit 2; fi
if swapon --show=NAME --noheadings 2>/dev/null | grep -qx "$FILE"; then
  swapoff "$FILE" || { echo '无法关闭 /swapfile，可能内存不足' >&2; exit 3; }
fi
TMP=$(mktemp)
BAK=$(mktemp)
trap 'rm -f "$TMP" "$BAK"' EXIT
cp -p "$FSTAB" "$BAK" || exit 4
awk '/^# lightguard:swap$/{next} /^\/swapfile[[:space:]]/{next} {print}' "$FSTAB" > "$TMP" || exit 4
cat "$TMP" > "$FSTAB" || { cp -p "$BAK" "$FSTAB" 2>/dev/null || true; exit 4; }
rm -f "$FILE" || exit 5"#;
            Ok(PreparedChange {
                script: script.to_string(),
                timeout: Duration::from_secs(90),
                op: "system.swap.remove",
                params: serde_json::json!({
                    "path": "/swapfile",
                    "before": { "sizeMb": snapshot.swap.managed_size_mb, "active": snapshot.swap.managed_active },
                }),
                message: "已移除 /swapfile 与对应 fstab 记录".to_string(),
            })
        }
        _ => Err(SshError::invalid_input("不支持的设置类别")),
    }
}

pub fn failure_message(result: &ExecResult, action: &str) -> String {
    let detail = if !result.stderr.is_empty() {
        result.stderr.lines().last().unwrap_or("").trim().to_string()
    } else if !result.stdout.is_empty() {
        result.stdout.lines().last().unwrap_or("").trim().to_string()
    } else if let Some(code) = result.code {
        format!("退出码 {code}")
    } else {
        String::new()
    };
    if detail.is_empty() {
        format!("{action}失败")
    } else {
        detail.chars().take(240).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot() -> SystemSettingsSnapshot {
        SystemSettingsSnapshot {
            hostname: "old-host".to_string(),
            os_name: "Debian 12".to_string(),
            timezone: "UTC".to_string(),
            ntp_enabled: true,
            ntp_synchronized: true,
            time_sync_supported: true,
            timezones: vec!["UTC".to_string(), "Asia/Shanghai".to_string()],
            dns: DnsSnapshot {
                servers: vec!["1.1.1.1".to_string()],
                editable: true,
                raw_lines: vec!["nameserver 1.1.1.1".to_string(), "search example.com".to_string()],
                ..Default::default()
            },
            ssh: SshSnapshot {
                editable: true,
                port: 22,
                permit_root_login: "prohibit-password".to_string(),
                password_authentication: true,
                pubkey_authentication: true,
                ..Default::default()
            },
            kernel: KernelSnapshot {
                swappiness: 60,
                bbr_enabled: false,
                bbr_supported: true,
                congestion_control: "cubic".to_string(),
                default_qdisc: "fq_codel".to_string(),
            },
            swap: SwapSnapshot {
                managed_in_fstab: true,
                managed_exists: true,
                managed_size_mb: Some(1024),
                ..Default::default()
            },
        }
    }

    #[test]
    fn validates_hostname_timezone_and_dns() {
        assert!(validate_hostname("web-01").is_ok());
        assert!(validate_hostname("bad name").is_err());
        assert!(validate_hostname("-bad").is_err());
        assert_eq!(
            validate_timezone("Asia/Shanghai", &["UTC".to_string(), "Asia/Shanghai".to_string()]).unwrap(),
            "Asia/Shanghai"
        );
        assert!(validate_timezone("../etc", &[]).is_err());
        assert!(validate_timezone("Not/AZone", &["UTC".to_string()]).is_err());
        assert_eq!(
            validate_ip_list(&["1.1.1.1".to_string(), " 1.1.1.1 ".to_string(), "8.8.8.8".to_string()]).unwrap(),
            vec!["1.1.1.1", "8.8.8.8"]
        );
        assert!(validate_ip_list(&[]).is_err());
        assert!(validate_ip_list(&["not-an-ip".to_string()]).is_err());
        assert!(validate_ip_list(&["1.1.1.1".to_string(), "2.2.2.2".to_string(), "3.3.3.3".to_string(), "4.4.4.4".to_string()]).is_err());
    }

    #[test]
    fn validates_ssh_and_kernel_and_swap() {
        assert!(validate_ssh(2222, "no", false, true).is_ok());
        assert!(validate_ssh(0, "no", true, true).is_err());
        assert!(validate_ssh(22, "bad", true, true).is_err());
        assert!(validate_ssh(22, "no", false, false).is_err());
        assert!(validate_swappiness(100).is_ok());
        assert!(validate_swappiness(101).is_err());
        assert!(validate_swap_size(256).is_ok());
        assert!(validate_swap_size(128).is_err());
        assert!(validate_swap_size(70000).is_err());
    }

    #[test]
    fn parses_overview_sections() {
        let text = "###hostname###\nweb-01\n###os###\nDebian 12\n###hostctl###\n1\n###timezone###\nAsia/Shanghai\n###ntp###\nyes\nno\n###timezones###\nUTC\nAsia/Shanghai\n###resolv_meta###\nlink=\nfile=1\nreadable=1\n###resolv###\nnameserver 1.1.1.1\nsearch example.com\n###sshd_bin###\n/usr/sbin/sshd\n###ssh_include###\n1\n###sshd_t###\nport 22\npermitrootlogin prohibit-password\npasswordauthentication yes\npubkeyauthentication yes\n###swappiness###\n60\n###cc###\ncubic\n###qdisc###\nfq_codel\n###available_cc###\ncubic reno bbr\n###swaps###\nFilename Type Size Used Priority\n/swapfile file 1048576 0 -2\n###meminfo###\nSwapTotal: 2097152 kB\nSwapFree: 2097152 kB\n###swapfile###\nfile\n1073741824\n###fstab_marker###\n1";
        let parsed = parse_overview(text);
        assert_eq!(parsed.hostname, "web-01");
        assert_eq!(parsed.timezone, "Asia/Shanghai");
        assert!(parsed.ntp_enabled);
        assert!(!parsed.ntp_synchronized);
        assert!(parsed.dns.editable);
        assert_eq!(parsed.dns.servers, vec!["1.1.1.1"]);
        assert!(parsed.ssh.editable);
        assert_eq!(parsed.ssh.port, 22);
        assert_eq!(parsed.ssh.permit_root_login, "prohibit-password");
        assert_eq!(parsed.kernel.swappiness, 60);
        assert!(parsed.kernel.bbr_supported);
        assert_eq!(parsed.swap.swaps.len(), 1);
        assert_eq!(parsed.swap.swaps[0].size_mb, 1024);
        assert_eq!(parsed.swap.total_mb, 2048);
        assert!(parsed.swap.managed_exists);
        assert!(parsed.swap.managed_active);
        assert!(parsed.swap.managed_in_fstab);
    }

    #[test]
    fn marks_managed_resolv_and_missing_ssh_included_as_readonly() {
        let text = "###hostname###\nweb-01\n###os###\nDebian 12\n###hostctl###\n1\n###timezone###\nUTC\n###resolv_meta###\nlink=/run/systemd/resolve/stub-resolv.conf\nfile=1\nreadable=1\n###resolv###\n# Generated by NetworkManager\nnameserver 127.0.0.53\n###sshd_bin###\n/usr/sbin/sshd\n###ssh_include###\n0\n###sshd_t###\nport 22\npermitrootlogin no\npasswordauthentication no\npubkeyauthentication yes\n###swappiness###\n10\n###cc###\ncubic\n###qdisc###\nfq_codel\n###available_cc###\ncubic\n###swaps###\nFilename Type Size Used Priority\n###meminfo###\nSwapTotal: 0 kB\nSwapFree: 0 kB\n###swapfile###\nmissing\n###fstab_marker###\n0";
        let parsed = parse_overview(text);
        assert!(parsed.dns.managed);
        assert!(!parsed.dns.editable);
        assert!(!parsed.ssh.editable);
        assert!(parsed.ssh.reason.contains("sshd_config.d"));
        assert!(!parsed.kernel.bbr_supported);
    }

    #[test]
    fn prepares_scripts_and_rejects_unchanged_or_unsafe_inputs() {
        let snap = snapshot();
        let host = prepare(
            "host",
            &serde_json::json!({ "hostname": "web-02", "timezone": "Asia/Shanghai", "ntp": false }),
            &snap,
        )
        .unwrap();
        assert!(host.script.contains("hostnamectl set-hostname 'web-02'"));
        assert!(host.script.contains("timedatectl set-timezone 'Asia/Shanghai'"));
        assert!(prepare(
            "host",
            &serde_json::json!({ "hostname": "old-host", "timezone": "UTC", "ntp": true }),
            &snap
        )
        .is_err());
        assert!(prepare(
            "host",
            &serde_json::json!({ "hostname": "bad host", "timezone": "UTC", "ntp": true }),
            &snap
        )
        .is_err());

        let dns = prepare("dns", &serde_json::json!({ "servers": ["8.8.8.8", "1.1.1.1"] }), &snap).unwrap();
        let rendered = replace_nameservers(&snap.dns, &["8.8.8.8".to_string(), "1.1.1.1".to_string()]);
        assert!(rendered.contains("nameserver 8.8.8.8"));
        assert!(rendered.contains("search example.com"));
        assert!(dns.script.contains("base64 -d"));
        assert!(dns.params["after"]["servers"][0] == "8.8.8.8");

        let ssh = prepare(
            "ssh",
            &serde_json::json!({
                "port": 2222,
                "permitRootLogin": "no",
                "passwordAuthentication": false,
                "pubkeyAuthentication": true
            }),
            &snap,
        )
        .unwrap();
        assert!(ssh.script.contains("base64 -d > \"$FILE\""));
        assert!(ssh.script.contains("sshd -t"));
        assert!(ssh.params["after"]["port"] == 2222);
        assert!(ssh.message.contains("防火墙"));

        let kernel = prepare(
            "kernel",
            &serde_json::json!({ "swappiness": 10, "bbr": true }),
            &snap,
        )
        .unwrap();
        assert!(kernel.script.contains("tcp_congestion_control"));
        assert!(kernel.script.contains("bbr"));

        let remove = prepare("swap.remove", &serde_json::json!({}), &snap).unwrap();
        assert!(remove.script.contains("swapoff"));
        assert!(remove.script.contains("lightguard:swap"));
    }
}

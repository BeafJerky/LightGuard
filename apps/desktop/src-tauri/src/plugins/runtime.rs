use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::oneshot;

use super::manifest::PluginManifest;
use super::package::read_manifest_from_zip;
use super::service::{validate_plugin_id, PluginInfo, PluginService};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const RPC_TIMEOUT: Duration = Duration::from_secs(20);

struct PendingRequest {
    sender: oneshot::Sender<Result<Value, String>>,
    instance_id: String,
}

struct PluginInstance {
    id: String,
    plugin_id: String,
    server_id: String,
    app: AppHandle,
    capabilities: HashSet<String>,
    stdin: tokio::sync::Mutex<ChildStdin>,
    child: tokio::sync::Mutex<Option<Child>>,
    context: Mutex<Value>,
    job: Mutex<Option<JobGuard>>,
}

impl PluginInstance {
    async fn send(&self, value: Value) -> Result<(), String> {
        let mut stdin = self.stdin.lock().await;
        let mut line = serde_json::to_string(&value)
            .map_err(|error| format!("序列化插件消息失败：{error}"))?;
        line.push('\n');
        stdin
            .write_all(line.as_bytes())
            .await
            .map_err(|error| format!("写入插件进程失败：{error}"))?;
        stdin
            .flush()
            .await
            .map_err(|error| format!("刷新插件进程失败：{error}"))
    }

    async fn kill(&self) {
        let child = self.child.lock().await.take();
        if let Some(mut child) = child {
            let _ = child.start_kill();
            let _ = child.wait().await;
        }
        if let Ok(mut job) = self.job.lock() {
            job.take();
        }
    }
}

#[cfg(windows)]
struct JobGuard(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
unsafe impl Send for JobGuard {}

#[cfg(windows)]
impl Drop for JobGuard {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

#[cfg(not(windows))]
struct JobGuard;

#[cfg(windows)]
fn assign_job(pid: u32) -> Option<JobGuard> {
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
    };
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return None;
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let configured = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const _,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        if configured == 0 {
            windows_sys::Win32::Foundation::CloseHandle(job);
            return None;
        }
        let process = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
        if process.is_null() {
            windows_sys::Win32::Foundation::CloseHandle(job);
            return None;
        }
        let assigned = AssignProcessToJobObject(job, process);
        windows_sys::Win32::Foundation::CloseHandle(process);
        if assigned == 0 {
            windows_sys::Win32::Foundation::CloseHandle(job);
            return None;
        }
        Some(JobGuard(job))
    }
}

#[cfg(not(windows))]
fn assign_job(_pid: u32) -> Option<JobGuard> {
    None
}

pub struct PluginRuntime {
    service: Arc<PluginService>,
    instances: Mutex<HashMap<String, Arc<PluginInstance>>>,
    pending: Mutex<HashMap<String, PendingRequest>>,
    storage_lock: Mutex<()>,
    seq: AtomicU64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginThemeInput {
    pub vars: Value,
    pub mode: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginWindowOpenInput {
    pub instance_id: String,
    pub plugin_id: String,
    pub server_id: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default)]
    pub masks: Vec<[f64; 4]>,
    pub visible: bool,
    pub theme: PluginThemeInput,
    pub context: Value,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginWindowSyncInput {
    pub instance_id: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default)]
    pub masks: Vec<[f64; 4]>,
    pub visible: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginWindowThemeInput {
    pub instance_id: String,
    pub vars: Value,
    pub mode: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginWindowContextInput {
    pub instance_id: String,
    pub context: Value,
}

impl PluginRuntime {
    pub fn new(service: Arc<PluginService>) -> Arc<Self> {
        Arc::new(Self {
            service,
            instances: Mutex::new(HashMap::new()),
            pending: Mutex::new(HashMap::new()),
            storage_lock: Mutex::new(()),
            seq: AtomicU64::new(1),
        })
    }

    pub fn service(&self) -> &Arc<PluginService> {
        &self.service
    }

    fn next_id(&self) -> u64 {
        self.seq.fetch_add(1, Ordering::SeqCst)
    }

    fn viewport_scale(app: &AppHandle) -> f64 {
        app.get_webview_window("main")
            .and_then(|window| window.scale_factor().ok())
            .filter(|scale| scale.is_finite() && *scale > 0.0)
            .unwrap_or(1.0)
    }

    async fn open(
        self: &Arc<Self>,
        app: AppHandle,
        input: PluginWindowOpenInput,
    ) -> Result<(), String> {
        if input.instance_id.is_empty() || input.instance_id.len() > 128 {
            return Err("插件窗口实例标识不合法".into());
        }
        let (manifest, assets_dir) = self.service.enabled_manifest(&input.plugin_id)?;
        if self.instances.lock().map_err(|_| "插件窗口表被占用")?.contains_key(&input.instance_id) {
            return Err("插件窗口已经打开".into());
        }
        let scale = Self::viewport_scale(&app);
        let parent_hwnd = parent_window_handle(&app)?;
        let data_dir = self
            .service
            .data_dir()
            .join("webview")
            .join(format!("{}-{}", input.plugin_id, input.instance_id.chars().filter(|ch| ch.is_ascii_alphanumeric() || *ch == '-' || *ch == '_').collect::<String>()));
        std::fs::create_dir_all(&data_dir).map_err(|error| format!("创建插件 WebView 目录失败：{error}"))?;

        let exe = std::env::current_exe().map_err(|error| format!("获取程序路径失败：{error}"))?;
        let mut command = Command::new(exe);
        command
            .arg("--plugin-host")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        #[cfg(windows)]
        command.creation_flags(CREATE_NO_WINDOW);
        let mut child = command.spawn().map_err(|error| format!("启动插件进程失败：{error}"))?;
        let stdin = child.stdin.take().ok_or_else(|| "无法打开插件进程输入".to_string())?;
        let stdout = child.stdout.take().ok_or_else(|| "无法打开插件进程输出".to_string())?;
        let stderr = child.stderr.take();
        let pid = child.id().unwrap_or(0);
        let job = assign_job(pid);

        let instance = Arc::new(PluginInstance {
            id: input.instance_id.clone(),
            plugin_id: input.plugin_id.clone(),
            server_id: input.server_id.clone(),
            app: app.clone(),
            capabilities: manifest.capabilities.iter().cloned().collect(),
            stdin: tokio::sync::Mutex::new(stdin),
            child: tokio::sync::Mutex::new(Some(child)),
            context: Mutex::new(input.context.clone()),
            job: Mutex::new(job),
        });
        self.instances
            .lock()
            .map_err(|_| "插件窗口表被占用")?
            .insert(input.instance_id.clone(), instance.clone());

        let init = json!({
            "type": "init",
            "pluginId": input.plugin_id,
            "assetsDir": assets_dir.to_string_lossy(),
            "dataDir": data_dir.to_string_lossy(),
            "parentHwnd": parent_hwnd,
            "x": input.x,
            "y": input.y,
            "w": input.w,
            "h": input.h,
            "scale": scale,
            "visible": input.visible,
            "themeVars": input.theme.vars,
            "themeMode": input.theme.mode,
            "context": input.context,
        });
        if let Err(error) = instance.send(init).await {
            let _ = self.close(&input.instance_id).await;
            return Err(error);
        }

        if let Some(stderr) = stderr {
            let instance_id = instance.id.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    eprintln!("[lightguard-plugin:{instance_id}] {line}");
                }
            });
        }

        let runtime = self.clone();
        let instance_reader = instance.clone();
        let app_reader = app.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let Ok(value) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
                match kind {
                    "ready" => {
                        let _ = app_reader.emit(
                            "plugin://ready",
                            json!({ "instanceId": instance_reader.id }),
                        );
                    }
                    "focus" => {
                        let _ = app_reader.emit(
                            "plugin://focus",
                            json!({ "instanceId": instance_reader.id }),
                        );
                    }
                    "rpc" => {
                        let runtime = runtime.clone();
                        let app = app_reader.clone();
                        let instance = instance_reader.clone();
                        let id = value.get("id").cloned().unwrap_or(Value::Null);
                        let method = value
                            .get("method")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let params = value.get("params").cloned().unwrap_or(Value::Null);
                        tokio::spawn(async move {
                            let response = runtime
                                .handle_rpc(&app, &instance, &method, params)
                                .await;
                            let message = match response {
                                Ok(result) => json!({
                                    "type": "rpc_result",
                                    "id": id,
                                    "ok": true,
                                    "result": result,
                                }),
                                Err(error) => json!({
                                    "type": "rpc_result",
                                    "id": id,
                                    "ok": false,
                                    "result": Value::Null,
                                    "error": error,
                                }),
                            };
                            let _ = instance.send(message).await;
                        });
                    }
                    _ => {}
                }
            }
            let removed = runtime
                .instances
                .lock()
                .ok()
                .and_then(|mut map| map.remove(&instance_reader.id));
            if let Some(removed) = removed {
                let _ = removed.kill().await;
                runtime.fail_pending_for_instance(&removed.id);
                let _ = app_reader.emit(
                    "plugin://closed",
                    json!({
                        "instanceId": removed.id,
                        "pluginId": removed.plugin_id,
                        "reason": "exited",
                    }),
                );
            }
        });

        Ok(())
    }

    async fn close(&self, instance_id: &str) -> Result<(), String> {
        let instance = self
            .instances
            .lock()
            .map_err(|_| "插件窗口表被占用")?
            .remove(instance_id);
        if let Some(instance) = instance {
            self.fail_pending_for_instance(instance_id);
            instance.kill().await;
            let _ = instance.app.emit(
                "plugin://closed",
                json!({
                    "instanceId": instance.id,
                    "pluginId": instance.plugin_id,
                    "reason": "closed",
                }),
            );
        }
        Ok(())
    }

    async fn close_plugin_instances(&self, plugin_id: &str) {
        let ids: Vec<String> = self
            .instances
            .lock()
            .map(|map| {
                map.values()
                    .filter(|instance| instance.plugin_id == plugin_id)
                    .map(|instance| instance.id.clone())
                    .collect()
            })
            .unwrap_or_default();
        for id in ids {
            let _ = self.close(&id).await;
        }
    }

    async fn close_all(&self) {
        let ids: Vec<String> = self
            .instances
            .lock()
            .map(|map| map.keys().cloned().collect())
            .unwrap_or_default();
        for id in ids {
            let _ = self.close(&id).await;
        }
    }

    fn fail_pending_for_instance(&self, instance_id: &str) {
        if let Ok(mut pending) = self.pending.lock() {
            pending.retain(|_, request| request.instance_id != instance_id);
        }
    }

    async fn sync_with_scale(
        &self,
        input: PluginWindowSyncInput,
        scale: f64,
    ) -> Result<(), String> {
        let Some(instance) = self.instance(&input.instance_id)? else {
            return Ok(());
        };
        instance
            .send(json!({
                "type": "layout",
                "x": input.x,
                "y": input.y,
                "w": input.w,
                "h": input.h,
                "masks": input.masks,
                "scale": scale,
                "visible": input.visible,
            }))
            .await
    }

    fn instance(&self, instance_id: &str) -> Result<Option<Arc<PluginInstance>>, String> {
        self.instances
            .lock()
            .map_err(|_| "插件窗口表被占用".to_string())
            .map(|map| map.get(instance_id).cloned())
    }

    async fn update_theme(&self, input: PluginWindowThemeInput) -> Result<(), String> {
        let Some(instance) = self.instance(&input.instance_id)? else {
            return Ok(());
        };
        instance
            .send(json!({ "type": "theme", "vars": input.vars, "mode": input.mode }))
            .await
    }

    async fn update_context(&self, input: PluginWindowContextInput) -> Result<(), String> {
        let Some(instance) = self.instance(&input.instance_id)? else {
            return Ok(());
        };
        if let Ok(mut context) = instance.context.lock() {
            *context = input.context.clone();
        }
        instance
            .send(json!({ "type": "context", "context": input.context }))
            .await
    }

    async fn handle_rpc(
        &self,
        app: &AppHandle,
        instance: &Arc<PluginInstance>,
        method: &str,
        params: Value,
    ) -> Result<Value, String> {
        let required = match method {
            "session.getContext" | "session.refresh" => "session.read",
            "storage.get" | "storage.set" => "storage",
            "ui.toast" => "ui.toast",
            "ui.clipboard" => "ui.clipboard",
            _ => return Err(format!("未知的插件调用：{method}")),
        };
        if !instance.capabilities.contains(required) {
            return Err(format!("插件未声明所需能力：{required}"));
        }
        match method {
            "session.getContext" => Ok(instance
                .context
                .lock()
                .map(|value| value.clone())
                .unwrap_or(Value::Null)),
            "storage.get" => self.storage_get(&instance.plugin_id, &params),
            "storage.set" => self.storage_set(&instance.plugin_id, &params),
            _ => self.delegate(app, instance, method, params).await,
        }
    }

    async fn delegate(
        &self,
        app: &AppHandle,
        instance: &Arc<PluginInstance>,
        method: &str,
        params: Value,
    ) -> Result<Value, String> {
        let request_id = format!("plugin-rpc-{}", self.next_id());
        let (sender, receiver) = oneshot::channel();
        self.pending
            .lock()
            .map_err(|_| "插件请求表被占用")?
            .insert(
                request_id.clone(),
                PendingRequest {
                    sender,
                    instance_id: instance.id.clone(),
                },
            );
        let _ = app.emit(
            "plugin://rpc-request",
            json!({
                "requestId": request_id,
                "instanceId": instance.id,
                "pluginId": instance.plugin_id,
                "serverId": instance.server_id,
                "method": method,
                "params": params,
            }),
        );
        match tokio::time::timeout(RPC_TIMEOUT, receiver).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err("插件请求已被取消".into()),
            Err(_) => {
                if let Ok(mut pending) = self.pending.lock() {
                    pending.remove(&request_id);
                }
                Err("宿主响应超时".into())
            }
        }
    }

    fn storage_get(&self, plugin_id: &str, params: &Value) -> Result<Value, String> {
        let key = storage_key(params)?;
        let _guard = self.storage_lock.lock().map_err(|_| "插件存储被占用")?;
        let data = read_storage(&self.service.data_dir().join(format!("{plugin_id}.json")));
        Ok(data.get(&key).cloned().unwrap_or(Value::Null))
    }

    fn storage_set(&self, plugin_id: &str, params: &Value) -> Result<Value, String> {
        let key = storage_key(params)?;
        let value = params.get("value").cloned().unwrap_or(Value::Null);
        let size = serde_json::to_string(&value).map(|raw| raw.len()).unwrap_or(0);
        if size > 256 * 1024 {
            return Err("插件存储值过大".into());
        }
        let _guard = self.storage_lock.lock().map_err(|_| "插件存储被占用")?;
        let path = self.service.data_dir().join(format!("{plugin_id}.json"));
        let mut data = read_storage(&path);
        data.insert(key, value);
        std::fs::create_dir_all(self.service.data_dir())
            .map_err(|error| format!("创建插件数据目录失败：{error}"))?;
        let raw = serde_json::to_vec_pretty(&data)
            .map_err(|error| format!("序列化插件存储失败：{error}"))?;
        let temp = path.with_extension("json.tmp");
        std::fs::write(&temp, raw).map_err(|error| format!("写入插件存储失败：{error}"))?;
        std::fs::rename(&temp, &path).map_err(|error| format!("保存插件存储失败：{error}"))?;
        Ok(Value::Bool(true))
    }
}

fn read_storage(path: &std::path::Path) -> serde_json::Map<String, Value> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return serde_json::Map::new();
    };
    serde_json::from_str::<serde_json::Map<String, Value>>(&raw).unwrap_or_default()
}

fn storage_key(params: &Value) -> Result<String, String> {
    let key = params
        .get("key")
        .and_then(Value::as_str)
        .ok_or_else(|| "缺少存储键".to_string())?;
    if key.is_empty()
        || key.len() > 64
        || !key
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
    {
        return Err("存储键不合法".into());
    }
    Ok(key.to_string())
}

#[cfg(windows)]
fn parent_window_handle(app: &AppHandle) -> Result<isize, String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "找不到主窗口".to_string())?;
    let hwnd = window
        .hwnd()
        .map_err(|error| format!("获取主窗口句柄失败：{error}"))?;
    Ok(hwnd.0 as isize)
}

#[cfg(not(windows))]
fn parent_window_handle(_app: &AppHandle) -> Result<isize, String> {
    Err("插件窗口托管首版仅支持 Windows".into())
}

#[tauri::command]
pub fn plugins_list(runtime: State<'_, Arc<PluginRuntime>>) -> Result<Vec<PluginInfo>, String> {
    runtime.service.list()
}

#[tauri::command]
pub async fn plugins_install_builtin(
    runtime: State<'_, Arc<PluginRuntime>>,
    id: String,
) -> Result<PluginInfo, String> {
    validate_plugin_id(&id)?;
    runtime.close_plugin_instances(&id).await;
    runtime.service.install_builtin(&id)
}

#[tauri::command]
pub async fn plugins_install_local(
    runtime: State<'_, Arc<PluginRuntime>>,
    path: String,
) -> Result<PluginInfo, String> {
    let manifest: PluginManifest = read_manifest_from_zip(std::path::Path::new(&path))?;
    runtime.close_plugin_instances(&manifest.id).await;
    runtime.service.install_local(std::path::Path::new(&path))
}

#[tauri::command]
pub async fn plugins_pick_package(app: AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = oneshot::channel();
    app.dialog()
        .file()
        .add_filter("LightGuard 插件", &["lgp"])
        .pick_file(move |path| {
            let value = path
                .map(|item| item.into_path().map(|p| p.to_string_lossy().to_string()))
                .transpose();
            let _ = tx.send(value);
        });
    match rx.await {
        Ok(value) => value.map_err(|error| format!("选择插件包失败：{error}")),
        Err(_) => Ok(None),
    }
}

#[tauri::command]
pub async fn plugins_set_enabled(
    runtime: State<'_, Arc<PluginRuntime>>,
    id: String,
    enabled: bool,
) -> Result<(), String> {
    validate_plugin_id(&id)?;
    if !enabled {
        runtime.close_plugin_instances(&id).await;
    }
    runtime.service.set_enabled(&id, enabled)
}

#[tauri::command]
pub async fn plugins_uninstall(
    runtime: State<'_, Arc<PluginRuntime>>,
    id: String,
) -> Result<(), String> {
    validate_plugin_id(&id)?;
    runtime.close_plugin_instances(&id).await;
    runtime.service.uninstall(&id)
}

#[tauri::command]
pub async fn plugin_window_open(
    app: AppHandle,
    runtime: State<'_, Arc<PluginRuntime>>,
    input: PluginWindowOpenInput,
) -> Result<(), String> {
    let runtime = runtime.inner().clone();
    runtime.open(app, input).await
}

#[tauri::command]
pub async fn plugin_window_sync(
    app: AppHandle,
    runtime: State<'_, Arc<PluginRuntime>>,
    input: PluginWindowSyncInput,
) -> Result<(), String> {
    let scale = PluginRuntime::viewport_scale(&app);
    runtime.sync_with_scale(input, scale).await
}

#[tauri::command]
pub async fn plugin_window_theme(
    runtime: State<'_, Arc<PluginRuntime>>,
    input: PluginWindowThemeInput,
) -> Result<(), String> {
    runtime.update_theme(input).await
}

#[tauri::command]
pub async fn plugin_window_context(
    runtime: State<'_, Arc<PluginRuntime>>,
    input: PluginWindowContextInput,
) -> Result<(), String> {
    runtime.update_context(input).await
}

#[tauri::command]
pub async fn plugin_window_close(
    runtime: State<'_, Arc<PluginRuntime>>,
    instance_id: String,
) -> Result<(), String> {
    runtime.close(&instance_id).await
}

#[tauri::command]
pub async fn plugins_close_all(runtime: State<'_, Arc<PluginRuntime>>) -> Result<(), String> {
    runtime.close_all().await;
    Ok(())
}

#[tauri::command]
pub fn plugin_rpc_respond(
    runtime: State<'_, Arc<PluginRuntime>>,
    request_id: String,
    ok: bool,
    result: Option<Value>,
    error: Option<String>,
) -> Result<(), String> {
    let pending = runtime
        .pending
        .lock()
        .map_err(|_| "插件请求表被占用")?
        .remove(&request_id);
    if let Some(pending) = pending {
        let value = if ok {
            Ok(result.unwrap_or(Value::Null))
        } else {
            Err(error.unwrap_or_else(|| "操作失败".into()))
        };
        let _ = pending.sender.send(value);
    }
    Ok(())
}

pub fn builtin_dirs(app: &AppHandle) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(resource_dir) = app.path().resource_dir() {
        dirs.push(resource_dir.join("plugins"));
    }
    #[cfg(debug_assertions)]
    {
        let dev_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("plugins");
        if !dirs.contains(&dev_dir) {
            dirs.push(dev_dir);
        }
    }
    dirs
}

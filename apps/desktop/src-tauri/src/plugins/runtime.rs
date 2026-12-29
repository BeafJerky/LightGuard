use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::oneshot;

use super::assets::AssetServer;
use super::manifest::PluginManifest;
use super::package::read_manifest_from_zip;
use super::service::{validate_plugin_id, PluginInfo, PluginService};

const RPC_TIMEOUT: Duration = Duration::from_secs(20);

struct PendingRequest {
    sender: oneshot::Sender<Result<Value, String>>,
    instance_id: String,
}

struct PluginInstance {
    id: String,
    plugin_id: String,
    server_id: String,
    token: String,
    capabilities: HashSet<String>,
    context: Mutex<Value>,
    app: AppHandle,
}

impl PluginInstance {
    fn supports(&self, capability: &str) -> bool {
        self.capabilities.contains(capability)
    }
}

pub struct PluginRuntime {
    service: Arc<PluginService>,
    assets: AssetServer,
    instances: Mutex<HashMap<String, Arc<PluginInstance>>>,
    pending: Mutex<HashMap<String, PendingRequest>>,
    storage_lock: Mutex<()>,
    seq: AtomicU64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginWindowOpenInput {
    pub instance_id: String,
    pub plugin_id: String,
    pub server_id: String,
    pub context: Value,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginWindowOpenResult {
    pub url: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginWindowContextInput {
    pub instance_id: String,
    pub context: Value,
}

impl PluginRuntime {
    pub fn new(service: Arc<PluginService>) -> Result<Arc<Self>, String> {
        let assets = AssetServer::start()?;
        Ok(Arc::new(Self {
            service,
            assets,
            instances: Mutex::new(HashMap::new()),
            pending: Mutex::new(HashMap::new()),
            storage_lock: Mutex::new(()),
            seq: AtomicU64::new(1),
        }))
    }

    pub fn service(&self) -> &Arc<PluginService> {
        &self.service
    }

    fn next_id(&self) -> u64 {
        self.seq.fetch_add(1, Ordering::SeqCst)
    }

    fn next_token() -> Result<String, String> {
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).map_err(|error| format!("生成插件资源令牌失败：{error}"))?;
        Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
    }

    fn instance(&self, instance_id: &str) -> Result<Option<Arc<PluginInstance>>, String> {
        self.instances
            .lock()
            .map_err(|_| "插件窗口表被占用".to_string())
            .map(|map| map.get(instance_id).cloned())
    }

    fn open(
        &self,
        app: &AppHandle,
        input: PluginWindowOpenInput,
    ) -> Result<PluginWindowOpenResult, String> {
        if input.instance_id.is_empty() || input.instance_id.len() > 128 {
            return Err("插件窗口实例标识不合法".into());
        }
        if input.server_id.len() > 128 {
            return Err("服务器标识不合法".into());
        }
        let (manifest, assets_dir) = self.service.enabled_manifest(&input.plugin_id)?;
        let _ = self.close_instance(&input.instance_id);
        let token = Self::next_token()?;
        self.assets.register(&token, assets_dir);
        let instance = Arc::new(PluginInstance {
            id: input.instance_id.clone(),
            plugin_id: input.plugin_id.clone(),
            server_id: input.server_id.clone(),
            token: token.clone(),
            capabilities: manifest.capabilities.iter().cloned().collect(),
            context: Mutex::new(input.context),
            app: app.clone(),
        });
        self.instances
            .lock()
            .map_err(|_| "插件窗口表被占用".to_string())?
            .insert(input.instance_id.clone(), instance);
        Ok(PluginWindowOpenResult {
            url: self.assets.url_for(&token, "index.html"),
        })
    }

    fn close_instance(&self, instance_id: &str) -> Result<(), String> {
        let removed = self
            .instances
            .lock()
            .map_err(|_| "插件窗口表被占用".to_string())?
            .remove(instance_id);
        if let Some(instance) = removed {
            self.assets.unregister(&instance.token);
            self.fail_pending_for_instance(instance_id);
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

    fn close_plugin_instances(&self, plugin_id: &str) {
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
            let _ = self.close_instance(&id);
        }
    }

    fn close_all(&self) {
        let ids: Vec<String> = self
            .instances
            .lock()
            .map(|map| map.keys().cloned().collect())
            .unwrap_or_default();
        for id in ids {
            let _ = self.close_instance(&id);
        }
    }

    fn fail_pending_for_instance(&self, instance_id: &str) {
        if let Ok(mut pending) = self.pending.lock() {
            pending.retain(|_, request| request.instance_id != instance_id);
        }
    }

    fn update_context(&self, input: PluginWindowContextInput) -> Result<(), String> {
        let Some(instance) = self.instance(&input.instance_id)? else {
            return Ok(());
        };
        if let Ok(mut context) = instance.context.lock() {
            *context = input.context;
        }
        Ok(())
    }

    async fn call_rpc(
        &self,
        app: &AppHandle,
        instance_id: &str,
        method: &str,
        params: Value,
    ) -> Result<Value, String> {
        let instance = self
            .instance(instance_id)?
            .ok_or_else(|| "插件窗口未打开".to_string())?;
        let required = match method {
            "session.getContext" | "session.refresh" => "session.read",
            "storage.get" | "storage.set" => "storage",
            "ui.toast" => "ui.toast",
            "ui.clipboard" => "ui.clipboard",
            _ => return Err(format!("未知的插件调用：{method}")),
        };
        if !instance.supports(required) {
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
            _ => self.delegate(app, &instance, method, params).await,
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
    runtime.close_plugin_instances(&id);
    runtime.service.install_builtin(&id)
}

#[tauri::command]
pub async fn plugins_install_local(
    runtime: State<'_, Arc<PluginRuntime>>,
    path: String,
) -> Result<PluginInfo, String> {
    let manifest: PluginManifest = read_manifest_from_zip(std::path::Path::new(&path))?;
    runtime.close_plugin_instances(&manifest.id);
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
        runtime.close_plugin_instances(&id);
    }
    runtime.service.set_enabled(&id, enabled)
}

#[tauri::command]
pub async fn plugins_uninstall(
    runtime: State<'_, Arc<PluginRuntime>>,
    id: String,
) -> Result<(), String> {
    validate_plugin_id(&id)?;
    runtime.close_plugin_instances(&id);
    runtime.service.uninstall(&id)
}

#[tauri::command]
pub fn plugin_window_open(
    app: AppHandle,
    runtime: State<'_, Arc<PluginRuntime>>,
    input: PluginWindowOpenInput,
) -> Result<PluginWindowOpenResult, String> {
    runtime.open(&app, input)
}

#[tauri::command]
pub fn plugin_window_context(
    runtime: State<'_, Arc<PluginRuntime>>,
    input: PluginWindowContextInput,
) -> Result<(), String> {
    runtime.update_context(input)
}

#[tauri::command]
pub async fn plugin_call(
    app: AppHandle,
    runtime: State<'_, Arc<PluginRuntime>>,
    instance_id: String,
    method: String,
    params: Option<Value>,
) -> Result<Value, String> {
    runtime
        .call_rpc(&app, &instance_id, &method, params.unwrap_or(Value::Null))
        .await
}

#[tauri::command]
pub fn plugin_window_close(
    runtime: State<'_, Arc<PluginRuntime>>,
    instance_id: String,
) -> Result<(), String> {
    runtime.close_instance(&instance_id)
}

#[tauri::command]
pub fn plugins_close_all(runtime: State<'_, Arc<PluginRuntime>>) -> Result<(), String> {
    runtime.close_all();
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

pub fn builtin_dirs(app: &AppHandle) -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(resource_dir) = app.path().resource_dir() {
        dirs.push(resource_dir.join("plugins"));
    }
    #[cfg(debug_assertions)]
    {
        let dev_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("plugins");
        if !dirs.contains(&dev_dir) {
            dirs.push(dev_dir);
        }
    }
    dirs
}

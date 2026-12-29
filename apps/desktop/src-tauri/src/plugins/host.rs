use std::io::{BufRead, Write};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};

use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HostInit {
    plugin_id: String,
    assets_dir: String,
    data_dir: String,
    parent_hwnd: isize,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
    visible: bool,
    theme_vars: Value,
    theme_mode: String,
    context: Value,
}

enum UiCommand {
    Layout {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        masks: Vec<[f64; 4]>,
        scale: f64,
        visible: bool,
    },
    Theme {
        vars: Value,
        mode: String,
    },
    Context(Value),
    RpcResult {
        id: Value,
        ok: bool,
        result: Value,
        error: Option<String>,
    },
    Focus,
    Shutdown,
}

static WRITER: OnceLock<Mutex<mpsc::Sender<String>>> = OnceLock::new();

fn send_event(tx: &Arc<Mutex<mpsc::Sender<String>>>, value: Value) {
    if let Ok(sender) = tx.lock() {
        let _ = sender.send(value.to_string());
    }
}

fn focus_event(tx: &Arc<Mutex<mpsc::Sender<String>>>) {
    send_event(tx, json!({ "type": "focus" }));
}

#[cfg(not(windows))]
pub fn run() -> i32 {
    eprintln!("[lightguard-plugin-host] 插件进程托管仅支持 Windows");
    2
}

#[cfg(windows)]
pub fn run() -> i32 {
    match run_windows() {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("[lightguard-plugin-host] {error}");
            1
        }
    }
}

#[cfg(windows)]
fn run_windows() -> Result<(), String> {
    use std::io;
    let stdin = io::stdin();
    let mut first = String::new();
    {
        let mut lock = stdin.lock();
        lock.read_line(&mut first)
            .map_err(|error| format!("读取初始化消息失败：{error}"))?;
    }
    if first.trim().is_empty() {
        return Err("缺少初始化消息".into());
    }
    let init: HostInit =
        serde_json::from_str(first.trim()).map_err(|error| format!("初始化消息无效：{error}"))?;

    let (tx, rx) = mpsc::channel::<String>();
    let writer = Arc::new(Mutex::new(tx.clone()));
    let _ = WRITER.set(Mutex::new(tx.clone()));
    std::thread::spawn(move || {
        let stdout = io::stdout();
        let mut lock = stdout.lock();
        for line in rx {
            if writeln!(lock, "{line}").is_err() || lock.flush().is_err() {
                break;
            }
        }
    });

    let (ui_tx, ui_rx) = mpsc::channel::<UiCommand>();
    let hwnd = unsafe { create_child_window(&init)? };
    let state = unsafe { build_webview(hwnd, &init, &writer)? };

    unsafe {
        if init.visible {
            raise_child(hwnd);
            ShowWindow(hwnd, SW_SHOW);
            raise_child(hwnd);
        }
    }
    send_event(&writer, json!({ "type": "ready", "pluginId": init.plugin_id }));

    let stdin_for_reader = io::stdin();
    let ui_tx_reader = ui_tx.clone();
    let hwnd_reader = hwnd as isize;
    std::thread::spawn(move || {
        let mut line = String::new();
        let lock = stdin_for_reader.lock();
        let mut reader = io::BufReader::new(lock);
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => {
                    std::process::exit(0);
                }
                Ok(_) => {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
                        continue;
                    };
                    let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
                    let command = match kind {
                        "layout" => UiCommand::Layout {
                            x: value.get("x").and_then(Value::as_f64).unwrap_or(0.0),
                            y: value.get("y").and_then(Value::as_f64).unwrap_or(0.0),
                            w: value.get("w").and_then(Value::as_f64).unwrap_or(0.0),
                            h: value.get("h").and_then(Value::as_f64).unwrap_or(0.0),
                            masks: value
                                .get("masks")
                                .and_then(Value::as_array)
                                .map(|items| {
                                    items
                                        .iter()
                                        .filter_map(|item| {
                                            let list = item.as_array()?;
                                            if list.len() != 4 {
                                                return None;
                                            }
                                            Some([
                                                list[0].as_f64()?,
                                                list[1].as_f64()?,
                                                list[2].as_f64()?,
                                                list[3].as_f64()?,
                                            ])
                                        })
                                        .collect()
                                })
                                .unwrap_or_default(),
                            scale: value.get("scale").and_then(Value::as_f64).unwrap_or(1.0),
                            visible: value
                                .get("visible")
                                .and_then(Value::as_bool)
                                .unwrap_or(true),
                        },
                        "theme" => UiCommand::Theme {
                            vars: value.get("vars").cloned().unwrap_or(Value::Null),
                            mode: value
                                .get("mode")
                                .and_then(Value::as_str)
                                .unwrap_or("dark")
                                .to_string(),
                        },
                        "context" => UiCommand::Context(
                            value.get("context").cloned().unwrap_or(Value::Null),
                        ),
                        "rpc_result" => UiCommand::RpcResult {
                            id: value.get("id").cloned().unwrap_or(Value::Null),
                            ok: value.get("ok").and_then(Value::as_bool).unwrap_or(false),
                            result: value.get("result").cloned().unwrap_or(Value::Null),
                            error: value
                                .get("error")
                                .and_then(Value::as_str)
                                .map(str::to_string),
                        },
                        "focus" => UiCommand::Focus,
                        "shutdown" => UiCommand::Shutdown,
                        _ => continue,
                    };
                    if ui_tx_reader.send(command).is_err() {
                        break;
                    }
                    unsafe {
                        PostMessageW(hwnd_reader as HWND, WM_APP_HOST, 0, 0);
                    }
                }
                Err(_) => break,
            }
        }
    });

    let state = state;
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    loop {
        let result = unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
        if result <= 0 {
            break;
        }
        if msg.message == WM_APP_HOST {
            while let Ok(command) = ui_rx.try_recv() {
                match command {
                    UiCommand::Layout {
                        x,
                        y,
                        w,
                        h,
                        masks,
                        scale,
                        visible,
                    } => unsafe {
                        apply_layout(hwnd, x, y, w, h, &masks, scale, visible);
                    },
                    UiCommand::Theme { vars, mode } => unsafe {
                        apply_theme(&state.webview, hwnd, &vars, &mode);
                    },
                    UiCommand::Context(context) => {
                        let Ok(payload) = serde_json::to_string(&context) else {
                            continue;
                        };
                        let _ = state
                            .webview
                            .evaluate_script(&format!("window.__lgDispatch && window.__lgDispatch('context', {payload})"));
                    }
                    UiCommand::RpcResult {
                        id,
                        ok,
                        result,
                        error,
                    } => {
                        let id_json = serde_json::to_string(&id).unwrap_or_else(|_| "null".into());
                        let result_json =
                            serde_json::to_string(&result).unwrap_or_else(|_| "null".into());
                        let error_json = serde_json::to_string(&error)
                            .unwrap_or_else(|_| "null".into());
                        let script = format!(
                            "window.__lgResolve && window.__lgResolve({id_json}, {ok}, {result_json}, {error_json})"
                        );
                        let _ = state.webview.evaluate_script(&script);
                    }
                    UiCommand::Focus => unsafe {
                        let _ = SetFocus(hwnd);
                    },
                    UiCommand::Shutdown => unsafe {
                        DestroyWindow(hwnd);
                    },
                }
            }
            continue;
        }
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    drop(state);
    Ok(())
}

struct HostState {
    webview: wry::WebView,
    #[allow(dead_code)]
    context: wry::WebContext,
}

#[cfg(windows)]
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
#[cfg(windows)]
use windows_sys::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, DeleteObject, SetWindowRgn, NULLREGION, RGN_DIFF,
};
#[cfg(windows)]
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, LoadCursorW,
    MoveWindow, PostMessageW, RegisterClassExW, SetWindowPos, ShowWindow, TranslateMessage,
    CS_HREDRAW, CS_VREDRAW, IDC_ARROW, MSG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER,
    SWP_NOSIZE, SW_HIDE, SW_SHOW, WM_ERASEBKGND, WM_SETFOCUS, WNDCLASSEXW, WS_CHILD,
    WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
};

#[cfg(windows)]
const WM_APP_HOST: u32 = 0x8000 + 17;

#[cfg(windows)]
unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_SETFOCUS => {
            if let Some(writer) = WRITER.get() {
                if let Ok(sender) = writer.lock() {
                    let _ = sender.send(json!({ "type": "focus" }).to_string());
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(windows)]
unsafe fn create_child_window(init: &HostInit) -> Result<HWND, String> {
    if init.parent_hwnd == 0 {
        return Err("缺少父窗口句柄".into());
    }
    let hinstance = GetModuleHandleW(std::ptr::null());
    let class_name: Vec<u16> = "LightGuardPluginHost\0".encode_utf16().collect();
    let class = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: std::ptr::null_mut(),
        hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
        hbrBackground: std::ptr::null_mut(),
        lpszMenuName: std::ptr::null(),
        lpszClassName: class_name.as_ptr(),
        hIconSm: std::ptr::null_mut(),
    };
    RegisterClassExW(&class);
    let scale = if init.scale.is_finite() && init.scale > 0.0 {
        init.scale
    } else {
        1.0
    };
    let left = (init.x * scale).round() as i32;
    let top = (init.y * scale).round() as i32;
    let width = (((init.x + init.w) * scale).round() as i32 - left).max(1);
    let height = (((init.y + init.h) * scale).round() as i32 - top).max(1);
    let hwnd = CreateWindowExW(
        0,
        class_name.as_ptr(),
        std::ptr::null(),
        WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
        left,
        top,
        width,
        height,
        init.parent_hwnd as HWND,
        std::ptr::null_mut(),
        hinstance,
        std::ptr::null(),
    );
    if hwnd.is_null() {
        return Err("创建插件子窗口失败".into());
    }
    Ok(hwnd)
}

#[cfg(windows)]
unsafe fn build_webview(
    hwnd: HWND,
    init: &HostInit,
    writer: &Arc<Mutex<mpsc::Sender<String>>>,
) -> Result<HostState, String> {
    use wry::raw_window_handle::{
        HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
    };
    use wry::{dpi, Rect, WebViewBuilder, WebViewBuilderExtWindows};

    struct RawHwnd(isize);
    impl HasWindowHandle for RawHwnd {
        fn window_handle(
            &self,
        ) -> Result<WindowHandle<'_>, wry::raw_window_handle::HandleError> {
            let mut handle = Win32WindowHandle::new(std::num::NonZeroIsize::new(self.0).ok_or(
                wry::raw_window_handle::HandleError::Unavailable,
            )?);
            handle.hinstance = std::num::NonZeroIsize::new(
                unsafe { GetModuleHandleW(std::ptr::null()) } as isize,
            );
            let raw = RawWindowHandle::Win32(handle);
            Ok(unsafe { WindowHandle::borrow_raw(raw) })
        }
    }

    let assets_dir = std::path::PathBuf::from(&init.assets_dir);
    let assets_for_protocol = assets_dir.clone();
    let theme_vars = init.theme_vars.clone();
    let theme_mode = init.theme_mode.clone();
    let bg = parse_background_color(&theme_vars).unwrap_or((7, 11, 18, 255));
    let wry_theme = if theme_mode == "light" {
        wry::Theme::Light
    } else {
        wry::Theme::Dark
    };

    let writer_for_ipc = writer.clone();
    let mut web_context = wry::WebContext::new(Some(std::path::PathBuf::from(&init.data_dir)));

    let bounds = Rect {
        position: dpi::LogicalPosition::new(0.0, 0.0).into(),
        size: dpi::LogicalSize::new(init.w, init.h).into(),
    };
    let initial = json!({
        "pluginId": init.plugin_id,
        "themeVars": init.theme_vars,
        "themeMode": init.theme_mode,
        "context": init.context,
    });
    let initial_script = build_initial_script(&initial);

    let builder = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_custom_protocol("lgplugin".into(), move |_id, request| {
            serve_asset(&assets_for_protocol, request)
        })
        .with_initialization_script(initial_script)
        .with_ipc_handler(move |request: wry::http::Request<String>| {
            handle_ipc(request.body(), &writer_for_ipc);
        })
        .with_navigation_handler(|url| {
            url.starts_with("lgplugin://localhost")
                || url.starts_with("http://lgplugin.localhost")
                || url.starts_with("https://lgplugin.localhost")
                || url == "about:blank"
        })
        .with_new_window_req_handler(|_url, _features| wry::NewWindowResponse::Deny)
        .with_permission_handler(|_kind| wry::PermissionResponse::Deny)
        .with_download_started_handler(|_url, _path| false)
        .with_clipboard(false)
        .with_bounds(bounds)
        .with_background_color(bg)
        .with_devtools(cfg!(debug_assertions))
        .with_theme(wry_theme)
        .with_browser_accelerator_keys(false)
        .with_default_context_menus(false)
        .with_url("lgplugin://localhost/index.html");

    let webview = builder.build_as_child(&RawHwnd(hwnd as isize)).map_err(|error| {
        format!("创建插件 WebView 失败：{error}")
    })?;
    Ok(HostState {
        webview,
        context: web_context,
    })
}

#[cfg(windows)]
fn handle_ipc(body: &str, writer: &Arc<Mutex<mpsc::Sender<String>>>) {
    if body.len() > 1024 * 1024 {
        return;
    }
    let Ok(value) = serde_json::from_str::<Value>(body) else {
        return;
    };
    if value.get("event").and_then(Value::as_str) == Some("focus") {
        focus_event(writer);
        return;
    }
    let Some(method) = value.get("method").and_then(Value::as_str) else {
        return;
    };
    let id = value.get("id").cloned().unwrap_or(Value::Null);
    let params = value.get("params").cloned().unwrap_or_else(|| json!({}));
    send_event(
        writer,
        json!({ "type": "rpc", "id": id, "method": method, "params": params }),
    );
}

#[cfg(windows)]
fn build_initial_script(initial: &Value) -> String {
    let initial_json = serde_json::to_string(initial).unwrap_or_else(|_| "{}".into());
    format!(
        r#"(function () {{
  var initial = {initial_json};
  var pending = new Map();
  var seq = 0;
  var last = {{ theme: null, context: null }};
  window.__lgInitial = initial;
  window.__lgLast = last;
  window.__lgInvoke = function (method, params) {{
    return new Promise(function (resolve, reject) {{
      var id = ++seq;
      pending.set(id, {{ resolve: resolve, reject: reject }});
      try {{
        window.ipc.postMessage(JSON.stringify({{ id: id, method: method, params: params || {{}} }}));
      }} catch (error) {{
        pending.delete(id);
        reject(new Error(String(error)));
      }}
    }});
  }};
  window.__lgResolve = function (id, ok, value, error) {{
    var item = pending.get(id);
    if (!item) return;
    pending.delete(id);
    if (ok) item.resolve(value);
    else item.reject(new Error(error || '插件调用失败'));
  }};
  window.__lgDispatch = function (kind, payload) {{
    if (kind === 'theme') last.theme = payload;
    if (kind === 'context') last.context = payload;
    try {{
      window.dispatchEvent(new CustomEvent('lg:' + kind, {{ detail: payload }}));
    }} catch (_error) {{}}
  }};
  window.addEventListener('pointerdown', function () {{
    try {{ window.ipc.postMessage(JSON.stringify({{ event: 'focus' }})); }} catch (_error) {{}}
  }}, true);
}})();"#
    )
}

#[cfg(windows)]
fn parse_background_color(vars: &Value) -> Option<wry::RGBA> {
    let raw = vars.get("--lg-bg").and_then(Value::as_str)?;
    parse_color(raw)
}

#[cfg(windows)]
fn parse_color(raw: &str) -> Option<wry::RGBA> {
    let value = raw.trim();
    let hex = value.strip_prefix('#')?;
    match hex.len() {
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some((r, g, b, 255))
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some((r, g, b, a))
        }
        3 => {
            let r = u8::from_str_radix(&hex[0..1].repeat(2), 16).ok()?;
            let g = u8::from_str_radix(&hex[1..2].repeat(2), 16).ok()?;
            let b = u8::from_str_radix(&hex[2..3].repeat(2), 16).ok()?;
            Some((r, g, b, 255))
        }
        _ => None,
    }
}

#[cfg(windows)]
unsafe fn apply_layout(
    hwnd: HWND,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    masks: &[[f64; 4]],
    scale: f64,
    visible: bool,
) {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let left = (x * scale).round() as i32;
    let top = (y * scale).round() as i32;
    let right = ((x + w) * scale).round() as i32;
    let bottom = ((y + h) * scale).round() as i32;
    let width = (right - left).max(1);
    let height = (bottom - top).max(1);
    MoveWindow(hwnd, left, top, width, height, 1);
    if !visible || w <= 0.0 || h <= 0.0 {
        ShowWindow(hwnd, SW_HIDE);
        return;
    }
    raise_child(hwnd);
    let mut local_masks: Vec<[i32; 4]> = Vec::new();
    for mask in masks {
        let ml = (mask[0] * scale).round() as i32;
        let mt = (mask[1] * scale).round() as i32;
        let mr = ((mask[0] + mask[2]) * scale).round() as i32;
        let mb = ((mask[1] + mask[3]) * scale).round() as i32;
        let il = ml.max(left);
        let it = mt.max(top);
        let ir = mr.min(right);
        let ib = mb.min(bottom);
        if ir > il && ib > it {
            local_masks.push([il - left, it - top, ir - il, ib - it]);
        }
    }
    if local_masks.is_empty() {
        SetWindowRgn(hwnd, std::ptr::null_mut(), 1);
        ShowWindow(hwnd, SW_SHOW);
        raise_child(hwnd);
        return;
    }
    let region = CreateRectRgn(0, 0, width, height);
    if region.is_null() {
        ShowWindow(hwnd, SW_SHOW);
        return;
    }
    let mut empty = false;
    for mask in local_masks {
        let cut = CreateRectRgn(mask[0], mask[1], mask[0] + mask[2], mask[1] + mask[3]);
        if cut.is_null() {
            continue;
        }
        let result = CombineRgn(region, region, cut, RGN_DIFF);
        DeleteObject(cut);
        if result == NULLREGION {
            empty = true;
            break;
        }
    }
    if empty {
        DeleteObject(region);
        ShowWindow(hwnd, SW_HIDE);
        return;
    }
    let result = SetWindowRgn(hwnd, region, 1);
    if result == 0 {
        DeleteObject(region);
    }
    ShowWindow(hwnd, SW_SHOW);
    raise_child(hwnd);
}

#[cfg(windows)]
unsafe fn raise_child(hwnd: HWND) {
    SetWindowPos(
        hwnd,
        std::ptr::null_mut(),
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
    );
}

#[cfg(windows)]
unsafe fn apply_theme(webview: &wry::WebView, hwnd: HWND, vars: &Value, mode: &str) {
    if let Some(color) = parse_background_color(vars) {
        let _ = webview.set_background_color(color);
    }
    let _ = hwnd;
    let Ok(vars_json) = serde_json::to_string(vars) else {
        return;
    };
    let mode_json = serde_json::to_string(mode).unwrap_or_else(|_| "\"dark\"".into());
    let script = format!(
        "window.__lgDispatch && window.__lgDispatch('theme', {{ vars: {vars_json}, mode: {mode_json} }})"
    );
    let _ = webview.evaluate_script(&script);
}


#[cfg(windows)]
const PLUGIN_CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:; connect-src 'none'; media-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-src 'none'";

#[cfg(windows)]
fn percent_decode_path(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return None;
            }
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok()?;
            let value = u8::from_str_radix(hex, 16).ok()?;
            if value == 0 {
                return None;
            }
            out.push(value);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(windows)]
fn serve_asset(
    root: &std::path::Path,
    request: wry::http::Request<Vec<u8>>,
) -> wry::http::Response<std::borrow::Cow<'static, [u8]>> {
    use std::borrow::Cow;
    use std::path::Component;
    use wry::http::{header, Response, StatusCode};

    let not_found = |message: &str| {
        Response::builder()
            .status(StatusCode::NOT_FOUND)
            .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
            .body(Cow::Owned(message.as_bytes().to_vec()))
            .unwrap()
    };

    let path = request.uri().path();
    let Some(decoded) = percent_decode_path(path) else {
        return not_found("bad path");
    };
    let trimmed = decoded.trim_start_matches('/');
    let relative = if trimmed.is_empty() {
        "index.html"
    } else {
        trimmed
    };
    let mut file_path = root.to_path_buf();
    for component in std::path::Path::new(relative).components() {
        match component {
            Component::Normal(part) => file_path.push(part),
            Component::CurDir => {}
            _ => return not_found("bad path"),
        }
    }
    let Ok(bytes) = std::fs::read(&file_path) else {
        return not_found("not found");
    };
    let mime = match file_path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        _ => "application/octet-stream",
    };
    let is_html = file_path
        .extension()
        .and_then(|value| value.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("html"));
    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, "no-store")
        .header("X-Content-Type-Options", "nosniff");
    if is_html {
        builder = builder.header(header::CONTENT_SECURITY_POLICY, PLUGIN_CSP);
    }
    builder
        .body(Cow::Owned(bytes))
        .unwrap_or_else(|_| not_found("read error"))
}

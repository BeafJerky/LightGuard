#![cfg(windows)]

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, PostMessageW, RegisterClassExW,
    TranslateMessage, CS_HREDRAW, CS_VREDRAW, MSG, WM_CLOSE, WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
    WS_VISIBLE,
};

unsafe extern "system" fn parent_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn spawn_parent_window() -> (isize, mpsc::Sender<()>) {
    let (tx, rx) = mpsc::channel::<isize>();
    let (close_tx, close_rx) = mpsc::channel::<()>();
    std::thread::spawn(move || unsafe {
        let hinstance = GetModuleHandleW(std::ptr::null());
        let class_name: Vec<u16> = "LightGuardPluginProbeParent\0".encode_utf16().collect();
        let class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(parent_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: std::ptr::null_mut(),
        };
        RegisterClassExW(&class);
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            std::ptr::null(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            100,
            100,
            900,
            700,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        );
        let _ = tx.send(hwnd as isize);
        let mut msg: MSG = std::mem::zeroed();
        loop {
            if close_rx.try_recv().is_ok() {
                break;
            }
            let result = GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
            if result <= 0 {
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if !hwnd.is_null() {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
    });
    let hwnd = rx.recv_timeout(Duration::from_secs(10)).expect("parent window");
    (hwnd, close_tx)
}

#[test]
#[ignore = "requires Windows desktop session and WebView2"]
fn plugin_host_boots_and_bridges_rpc() {
    let dir = tempfile::tempdir().unwrap();
    let assets = dir.path().join("plugin");
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::write(
        assets.join("index.html"),
        "<!doctype html><html><body><div id=\"app\"></div><script src=\"./app.js\"></script></body></html>",
    )
    .unwrap();
    std::fs::write(
        assets.join("app.js"),
        r#"
window.__lgInvoke('session.getContext')
  .then(function (ctx) { return window.__lgInvoke('test.echo', { name: ctx && ctx.name }); })
  .then(function () { return window.__lgInvoke('test.done', {}); })
  .catch(function (err) {
    return window.__lgInvoke('test.error', { message: String(err && err.message || err) });
  });
"#,
    )
    .unwrap();

    let (parent_hwnd, close_parent) = spawn_parent_window();
    let mut child = Command::new(env!("CARGO_BIN_EXE_lightguard"))
        .arg("--plugin-host")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn plugin host");
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            eprintln!("[plugin-host stderr] {line}");
        }
    });
    let (line_tx, line_rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let _ = line_tx.send(line);
        }
    });

    let init = serde_json::json!({
        "type": "init",
        "pluginId": "probe",
        "assetsDir": assets.to_string_lossy(),
        "dataDir": dir.path().join("webview").to_string_lossy(),
        "parentHwnd": parent_hwnd,
        "x": 40.0,
        "y": 40.0,
        "w": 520.0,
        "h": 360.0,
        "scale": 1.0,
        "visible": true,
        "themeVars": { "--lg-bg": "#070b12", "--lg-text": "#e8eff9" },
        "themeMode": "dark",
        "context": { "id": "srv-probe", "name": "Probe" },
    });
    writeln!(stdin, "{}", init).unwrap();
    stdin.flush().unwrap();

    let wait = |rx: &mpsc::Receiver<String>| rx.recv_timeout(Duration::from_secs(20)).expect("host event");
    let mut saw_ready = false;
    let mut saw_echo = false;
    loop {
        let line = wait(&line_rx);
        eprintln!("[probe] {line}");
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();
        match value.get("type").and_then(|v| v.as_str()).unwrap_or("") {
            "ready" => saw_ready = true,
            "rpc" => {
                let id = value.get("id").cloned().unwrap_or(serde_json::Value::Null);
                let method = value.get("method").and_then(|v| v.as_str()).unwrap_or("");
                match method {
                    "session.getContext" => {
                        let reply = serde_json::json!({
                            "type": "rpc_result", "id": id, "ok": true,
                            "result": { "id": "srv-probe", "name": "Probe" }
                        });
                        writeln!(stdin, "{reply}").unwrap();
                        stdin.flush().unwrap();
                    }
                    "test.echo" => {
                        assert_eq!(
                            value.pointer("/params/name").and_then(|v| v.as_str()),
                            Some("Probe")
                        );
                        saw_echo = true;
                        let reply = serde_json::json!({
                            "type": "rpc_result", "id": id, "ok": true, "result": null
                        });
                        writeln!(stdin, "{reply}").unwrap();
                        stdin.flush().unwrap();
                    }
                    "test.done" => {
                        let reply = serde_json::json!({
                            "type": "rpc_result", "id": id, "ok": true, "result": null
                        });
                        writeln!(stdin, "{reply}").unwrap();
                        stdin.flush().unwrap();
                        break;
                    }
                    "test.error" => panic!("plugin reported error: {value}"),
                    _ => panic!("unexpected rpc: {value}"),
                }
            }
            "focus" => {}
            other => panic!("unexpected host event: {other} {value}"),
        }
    }
    assert!(saw_ready && saw_echo);

    let layout = serde_json::json!({
        "type": "layout", "x": 40.0, "y": 40.0, "w": 520.0, "h": 360.0,
        "masks": [[40.0, 40.0, 100.0, 100.0]], "scale": 1.0, "visible": true
    });
    writeln!(stdin, "{layout}").unwrap();
    stdin.flush().unwrap();
    let _ = child.kill();
    let _ = child.wait();
    let _ = close_parent.send(());
}

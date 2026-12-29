pub mod alerts;
mod data_dir;
pub mod db;
pub mod docker;
// Task 3 会注册 drag_out_files 命令；此前底座暂未被调用。
mod drag_out;
pub mod guard;
pub mod plugins;
pub mod ssh;
pub mod updater;

#[cfg(test)]
pub mod test_support;

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager};
use tauri_plugin_window_state::{AppHandleExt, StateFlags, WindowExt};

// 由 vibe_images/final/{light,dark} 的 128px / 32px PNG 转出的原始 RGBA，
// 避免为运行时图标解码再引入 PNG 依赖。换图时同步重新导出这四个文件。
const WINDOW_ICON_LIGHT: &[u8] = include_bytes!("../icons/owl-light-128.rgba");
const WINDOW_ICON_DARK: &[u8] = include_bytes!("../icons/owl-dark-128.rgba");
const TRAY_ICON_LIGHT: &[u8] = include_bytes!("../icons/owl-light-32.rgba");
const TRAY_ICON_DARK: &[u8] = include_bytes!("../icons/owl-dark-32.rgba");

fn window_icon(mode: &str) -> Image<'static> {
    if mode == "dark" {
        Image::new(WINDOW_ICON_DARK, 128, 128)
    } else {
        Image::new(WINDOW_ICON_LIGHT, 128, 128)
    }
}

fn tray_icon(mode: &str) -> Image<'static> {
    if mode == "dark" {
        Image::new(TRAY_ICON_DARK, 32, 32)
    } else {
        Image::new(TRAY_ICON_LIGHT, 32, 32)
    }
}

// 前端注册好关闭监听后才拦截系统关闭，避免启动早期请求被吞掉。
static CLOSE_BRIDGE_READY: AtomicBool = AtomicBool::new(false);
// 主窗口等前端首屏与主题底色就绪后再露面，避免冷启动黑屏。
static FRONTEND_READY: AtomicBool = AtomicBool::new(false);
static LAUNCHED_FOR_AUTOSTART: AtomicBool = AtomicBool::new(false);

// 只持久化几何信息：可见性由启动路径决定，装饰与全屏由配置固定。
fn window_state_flags() -> StateFlags {
    StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED
}

// 开机自启由插件注入该参数，用于区分“用户双击”与“系统拉起”。
fn launched_for_autostart<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter().any(|arg| arg.as_ref() == "--autostart")
}

fn rect_intersects(a: (i32, i32, u32, u32), b: (i32, i32, u32, u32)) -> bool {
    let ax2 = a.0 as i64 + a.2 as i64;
    let ay2 = a.1 as i64 + a.3 as i64;
    let bx2 = b.0 as i64 + b.2 as i64;
    let by2 = b.1 as i64 + b.3 as i64;
    // 必须加括号：`x as i64 < y` 会被解析成泛型参数起始而非比较。
    (a.0 as i64) < bx2 && (b.0 as i64) < ax2 && (a.1 as i64) < by2 && (b.1 as i64) < ay2
}

fn window_rect<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>) -> Option<(i32, i32, u32, u32)> {
    let position = window.outer_position().ok()?;
    let size = window.outer_size().ok()?;
    Some((position.x, position.y, size.width, size.height))
}

// 保存的位置可能来自已拔掉的显示器；此时把窗口拉回主屏避免“看不见的窗口”。
fn clamp_main_window<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>) {
    let Some(current) = window_rect(window) else {
        return;
    };
    let monitors: Vec<_> = window
        .available_monitors()
        .unwrap_or_default()
        .into_iter()
        .map(|monitor| {
            let position = monitor.position();
            let size = monitor.size();
            (position.x, position.y, size.width, size.height)
        })
        .collect();
    if monitors.is_empty() || monitors.iter().any(|monitor| rect_intersects(current, *monitor)) {
        return;
    }
    let _ = window.center();
}

#[tauri::command]
fn app_quit(app: tauri::AppHandle) {
    app.exit(0);
}

#[tauri::command]
fn app_close_ready() {
    CLOSE_BRIDGE_READY.store(true, Ordering::SeqCst);
}

#[tauri::command]
fn app_ready(app: tauri::AppHandle) {
    FRONTEND_READY.store(true, Ordering::SeqCst);
    if LAUNCHED_FOR_AUTOSTART.load(Ordering::SeqCst) {
        return;
    }
    show_main_window(&app);
}

// 窗口图标跟随控制台主题，托盘跟随系统外观；两档图标由前端在主题变化时推送。
#[tauri::command]
fn set_app_icons(
    app: tauri::AppHandle,
    window_mode: String,
    tray_mode: String,
) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        window
            .set_icon(window_icon(&window_mode))
            .map_err(|error| error.to_string())?;
    }
    if let Some(tray) = app.tray_by_id("lightguard-tray") {
        tray.set_icon(Some(tray_icon(&tray_mode)))
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn show_main_window<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        // 必须先取消最小化再钳制：最小化窗口的 `outer_position()` 是图标矩形
        // （约 -32000,-32000），钳制会误判为“不在任何显示器上”并调用 `center()`。
        // `center()` → `set_outer_position` 会清掉 MAXIMIZED 标记且不改变 VISIBLE，
        // 立刻触发 `ShowWindow(SW_RESTORE)`，导致“最大化 → 最小化 → 托盘显示”
        // 回来时被还原成居中普通窗口。先 `unminimize()` 拿到真实矩形即可原位恢复。
        let _ = window.unminimize();
        clamp_main_window(&window);
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn setup_tray<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "tray-show", "显示主窗口", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "tray-quit", "退出 LightGuard", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

    let mut tray = TrayIconBuilder::with_id("lightguard-tray")
        .tooltip("LightGuard · 轻守卫")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "tray-show" => show_main_window(app),
            "tray-quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::DoubleClick { .. } = event {
                show_main_window(tray.app_handle());
            }
        });

    tray = tray.icon(tray_icon("light"));
    tray.build(app)?;
    Ok(())
}

#[tauri::command]
fn set_window_border_color(window: tauri::WebviewWindow, color: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;

        let hex = color.trim_start_matches('#');
        if hex.len() != 6 {
            return Err("invalid color".into());
        }
        let value = u32::from_str_radix(hex, 16).map_err(|_| "invalid color".to_string())?;
        let r = value >> 16 & 0xFF;
        let g = value >> 8 & 0xFF;
        let b = value & 0xFF;
        let colorref: u32 = (b << 16) | (g << 8) | r;
        let hwnd = window.hwnd().map_err(|error| error.to_string())?;
        let hwnd = hwnd.0 as _;
        unsafe {
            DwmSetWindowAttribute(hwnd, 34, &colorref as *const _ as _, 4);
        }
    }
    #[cfg(not(windows))]
    let _ = (window, color);
    Ok(())
}

#[cfg(windows)]
fn tune_window(window: &tauri::WebviewWindow) {
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;

    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWCP_ROUND: u32 = 2;

    let Ok(hwnd) = window.hwnd() else { return };
    let hwnd = hwnd.0 as _;
    let corner = DWMWCP_ROUND;
    let border: u32 = 0x0012_0B07;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as _,
            4,
        );
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &border as *const _ as _, 4);
    }
}

#[tauri::command]
async fn classify_drag_paths(
    paths: Vec<String>,
) -> Result<Vec<ssh::sftp::drag::DragUploadItem>, ssh::error::SshError> {
    ssh::sftp::drag::classify_drag_paths(&paths)
}

#[tauri::command]
async fn prepare_upload_dir(
    dirs: Vec<String>,
) -> Result<serde_json::Value, ssh::error::SshError> {
    let id = format!("upload-{}", crate::alerts::now_ms());
    let dir = ssh::sftp::drag::drag_root().join(&id);
    std::fs::create_dir_all(&dir)
        .map_err(|e| ssh::error::SshError::transfer_failed(e.to_string()))?;
    let out = dir.join("upload.tar.gz");
    let archive_path = out.to_string_lossy().to_string();
    let paths: Vec<std::path::PathBuf> = dirs.iter().map(std::path::PathBuf::from).collect();
    let report = tokio::task::spawn_blocking(move || {
        let refs: Vec<&std::path::Path> = paths.iter().map(|p| p.as_path()).collect();
        ssh::sftp::archive::compress_dirs(
            &refs,
            &out,
            &ssh::sftp::archive::ArchiveLimits::default(),
        )
    })
    .await
    .map_err(|_| ssh::error::SshError::transfer_failed("压缩线程中断"))??;
    Ok(serde_json::json!({
        "archivePath": archive_path,
        "transferId": id,
        "report": report,
    }))
}

#[tauri::command]
async fn prepare_drag_out(
    app: tauri::AppHandle,
    state: tauri::State<'_, std::sync::Arc<ssh::state::AppState>>,
    server_id: String,
    entries: Vec<ssh::sftp::drag::DragOutEntry>,
    on_event: tauri::ipc::Channel<ssh::sftp::dto::TransferProgress>,
) -> Result<ssh::sftp::drag::DragOutReady, ssh::error::SshError> {
    ssh::sftp::drag::prepare_drag_out(&app, state.inner(), &server_id, &entries, &on_event).await
}

#[tauri::command]
async fn drag_out_files(
    app: tauri::AppHandle,
    transfer_id: String,
    paths: Vec<String>,
) -> Result<String, ssh::error::SshError> {
    #[cfg(windows)]
    {
        let window = app
            .get_webview_window("main")
            .ok_or_else(|| ssh::error::SshError::invalid_input("无主窗口"))?;
        let hwnd = window
            .hwnd()
            .map_err(|e| ssh::error::SshError::transfer_failed(e.to_string()))?;
        let hwnd = hwnd.0 as isize;
        let (tx, rx) = tokio::sync::oneshot::channel();
        app.run_on_main_thread(move || {
            let result = drag_out::windows::drag_out_files(hwnd, &paths);
            let _ = tx.send(result);
        })
        .map_err(|e| ssh::error::SshError::transfer_failed(e.to_string()))?;
        let outcome = rx
            .await
            .map_err(|_| ssh::error::SshError::transfer_failed("拖拽线程中断"))??;
        ssh::sftp::drag::cleanup_drag_dir(&transfer_id);
        Ok(format!("{outcome:?}"))
    }
    #[cfg(not(windows))]
    {
        let _ = (app, transfer_id, paths);
        Err(ssh::error::SshError::unsupported())
    }
}

#[tauri::command]
fn cleanup_drag_dir(transfer_id: String) {
    ssh::sftp::drag::cleanup_drag_dir(&transfer_id);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // 单实例必须最先注册：否则第二个进程会先建好窗口和托盘再被拦下。
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            // 自启拉起的第二实例只做唤醒，不抢用户当前焦点。
            if !launched_for_autostart(argv) {
                show_main_window(app);
            }
        }))
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(window_state_flags())
                .build(),
        )
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .args(["--autostart"])
                .build(),
        )
        // 更新链路拆分：updater 负责检查与安装，process 负责安装后的重启。
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        // 更新失败时用系统浏览器打开 Releases 与代理镜像，由前端 openUrl 调用。
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            let local_root = app.path().app_local_data_dir()?;
            let db_location = data_dir::resolve_db_dir(&local_root, &config_dir);
            if let Some(warning) = &db_location.warning {
                eprintln!("[lightguard] {warning}");
            }

            std::fs::create_dir_all(&config_dir)?;
            ssh::sftp::drag::cleanup_stale_drag_dirs();
            #[cfg(windows)]
            {
                drag_out::handoff::cleanup_stale_placeholder_roots();
                let handoff = drag_out::HandoffRegistry::new();
                app.manage(handoff.clone());
                drag_out::pipe_server::spawn(handoff);
            }

            // 两个服务与命令层共用同一个实例：`Arc` 既交给 `manage`，也交给
            // `AppState` 保存，生命周期钩子与命令因此看到同一份状态。
            let db_state = db::DbState::new(&db_location.dir);
            let database = db_state.handle();
            app.manage(db_state);

            let alerts = alerts::AlertService::new(database, Some(app.handle().clone()));
            let guard = guard::GuardService::new();
            app.manage(alerts.clone());
            app.manage(guard.clone());
            app.manage(ssh::state::AppState::new(config_dir, alerts.clone(), guard));
            // 插件服务：安装目录与内置插件包来源均在本地数据目录与资源目录下。
            let plugin_builtin_dirs = plugins::runtime::builtin_dirs(app.handle());
            let plugin_service = std::sync::Arc::new(plugins::PluginService::new(
                &local_root,
                plugin_builtin_dirs,
            ));
            if let Err(error) = plugin_service.ensure_defaults() {
                eprintln!("[lightguard] {error}");
            }
            app.manage(plugins::runtime::PluginRuntime::new(plugin_service));
            // 更新命令层：在 db 与插件之后 manage，`new()` 里顺带安装 rustls ring provider。
            app.manage(updater::UpdateService::new());
            // 上一轮遗留的活跃告警在这里结清，并向前端广播一次角标。
            alerts.startup();

            // 主窗口配置为默认隐藏，这里显式恢复上次位置再决定是否露面：
            // 自启拉起时留在托盘，用户双击时钳制到可见显示器并聚焦。
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.restore_state(window_state_flags());
                // 先放上浅档品牌图标，避免启动瞬间闪回旧的构建期图标；
                // 前端挂载后会按控制台主题立即校正深/浅。
                let _ = window.set_icon(window_icon("light"));
                // 圆角与描边要在窗口露面之前设好；自启路径稍后从托盘打开也保留该外观。
                #[cfg(windows)]
                tune_window(&window);
                let autostart = launched_for_autostart(std::env::args());
                LAUNCHED_FOR_AUTOSTART.store(autostart, Ordering::SeqCst);
                if autostart {
                    let _ = window.hide();
                } else {
                    // 窗口保持隐藏，等前端挂载并同步好窗口底色后再由 app_ready 显示；
                    // 前端异常时用兜底定时器保证窗口仍能出现。
                    let handle = app.handle().clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_secs(5));
                        if !FRONTEND_READY.load(Ordering::SeqCst)
                            && !LAUNCHED_FOR_AUTOSTART.load(Ordering::SeqCst)
                        {
                            let fallback = handle.clone();
                            let _ = handle.run_on_main_thread(move || {
                                show_main_window(&fallback);
                            });
                        }
                    });
                }
            }
            setup_tray(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if CLOSE_BRIDGE_READY.load(Ordering::SeqCst) {
                    api.prevent_close();
                    // 关闭到托盘后窗口不再触发事件，主动落盘以保住最后一次位置。
                    let _ = window.app_handle().save_window_state(window_state_flags());
                    let _ = window.emit("lightguard://close-requested", ());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            alerts::commands::alerts_list,
            alerts::commands::alerts_ignore,
            alerts::commands::alerts_mute,
            alerts::notify::notify_test,
            ssh::commands::ssh_connect,
            ssh::commands::ssh_reconnect,
            ssh::commands::ssh_snapshot,
            ssh::commands::ssh_disconnect,
            ssh::commands::ssh_session_status,
            ssh::commands::ssh_save_credentials,
            ssh::commands::ssh_credential_status,
            ssh::commands::ssh_forget_credentials,
            ssh::commands::ssh_forget_host_key,
            ssh::commands::ssh_terminal_open,
            ssh::commands::ssh_terminal_write,
            ssh::commands::ssh_terminal_resize,
            ssh::commands::ssh_terminal_close,
            ssh::commands::ssh_reset_local_data,
            ssh::sftp::commands::sftp_home,
            ssh::sftp::commands::sftp_list,
            ssh::sftp::commands::sftp_stat,
            ssh::sftp::commands::sftp_preview_text,
            ssh::sftp::commands::sftp_preview_image,
            ssh::sftp::commands::sftp_download,
            ssh::sftp::commands::sftp_download_to,
            ssh::sftp::commands::pick_download_dir,
            ssh::sftp::commands::pick_upload_paths,
            classify_drag_paths,
            prepare_upload_dir,
            prepare_drag_out,
            drag_out_files,
            cleanup_drag_dir,
            drag_out::drag_out_capabilities,
            drag_out::start_drag_out,
            drag_out::cleanup_drag_handoff,
            ssh::sftp::commands::sftp_search,
            ssh::sftp::commands::sftp_transfer_cancel,
            db::commands::db_load,
            db::commands::db_write,
            guard::commands::write_execute,
            guard::commands::write_rollback,
            guard::commands::audit_list,
            docker::commands::docker_capabilities,
            docker::commands::docker_overview,
            docker::commands::docker_containers,
            docker::commands::docker_container_detail,
            docker::commands::docker_stats,
            docker::commands::docker_images,
            docker::commands::docker_image_export,
            docker::commands::docker_image_update,
            docker::commands::docker_pick_archive,
            docker::commands::docker_pick_directory,
            docker::commands::docker_registry_login,
            docker::commands::docker_registry_logout,
            docker::commands::docker_compose_projects,
            docker::commands::docker_compose_logs,
            docker::commands::docker_networks,
            docker::commands::docker_volumes,
            docker::commands::docker_registry_search,
            docker::commands::docker_registry_tags,
            docker::commands::docker_write_execute,
            docker::commands::docker_write_cancel,
            docker::commands::docker_sudo_status,
            docker::commands::docker_registry_config,
            docker::commands::docker_system_execute,
            docker::commands::docker_container_terminal_open,
            docker::commands::docker_container_logs,
            docker::commands::docker_container_logs_cancel,
            docker::commands::docker_container_files,
            docker::commands::docker_container_file,
            docker::commands::docker_container_export,
            updater::update_check,
            updater::update_download,
            updater::update_cancel,
            updater::update_defer,
            updater::update_install,
            app_quit,
            app_close_ready,
            app_ready,
            plugins::runtime::plugins_list,
            plugins::runtime::plugins_install_builtin,
            plugins::runtime::plugins_install_local,
            plugins::runtime::plugins_pick_package,
            plugins::runtime::plugins_set_enabled,
            plugins::runtime::plugins_uninstall,
            plugins::runtime::plugin_window_open,
            plugins::runtime::plugin_window_sync,
            plugins::runtime::plugin_window_theme,
            plugins::runtime::plugin_window_context,
            plugins::runtime::plugin_window_close,
            plugins::runtime::plugins_close_all,
            plugins::runtime::plugin_rpc_respond,
            set_app_icons,
            set_window_border_color,
        ])
        .run(tauri::generate_context!())
        .expect("error while running LightGuard");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_autostart_argument() {
        assert!(launched_for_autostart(["LightGuard.exe", "--autostart"]));
        assert!(!launched_for_autostart(["LightGuard.exe"]));
        assert!(!launched_for_autostart(["--autostart=1"]));
    }

    #[test]
    fn rect_intersection_requires_visible_overlap() {
        let monitor = (0, 0, 1920, 1080);
        assert!(rect_intersects((100, 100, 800, 600), monitor));
        assert!(rect_intersects((-100, -100, 800, 600), monitor));
        assert!(rect_intersects((1500, 900, 800, 600), monitor));
        assert!(!rect_intersects((1920, 0, 800, 600), monitor));
        assert!(!rect_intersects((0, 1081, 800, 600), monitor));
        assert!(rect_intersects((1920, 0, 800, 600), (1920, 0, 1920, 1080)));
    }

    #[test]
    fn embedded_icons_keep_the_expected_tier_background() {
        assert_eq!(WINDOW_ICON_LIGHT.len(), 128 * 128 * 4);
        assert_eq!(WINDOW_ICON_DARK.len(), 128 * 128 * 4);
        assert_eq!(TRAY_ICON_LIGHT.len(), 32 * 32 * 4);
        assert_eq!(TRAY_ICON_DARK.len(), 32 * 32 * 4);
        // 四角透明（圆角），圆角内的底色保持对应档位，同时守住 RGBA 通道顺序。
        assert_eq!(WINDOW_ICON_LIGHT[3], 0);
        assert_eq!(WINDOW_ICON_DARK[3], 0);
        assert_eq!(TRAY_ICON_LIGHT[3], 0);
        assert_eq!(TRAY_ICON_DARK[3], 0);
        let window_light_inner = 24 * 128 * 4 + 24 * 4;
        let window_dark_inner = 24 * 128 * 4 + 24 * 4;
        assert_near(&WINDOW_ICON_LIGHT[window_light_inner..window_light_inner + 4], [0xED, 0xD5, 0xAB, 0xFF]);
        assert_near(&WINDOW_ICON_DARK[window_dark_inner..window_dark_inner + 4], [0x1B, 0x2C, 0x4A, 0xFF]);
        let tray_light_inner = 6 * 32 * 4 + 6 * 4;
        let tray_dark_inner = 6 * 32 * 4 + 6 * 4;
        assert_near(&TRAY_ICON_LIGHT[tray_light_inner..tray_light_inner + 4], [0xED, 0xD5, 0xAB, 0xFF]);
        assert_near(&TRAY_ICON_DARK[tray_dark_inner..tray_dark_inner + 4], [0x1B, 0x2C, 0x4A, 0xFF]);
    }

    fn assert_near(actual: &[u8], expected: [u8; 4]) {
        assert_eq!(actual[3], expected[3]);
        for channel in 0..3 {
            let delta = (actual[channel] as i16 - expected[channel] as i16).abs();
            assert!(delta <= 4, "channel {channel} differs by {delta}");
        }
    }

    #[test]
    fn icon_images_use_the_matching_tier_and_size() {
        assert_eq!(window_icon("dark").width(), 128);
        assert_eq!(window_icon("light").width(), 128);
        assert_eq!(tray_icon("dark").width(), 32);
        assert_eq!(tray_icon("light").width(), 32);
        assert_eq!(window_icon("dark").rgba()[3], 0);
        assert_eq!(tray_icon("light").rgba()[3], 0);
        assert_near(&window_icon("light").rgba()[24 * 128 * 4 + 24 * 4..][..4], [0xED, 0xD5, 0xAB, 0xFF]);
        assert_near(&tray_icon("dark").rgba()[6 * 32 * 4 + 6 * 4..][..4], [0x1B, 0x2C, 0x4A, 0xFF]);
    }
}

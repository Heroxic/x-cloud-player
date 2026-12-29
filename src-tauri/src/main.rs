//! X网盘播放器 Windows 桌面壳入口

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod mpv;

use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State, WebviewWindow};
use xcp_core::{Core, InvokeRequest, InvokeResponse};

struct AppState {
    core: Arc<Core>,
    runtime_dir: PathBuf,
}

#[tauri::command]
fn core_invoke(command: String, payload: Value, state: State<AppState>) -> InvokeResponse {
    state.core.invoke(InvokeRequest { command, payload })
}

#[cfg(windows)]
#[tauri::command]
fn video_open(
    window: WebviewWindow,
    app: AppHandle,
    rect: mpv::VideoRect,
    url: String,
    cookie: String,
    start_position: f64,
    hwdec: bool,
    state: State<AppState>,
) -> Result<(), String> {
    log::info!("收到 video_open 命令");
    mpv::open(
        &window,
        app,
        &state.runtime_dir.join("libmpv-2.dll"),
        rect,
        &url,
        &cookie,
        start_position,
        hwdec,
    )
}

#[cfg(windows)]
#[tauri::command]
fn video_set_rect(window: WebviewWindow, rect: mpv::VideoRect) {
    mpv::set_rect(&window, rect)
}

#[cfg(windows)]
#[tauri::command]
fn video_control(action: String, value: Option<f64>) -> Result<(), String> {
    mpv::control(&action, value)
}

#[cfg(windows)]
#[tauri::command]
fn video_set_visible(visible: bool) {
    mpv::set_visible(visible)
}

#[cfg(windows)]
#[tauri::command]
fn video_close() {
    mpv::close()
}

/// 非 Windows 平台的占位实现：保持命令名一致，前端可正常调用但得到明确提示。
#[cfg(not(windows))]
#[derive(serde::Deserialize)]
pub struct VideoRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[cfg(not(windows))]
#[tauri::command]
fn video_open(
    _window: WebviewWindow,
    _app: AppHandle,
    _rect: VideoRect,
    _url: String,
    _cookie: String,
    _start_position: f64,
    _hwdec: bool,
) -> Result<(), String> {
    Err("视频播放当前仅支持 Windows 与 Android TV 版本".to_string())
}

#[cfg(not(windows))]
#[tauri::command]
fn video_set_rect(_window: WebviewWindow, _rect: VideoRect) {}

#[cfg(not(windows))]
#[tauri::command]
fn video_control(_action: String, _value: Option<f64>) -> Result<(), String> {
    Err("视频播放当前仅支持 Windows 与 Android TV 版本".to_string())
}

#[cfg(not(windows))]
#[tauri::command]
fn video_set_visible(_visible: bool) {}

#[cfg(not(windows))]
#[tauri::command]
fn video_close() {}

#[tauri::command]
fn read_log(state: State<AppState>, lines: Option<usize>) -> String {
    let log_dir = state.core.data_dir.join("logs");
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let path = log_dir.join(format!("xcp_{today}.log"));
    let content = std::fs::read_to_string(path).unwrap_or_default();
    let n = lines.unwrap_or(200);
    let all: Vec<&str> = content.lines().collect();
    all.iter().rev().take(n).rev().cloned().collect::<Vec<_>>().join("\n")
}

fn init_logging(data_dir: &PathBuf) {
    let log_dir = data_dir.join("logs");
    let _ = std::fs::create_dir_all(&log_dir);
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_dir.join(format!("xcp_{today}.log")))
        .expect("log file");
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .target(env_logger::Target::Pipe(Box::new(file)))
        .format_timestamp_millis()
        .init();
}

fn runtime_dir() -> PathBuf {
    // 开发模式：src-tauri/runtime；打包后：exe 同级 runtime
    let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("runtime");
    if dev.exists() {
        return dev;
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("runtime")))
        .unwrap_or_default()
}

fn main() {
    #[cfg(windows)]
    let data_dir = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("XCloudPlayer");
    #[cfg(not(windows))]
    let data_dir = std::env::var("HOME")
        .map(|h| PathBuf::from(h).join("Library").join("Application Support").join("XCloudPlayer"))
        .unwrap_or_else(|_| std::env::temp_dir().join("XCloudPlayer"));
    let _ = std::fs::create_dir_all(&data_dir);
    init_logging(&data_dir);
    // 企业网络对 CDN 的 DNS 拦截/证书替换是间歇性的；检测到本机代理时全局启用，
    // reqwest（系统代理走 env）与 mpv 内的 libcurl 都会读取这些环境变量。
    xcp_core::net::apply_to_process_env();

    let runtime_dir = runtime_dir();
    log::info!("X网盘播放器启动, data_dir={data_dir:?}, runtime_dir={runtime_dir:?}");

    let core = Core::new(data_dir, Some(runtime_dir.clone())).expect("核心初始化失败");

    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(AppState { core, runtime_dir })
        .invoke_handler(tauri::generate_handler![
            core_invoke,
            read_log,
            video_open,
            video_set_rect,
            video_control,
            video_set_visible,
            video_close,
        ]);

    builder = builder.setup(|app| {
        // #region debug-point B:local-render-probe
        #[cfg(all(windows, debug_assertions))]
        if let Ok(url) = std::env::var("XCP_TEST_VIDEO_URL") {
            let state = app.state::<AppState>();
            let window = app.get_webview_window("main").expect("主窗口");
            mpv::open(
                &window,
                app.handle().clone(),
                &state.runtime_dir.join("libmpv-2.dll"),
                mpv::VideoRect { x: 0.0, y: 64.0, width: 1280.0, height: 600.0 },
                &url,
                "",
                0.0,
                false,
            )?;
        }
        // #endregion
        // 启动时自动执行一次增量刷新（可在设置中关闭）
        let state = app.state::<AppState>();
        let core = state.inner().core.clone();
        if core.db.get_setting("auto_incremental_on_start").as_deref() != Some("false") && core.quark.is_logged_in() {
            let runtime = core.runtime.clone();
            runtime.spawn(async move {
                log::info!("启动自动增量刷新");
                let result = core.scanner.scan(&core.quark, &core.db, xcp_core::library::RefreshMode::Incremental).await;
                if let Err(e) = &result {
                    log::warn!("启动增量刷新失败: {e}");
                }
                if result.is_ok() {
                    let _ = xcp_core::cover::generate_missing_covers(
                        &core.quark,
                        &core.db,
                        &core.ffmpeg_path(),
                        &core.cover_dir(),
                        50,
                    )
                    .await;
                }
            });
        }
        Ok(())
    });

    builder
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|_app, event| {
            if let tauri::RunEvent::ExitRequested { .. } = event {
                #[cfg(windows)]
                mpv::close();
            }
        });
}

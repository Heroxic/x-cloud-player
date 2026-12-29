//! libmpv 动态加载与原生视频子窗口管理
//!
//! mpv 渲染到覆盖在 WebView 视频区域的子 HWND 上，控制条由前端
//! 在视频区域之外渲染，保证 UI 与电视端完全一致。

#![cfg(windows)]

use libloading::Library;
use parking_lot::Mutex;
use serde::Deserialize;
use std::ffi::{c_char, c_double, c_int, c_void, CStr, CString};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use tauri::{AppHandle, Emitter, WebviewWindow};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

// ---------------- libmpv FFI ----------------

pub enum MpvHandle {}

type FnCreate = unsafe extern "C" fn() -> *mut MpvHandle;
type FnSetOptionString = unsafe extern "C" fn(*mut MpvHandle, *const c_char, *const c_char) -> c_int;
type FnInitialize = unsafe extern "C" fn(*mut MpvHandle) -> c_int;
type FnCommand = unsafe extern "C" fn(*mut MpvHandle, *const *const c_char) -> c_int;
type FnSetPropertyString = unsafe extern "C" fn(*mut MpvHandle, *const c_char, *const c_char) -> c_int;
type FnObserveProperty = unsafe extern "C" fn(*mut MpvHandle, u64, *const c_char, c_int) -> c_int;
type FnWaitEvent = unsafe extern "C" fn(*mut MpvHandle, c_double) -> *mut MpvEvent;
type FnDestroy = unsafe extern "C" fn(*mut MpvHandle);
type FnRequestLogMessages = unsafe extern "C" fn(*mut MpvHandle, *const c_char) -> c_int;

#[repr(C)]
pub struct MpvEvent {
    pub event_id: c_int,
    pub error: c_int,
    pub reply_userdata: u64,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct MpvEventProperty {
    pub name: *const c_char,
    pub format: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct MpvEventEndFile {
    pub reason: c_int,
    pub error: c_int,
    pub playlist_entry_id: i64,
    pub playlist_insert_id: i64,
    pub playlist_insert_num_entries: c_int,
}

#[repr(C)]
pub struct MpvEventLogMessage {
    pub prefix: *const c_char,
    pub level: *const c_char,
    pub text: *const c_char,
    pub log_level: c_int,
}

const MPV_FORMAT_FLAG: c_int = 3;
const MPV_FORMAT_INT64: c_int = 4;
const MPV_FORMAT_DOUBLE: c_int = 5;
const MPV_EVENT_SHUTDOWN: c_int = 1;
const MPV_EVENT_LOG_MESSAGE: c_int = 2;
const MPV_EVENT_END_FILE: c_int = 7;
const MPV_EVENT_FILE_LOADED: c_int = 8;
const MPV_EVENT_PROPERTY_CHANGE: c_int = 22;

pub struct MpvApi {
    _lib: Library,
    pub create: FnCreate,
    pub set_option_string: FnSetOptionString,
    pub initialize: FnInitialize,
    pub command: FnCommand,
    pub set_property_string: FnSetPropertyString,
    pub observe_property: FnObserveProperty,
    pub wait_event: FnWaitEvent,
    pub destroy: FnDestroy,
    pub request_log_messages: FnRequestLogMessages,
}

impl MpvApi {
    pub fn load(dll_path: &std::path::Path) -> Result<Arc<Self>, String> {
        unsafe {
            let lib = Library::new(dll_path).map_err(|e| format!("加载 libmpv-2.dll 失败: {e}"))?;
            macro_rules! sym {
                ($name:literal, $ty:ty) => {
                    *lib.get::<$ty>(concat!($name, "\0").as_bytes())
                        .map_err(|e| format!("缺少符号 {}: {e}", $name))?
                };
            }
            Ok(Arc::new(Self {
                create: sym!("mpv_create", FnCreate),
                set_option_string: sym!("mpv_set_option_string", FnSetOptionString),
                initialize: sym!("mpv_initialize", FnInitialize),
                command: sym!("mpv_command", FnCommand),
                set_property_string: sym!("mpv_set_property_string", FnSetPropertyString),
                observe_property: sym!("mpv_observe_property", FnObserveProperty),
                wait_event: sym!("mpv_wait_event", FnWaitEvent),
                destroy: sym!("mpv_destroy", FnDestroy),
                request_log_messages: sym!("mpv_request_log_messages", FnRequestLogMessages),
                _lib: lib,
            }))
        }
    }
}

// ---------------- 视频会话 ----------------

pub struct VideoSession {
    api: Arc<MpvApi>,
    handle: *mut MpvHandle,
    hwnd: HWND,
    stop: Arc<AtomicBool>,
    event_thread: Option<JoinHandle<()>>,
}

unsafe impl Send for VideoSession {}
unsafe impl Sync for VideoSession {}

static VIDEO: Mutex<Option<VideoSession>> = Mutex::new(None);

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct VideoRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

unsafe extern "system" fn video_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn create_video_window(parent: HWND, rect: &VideoRect, scale: f64) -> Result<HWND, String> {
    unsafe {
        let class_name: Vec<u16> = "XcpVideoWindow\0".encode_utf16().collect();
        let hinstance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let wc = WNDCLASSW {
            lpfnWndProc: Some(video_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            hbrBackground: Default::default(),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            PCWSTR(class_name.as_ptr()),
            PCWSTR::null(),
            WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
            (rect.x * scale) as i32,
            (rect.y * scale) as i32,
            (rect.width * scale).max(1.0) as i32,
            (rect.height * scale).max(1.0) as i32,
            parent,
            None,
            hinstance,
            None,
        );
        hwnd.map_err(|e| e.to_string())
    }
}

fn set_option(api: &MpvApi, handle: *mut MpvHandle, key: &str, value: &str) {
    let k = CString::new(key).unwrap();
    let v = CString::new(value).unwrap();
    unsafe {
        let rc = (api.set_option_string)(handle, k.as_ptr(), v.as_ptr());
        if rc < 0 {
            log::warn!("mpv 设置选项失败 key={key} rc={rc}");
        }
    }
}

fn set_property(api: &MpvApi, handle: *mut MpvHandle, key: &str, value: &str) {
    let k = CString::new(key).unwrap();
    let v = CString::new(value).unwrap();
    unsafe {
        let rc = (api.set_property_string)(handle, k.as_ptr(), v.as_ptr());
        if rc < 0 {
            log::warn!("mpv 设置属性失败 key={key} rc={rc}");
        }
    }
}

fn command(api: &MpvApi, handle: *mut MpvHandle, args: &[&str]) {
    let cstrings: Vec<CString> = args.iter().map(|a| CString::new(*a).unwrap()).collect();
    let mut ptrs: Vec<*const c_char> = cstrings.iter().map(|c| c.as_ptr()).collect();
    ptrs.push(std::ptr::null());
    unsafe {
        let rc = (api.command)(handle, ptrs.as_ptr());
        if rc < 0 {
            log::warn!("mpv 命令失败 args={args:?} rc={rc}");
        }
    }
}

pub fn open(
    window: &WebviewWindow,
    app: AppHandle,
    dll_path: &std::path::Path,
    rect: VideoRect,
    url: &str,
    cookie: &str,
    start_position: f64,
    hwdec: bool,
) -> Result<(), String> {
    close(); // 同时只允许一个播放会话
    log::info!("打开播放会话 start={start_position:.1} hwdec={hwdec} rect={rect:?}");

    let api = MpvApi::load(dll_path)?;
    let scale = window.scale_factor().unwrap_or(1.0);
    let parent = HWND(window.hwnd().map_err(|e| e.to_string())?.0 as *mut c_void);
    let hwnd = create_video_window(parent, &rect, scale)?;

    unsafe {
        let handle = (api.create)();
        if handle.is_null() {
            return Err("mpv_create 失败".into());
        }
        // #region debug-point B:mpv-native-log
        let level = CString::new("debug").unwrap();
        (api.request_log_messages)(handle, level.as_ptr());
        // #endregion
        set_option(&api, handle, "wid", &(hwnd.0 as isize as i64).to_string());
        set_option(&api, handle, "hwdec", if hwdec { "auto-safe" } else { "no" });
        set_option(&api, handle, "vo", "gpu");
        set_option(&api, handle, "keep-open", "yes");
        set_option(&api, handle, "osc", "no");
        set_option(&api, handle, "osd-bar", "no");
        set_option(&api, handle, "input-default-bindings", "no");
        set_option(&api, handle, "input-vo-keyboard", "no");
        set_option(&api, handle, "input-cursor", "no");
        set_option(&api, handle, "cache", "yes");
        // 企业网络常见 TLS 中间人（安全网关替换证书）会让 mpv 默认证书校验失败，
        // 直链/转码流将全部打不开；与封面 ffmpeg 的 -tls_verify 0 保持一致策略。
        set_option(&api, handle, "tls-verify", "no");
        set_option(&api, handle, "user-agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) quark-cloud-drive/2.5.20 Channel/pckk_other_ch");
        set_option(&api, handle, "demuxer-max-bytes", "256MiB");
        set_option(&api, handle, "demuxer-max-back-bytes", "128MiB");

        let rc = (api.initialize)(handle);
        if rc < 0 {
            (api.destroy)(handle);
            return Err(format!("mpv_initialize 失败: {rc}"));
        }

        if !cookie.is_empty() {
            set_property(
                &api,
                handle,
                "http-header-fields",
                &format!("Cookie: {cookie},Referer: https://pan.quark.cn/"),
            );
        }
        if start_position > 1.0 {
            set_property(&api, handle, "start", &start_position.to_string());
        }

        for (name, fmt) in [
            ("time-pos", MPV_FORMAT_DOUBLE),
            ("duration", MPV_FORMAT_DOUBLE),
            ("pause", MPV_FORMAT_FLAG),
            ("eof-reached", MPV_FORMAT_FLAG),
            // 缓冲状态与网速：用于在盖住 WebView 的原生子窗口上显示加载提示
            ("paused-for-cache", MPV_FORMAT_FLAG),
            ("cache-speed", MPV_FORMAT_INT64),
            ("speed", MPV_FORMAT_DOUBLE),
            ("volume", MPV_FORMAT_DOUBLE),
            // #region debug-point B:video-dimensions
            ("width", MPV_FORMAT_DOUBLE),
            ("height", MPV_FORMAT_DOUBLE),
            // #endregion
        ] {
            let cname = CString::new(name).unwrap();
            (api.observe_property)(handle, 0, cname.as_ptr(), fmt);
        }

        // #region debug-point B:native-window-state
        let _ = app.emit("video-event", serde_json::json!({ "type": "property", "name": "native-visible", "value": IsWindowVisible(hwnd).as_bool() }));
        let _ = app.emit("video-event", serde_json::json!({ "type": "property", "name": "native-width", "value": (rect.width * scale).max(1.0) }));
        let _ = app.emit("video-event", serde_json::json!({ "type": "property", "name": "native-height", "value": (rect.height * scale).max(1.0) }));
        // #endregion
        command(&api, handle, &["loadfile", url]);
        // WebView2 的 D3D 子窗口会盖住后创建的视频窗口，播放前必须显式提升 Z 序。
        let _ = SetWindowPos(hwnd, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        log::info!("mpv loadfile 已提交，url_length={}", url.len());

        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let api_clone = Arc::clone(&api);
        // libmpv 允许控制线程与事件线程共享同一 handle。
        let event_handle = handle as usize;
        let event_thread = std::thread::spawn(move || {
            // 缓冲 OSD 节流状态（事件线程内局部变量）：进入缓冲后按 ≥500ms 间隔刷新提示
            let mut osd_buffering = false;
            let mut last_osd_ms: i128 = 0;
            loop {
                if stop_flag.load(Ordering::Relaxed) {
                    break;
                }
                let event = (api_clone.wait_event)(event_handle as *mut MpvHandle, 0.25);
                if event.is_null() {
                    if stop_flag.load(Ordering::Relaxed) {
                        break;
                    }
                    continue;
                }
                let ev = &*event;
                match ev.event_id {
                    MPV_EVENT_SHUTDOWN => break,
                    // #region debug-point B:mpv-native-log
                    MPV_EVENT_LOG_MESSAGE if !ev.data.is_null() => {
                        let msg = &*(ev.data as *const MpvEventLogMessage);
                        if !msg.prefix.is_null() && !msg.text.is_null() {
                            let prefix = CStr::from_ptr(msg.prefix).to_string_lossy();
                            let text = CStr::from_ptr(msg.text).to_string_lossy();
                            log::info!("mpv native [{prefix}] {text}");
                        }
                    }
                    // #endregion
                    MPV_EVENT_PROPERTY_CHANGE => {
                        let prop = &*(ev.data as *const MpvEventProperty);
                        if prop.name.is_null() || prop.data.is_null() {
                            continue;
                        }
                        let name = std::ffi::CStr::from_ptr(prop.name).to_string_lossy().to_string();
                        let value = match prop.format {
                            MPV_FORMAT_DOUBLE => serde_json::json!(*(prop.data as *const c_double)),
                            MPV_FORMAT_FLAG => serde_json::json!(*(prop.data as *const c_int) != 0),
                            MPV_FORMAT_INT64 => serde_json::json!(*(prop.data as *const i64)),
                            _ => continue,
                        };
                        let _ = app.emit("video-event", serde_json::json!({
                            "type": "property", "name": name, "value": value,
                        }));
                        // 缓冲 OSD：原生子窗口盖住 WebView，Vue 浮层在视频矩形内不可见，
                        // 只能用 mpv show-text 在画面上提示加载状态（≥500ms 节流）。
                        let now_ms = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_millis() as i128)
                            .unwrap_or(0);
                        if name == "paused-for-cache" {
                            osd_buffering = value.as_bool().unwrap_or(false);
                            if osd_buffering {
                                // 刚进入缓冲立即提示一次（同样受节流约束）
                                if now_ms - last_osd_ms >= 500 {
                                    last_osd_ms = now_ms;
                                    command(&api_clone, event_handle as *mut MpvHandle, &["show-text", "加载中…", "1200"]);
                                }
                            } else {
                                // 缓冲恢复后立即清除提示，并重置节流计时
                                last_osd_ms = 0;
                                command(&api_clone, event_handle as *mut MpvHandle, &["show-text", "", "100"]);
                            }
                        } else if name == "cache-speed" && osd_buffering && now_ms - last_osd_ms >= 500 {
                            last_osd_ms = now_ms;
                            let speed = value.as_i64().unwrap_or(0);
                            let text = if speed > 0 {
                                format!("加载中 {:.1} MB/s", speed as f64 / 1048576.0)
                            } else {
                                "加载中…".to_string()
                            };
                            command(&api_clone, event_handle as *mut MpvHandle, &["show-text", text.as_str(), "1200"]);
                        }
                    }
                    MPV_EVENT_FILE_LOADED => {
                        log::info!("mpv 文件加载完成");
                    }
                    MPV_EVENT_END_FILE => {
                        let end = &*(ev.data as *const MpvEventEndFile);
                        log::warn!("mpv 播放结束 reason={} error={}", end.reason, end.error);
                        let _ = app.emit("video-event", serde_json::json!({
                            "type": "end", "reason": end.reason, "error": end.error,
                        }));
                    }
                    _ => {}
                }
            }
        });

        *VIDEO.lock() = Some(VideoSession { api, handle, hwnd, stop, event_thread: Some(event_thread) });
    }
    Ok(())
}

pub fn set_rect(window: &WebviewWindow, rect: VideoRect) {
    let guard = VIDEO.lock();
    if let Some(session) = guard.as_ref() {
        let scale = window.scale_factor().unwrap_or(1.0);
        unsafe {
            let _ = SetWindowPos(
                session.hwnd,
                HWND_TOP,
                (rect.x * scale) as i32,
                (rect.y * scale) as i32,
                (rect.width * scale).max(1.0) as i32,
                (rect.height * scale).max(1.0) as i32,
                Default::default(),
            );
        }
    }
}

pub fn set_visible(visible: bool) {
    let guard = VIDEO.lock();
    if let Some(session) = guard.as_ref() {
        unsafe {
            let _ = ShowWindow(session.hwnd, if visible { SW_SHOW } else { SW_HIDE });
        }
    }
}

pub fn control(action: &str, value: Option<f64>) -> Result<(), String> {
    let guard = VIDEO.lock();
    let session = guard.as_ref().ok_or("没有正在播放的视频")?;
    let api = &session.api;
    let handle = session.handle;
    match action {
        "toggle" => command(api, handle, &["cycle", "pause"]),
        "pause" => set_property(api, handle, "pause", "yes"),
        "resume" => set_property(api, handle, "pause", "no"),
        "seek" => {
            let v = value.unwrap_or(0.0).max(0.0).to_string();
            command(api, handle, &["seek", &v, "absolute"]);
        }
        "seek_rel" => {
            let v = value.unwrap_or(0.0).to_string();
            command(api, handle, &["seek", &v, "relative"]);
        }
        "speed" => set_property(api, handle, "speed", &value.unwrap_or(1.0).clamp(0.25, 4.0).to_string()),
        "volume" => set_property(api, handle, "volume", &value.unwrap_or(100.0).clamp(0.0, 130.0).to_string()),
        _ => return Err(format!("未知播放控制: {action}")),
    }
    Ok(())
}

pub fn close() {
    let session = VIDEO.lock().take();
    if let Some(mut session) = session {
        session.stop.store(true, Ordering::Relaxed);
        // 先让事件线程退出，再销毁 mpv handle，避免等待中的线程访问已释放内存。
        command(&session.api, session.handle, &["quit"]);
        if let Some(thread) = session.event_thread.take() {
            let _ = thread.join();
        }
        unsafe {
            (session.api.destroy)(session.handle);
            let _ = DestroyWindow(session.hwnd);
        }
        log::info!("mpv 播放会话已安全关闭");
    }
}

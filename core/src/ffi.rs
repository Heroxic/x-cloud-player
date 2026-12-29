//! Android JNI 桥：Kotlin 通过两个 native 方法使用 Rust 核心
//!
//! 前端统一 invoke 协议不变，TV 壳只需实现
//! `RustBridge.nativeInit(dataDir)` 与 `RustBridge.nativeInvoke(json)`。

#![cfg(target_os = "android")]

use crate::{Core, InvokeRequest};
use jni::objects::{JClass, JString};
use jni::sys::jstring;
use jni::JNIEnv;
use once_cell::sync::OnceCell;
use std::path::PathBuf;
use std::sync::Arc;

static CORE: OnceCell<Arc<Core>> = OnceCell::new();

fn init_logging(data_dir: &std::path::Path) {
    let log_dir = data_dir.join("logs");
    let _ = std::fs::create_dir_all(&log_dir);
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    if let Ok(file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_dir.join(format!("xcp_{today}.log")))
    {
        let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
            .target(env_logger::Target::Pipe(Box::new(file)))
            .format_timestamp_millis()
            .try_init();
    }
}

#[no_mangle]
pub extern "system" fn Java_com_xcloud_player_RustBridge_nativeInit(
    mut env: JNIEnv,
    _class: JClass,
    data_dir: JString,
) {
    let dir: String = match env.get_string(&data_dir) {
        Ok(s) => s.into(),
        Err(_) => return,
    };
    let path = PathBuf::from(dir);
    init_logging(&path);
    let _ = CORE.set(Core::new(path, None).expect("核心初始化失败"));
    log::info!("X网盘播放器 TV 端核心初始化完成");
}

#[no_mangle]
pub extern "system" fn Java_com_xcloud_player_RustBridge_nativeInvoke(
    mut env: JNIEnv,
    _class: JClass,
    request: JString,
) -> jstring {
    let req_json: String = match env.get_string(&request) {
        Ok(s) => s.into(),
        Err(_) => return std::ptr::null_mut(),
    };
    let core = match CORE.get() {
        Some(c) => c,
        None => {
            let msg = r#"{"ok":false,"data":null,"error":"核心未初始化"}"#;
            return env.new_string(msg).unwrap().into_raw();
        }
    };
    let response = match serde_json::from_str::<InvokeRequest>(&req_json) {
        Ok(req) => core.invoke(req),
        Err(e) => crate::InvokeResponse {
            ok: false,
            data: serde_json::Value::Null,
            error: Some(format!("请求解析失败: {e}")),
        },
    };
    let out = serde_json::to_string(&response).unwrap_or_else(|_| "{}".into());
    env.new_string(out).unwrap().into_raw()
}

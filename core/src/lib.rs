//! X网盘播放器共享核心库
//!
//! 负责夸克网盘接入（扫码登录、文件检索、播放地址）、媒体库归类、
//! 封面生成、播放进度与最近观看。Windows(Tauri) 与 Android TV 壳
//! 通过统一的 JSON invoke 接口调用，保证双端行为一致。

pub mod classify;
pub mod cover;
pub mod db;
pub mod ffi;
pub mod library;
pub mod net;
pub mod quark;
pub mod tmdb;

mod invoke;

pub use invoke::{Core, InvokeRequest, InvokeResponse};

/// 库内统一错误类型
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("网络请求失败: {0}")]
    Network(#[from] reqwest::Error),
    #[error("数据库错误: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("未登录或登录已过期")]
    NotLoggedIn,
    #[error("夸克接口返回错误: code={code}, msg={msg}")]
    QuarkApi { code: i64, msg: String },
    #[error("参数错误: {0}")]
    BadRequest(String),
    #[error("内部错误: {0}")]
    Internal(String),
}

impl serde::Serialize for CoreError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

pub type CoreResult<T> = Result<T, CoreError>;

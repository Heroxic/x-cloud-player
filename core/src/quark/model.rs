//! 夸克接口数据模型

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QrSession {
    /// 二维码内容（前端渲染为二维码图片）
    pub qr_content: String,
    /// 轮询 token
    pub token: String,
    /// 建议过期秒数
    pub expires_in: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum QrStatus {
    /// 等待扫码
    Pending,
    /// 已扫码待确认
    Scanned,
    /// 已确认，登录成功
    Confirmed,
    /// 二维码已过期
    Expired,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QrPollResult {
    pub status: QrStatus,
    /// 登录成功时的 Cookie 字符串
    pub cookie: Option<String>,
    pub nickname: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuarkFile {
    pub fid: String,
    pub pdir_fid: String,
    pub name: String,
    pub size: i64,
    /// 是否为目录
    pub dir: bool,
    /// 服务端更新时间（毫秒）
    pub modified_at: i64,
    /// 视频时长（秒，夸克部分列表会返回）
    pub duration: f64,
    /// 夸克文件分类：1 表示视频
    pub category: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaySource {
    /// 可直接用于播放器的地址（m3u8 或 mp4）
    pub url: String,
    /// normal/low/high/super/2k/4k 或 original
    pub resolution: String,
    /// 请求时需携带的 Cookie（夸克 CDN 鉴权）
    pub cookie: String,
    pub is_original: bool,
}

/// 播放画质目录：当前源 + 全部可选源
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayCatalog {
    /// 本次开播使用的源（遵守 prefer_original 与回退顺序）
    pub current: PlaySource,
    /// 全部可切换的画质源（含原画，按清晰度排序）
    pub sources: Vec<PlaySource>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountInfo {
    pub nickname: String,
    pub avatar: Option<String>,
    pub is_member: bool,
}

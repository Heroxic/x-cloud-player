//! 统一 JSON 调用层：Tauri 命令与 Android JNI 共用同一组指令
//!
//! 前端 / Kotlin 只面对 `{ command, payload }` 一个协议，新增能力时
//! 双端自动获得，无需分别编写绑定代码。

use crate::cover::{backfill_album_covers, generate_missing_covers};
use crate::db::Db;
use crate::library::{RefreshMode, ScanStatus, Scanner};
use crate::quark::{AccountInfo, QuarkClient};
use crate::{tmdb, CoreError, CoreResult};
use chrono::Utc;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::runtime::Runtime;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvokeRequest {
    pub command: String,
    #[serde(default)]
    pub payload: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvokeResponse {
    pub ok: bool,
    pub data: Value,
    pub error: Option<String>,
}

impl InvokeResponse {
    fn ok(data: Value) -> Self {
        Self { ok: true, data, error: None }
    }
    fn err(e: CoreError) -> Self {
        Self { ok: false, data: Value::Null, error: Some(e.to_string()) }
    }
}

pub struct Core {
    pub data_dir: PathBuf,
    pub runtime_dir: Option<PathBuf>,
    pub db: Arc<Db>,
    pub quark: Arc<QuarkClient>,
    pub scanner: Arc<Scanner>,
    pub runtime: Arc<Runtime>,
}

impl Core {
    pub fn new(data_dir: PathBuf, runtime_dir: Option<PathBuf>) -> CoreResult<Arc<Self>> {
        std::fs::create_dir_all(&data_dir).map_err(|e| CoreError::Internal(e.to_string()))?;
        let db = Arc::new(Db::open(&data_dir.join("library.db"))?);
        let quark = Arc::new(QuarkClient::new());

        // 启动时恢复本机保存的 Cookie
        if let Ok(cookie) = std::fs::read_to_string(data_dir.join("secure").join("cookie.txt")) {
            if !cookie.trim().is_empty() {
                quark.set_cookie(Some(cookie.trim().to_string()));
            }
        }

        let runtime = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(4)
                .enable_all()
                .build()
                .map_err(|e| CoreError::Internal(e.to_string()))?,
        );

        Ok(Arc::new(Self {
            data_dir,
            runtime_dir,
            db,
            quark,
            scanner: Arc::new(Scanner::new()),
            runtime,
        }))
    }

    pub fn cover_dir(&self) -> PathBuf {
        self.data_dir.join("covers")
    }

    pub fn ffmpeg_path(&self) -> PathBuf {
        // 优先使用随应用附带的 ffmpeg，其次尝试 PATH
        if let Some(dir) = &self.runtime_dir {
            let bundled = dir.join("ffmpeg.exe");
            if bundled.exists() {
                return bundled;
            }
        }
        PathBuf::from("ffmpeg")
    }

    fn save_cookie(&self, cookie: &str) {
        self.quark.set_cookie(Some(cookie.to_string()));
        let dir = self.data_dir.join("secure");
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("cookie.txt"), cookie);
    }

    fn payload<T: DeserializeOwned>(&self, payload: &Value) -> CoreResult<T> {
        serde_json::from_value(payload.clone()).map_err(|e| CoreError::BadRequest(e.to_string()))
    }

    /// 同步命令入口（内部按需 block_on / spawn）
    pub fn invoke(self: &Arc<Self>, req: InvokeRequest) -> InvokeResponse {
        let cmd = req.command.clone();
        let core = Arc::clone(self);
        let payload = req.payload;
        let result = core.runtime.clone().block_on(async move {
            core.dispatch(&cmd, payload).await
        });
        match result {
            Ok(v) => InvokeResponse::ok(v),
            Err(e) => InvokeResponse::err(e),
        }
    }

    async fn dispatch(self: &Arc<Self>, cmd: &str, payload: Value) -> CoreResult<Value> {
        match cmd {
            // ---------- 登录与账号 ----------
            "auth.qr_create" => Ok(json!(self.quark.qr_create().await?)),
            "auth.qr_poll" => {
                #[derive(Deserialize)]
                struct P { token: String }
                let p: P = self.payload(&payload)?;
                let result = self.quark.qr_poll(&p.token).await?;
                if let Some(cookie) = &result.cookie {
                    self.save_cookie(cookie);
                }
                Ok(json!(result))
            }
            "auth.status" => Ok(json!({
                "logged_in": self.quark.is_logged_in(),
            })),
            "auth.logout" => {
                self.quark.set_cookie(None);
                let _ = std::fs::remove_file(self.data_dir.join("secure").join("cookie.txt"));
                Ok(json!({}))
            }
            "account.info" => {
                let info: AccountInfo = self.quark.account_info().await?;
                Ok(json!(info))
            }

            // ---------- 媒体库 ----------
            "library.refresh" => {
                #[derive(Deserialize)]
                struct P { mode: RefreshMode }
                let p: P = self.payload(&payload)?;
                let core = Arc::clone(self);
                self.runtime.spawn(async move {
                    let result = core.scanner.scan(&core.quark, &core.db, p.mode).await;
                    if let Err(e) = &result {
                        log::error!("扫描失败: {e}");
                    }
                    if result.is_ok() {
                        if p.mode == RefreshMode::Full {
                            let _ = core.db.reset_generated_metadata();
                        }
                        // TV 端无 ffmpeg，封面由 Android 原生 MediaMetadataRetriever 生成
                        #[cfg(not(target_os = "android"))]
                        let cover_limit = if p.mode == RefreshMode::Full { i64::MAX as usize } else { 50 };
                        #[cfg(not(target_os = "android"))]
                        let _ = generate_missing_covers(&core.quark, &core.db, &core.ffmpeg_path(), &core.cover_dir(), cover_limit).await;
                        if core.db.get_setting("tmdb_enabled").as_deref() == Some("true") {
                            let _ = core.enrich_all_tmdb().await;
                        }
                    }
                });
                Ok(json!({ "started": true }))
            }
            "library.scan_status" => {
                let status: ScanStatus = self.scanner.status.lock().await.clone();
                Ok(json!(status))
            }
            "library.cancel_scan" => {
                self.scanner.cancel();
                Ok(json!({}))
            }
            "library.albums" => Ok(json!(self.db.list_albums()?)),
            "library.episodes" => {
                #[derive(Deserialize)]
                struct P { album_id: i64 }
                let p: P = self.payload(&payload)?;
                Ok(json!(self.db.list_episodes(p.album_id)?))
            }
            "library.recent" => {
                #[derive(Deserialize)]
                struct P { limit: Option<usize> }
                let p: P = self.payload(&payload)?;
                Ok(json!(self.db.recent(p.limit.unwrap_or(30))?))
            }
            "library.remove_recent" => {
                #[derive(Deserialize)]
                struct P { fid: String }
                let p: P = self.payload(&payload)?;
                self.db.remove_recent(&p.fid)?;
                Ok(json!({}))
            }
            "library.images" => Ok(json!({ "images": self.db.list_images()? })),
            "image.open" => {
                #[derive(Deserialize)]
                struct P { fid: String }
                let p: P = self.payload(&payload)?;
                let ext = self
                    .db
                    .file_name(&p.fid)?
                    .and_then(|name| name.rsplit_once('.').map(|(_, e)| e.to_lowercase()))
                    .filter(|e| ["jpg", "jpeg", "png", "gif", "webp", "bmp", "heic", "heif"].contains(&e.as_str()))
                    .unwrap_or_else(|| "jpg".into());
                let out = self.data_dir.join("cache").join("images").join(format!("{}.{}", p.fid, ext));
                // 已缓存直接复用：列表缩略图与查看器共用同一份本地文件
                let local = if out.exists() {
                    out
                } else {
                    self.quark.download_to_file(&p.fid, &out).await?
                };
                Ok(json!({ "local_path": local.to_string_lossy() }))
            }
            "library.generate_covers" => {
                #[derive(Deserialize)]
                struct P { limit: Option<usize> }
                let p: P = self.payload(&payload)?;
                self.db.reset_failed_covers()?;
                let core = Arc::clone(self);
                self.runtime.spawn(async move {
                    let _ = generate_missing_covers(&core.quark, &core.db, &core.ffmpeg_path(), &core.cover_dir(), p.limit.unwrap_or(50)).await;
                });
                Ok(json!({ "started": true }))
            }
            // TV 端原生截帧配套命令
            "library.pending_covers" => {
                #[derive(Deserialize)]
                struct P { limit: Option<usize> }
                let p: P = self.payload(&payload)?;
                Ok(json!(self.db.episodes_without_cover(p.limit.unwrap_or(50))?))
            }
            "library.set_cover" => {
                #[derive(Deserialize)]
                struct P { fid: String, path: String }
                let p: P = self.payload(&payload)?;
                self.db.set_episode_cover(&p.fid, &p.path)?;
                backfill_album_covers(&self.db)?;
                Ok(json!({}))
            }

            // ---------- 播放 ----------
            "player.play_source" => {
                #[derive(Deserialize)]
                struct P { fid: String, prefer_original: Option<bool> }
                let p: P = self.payload(&payload)?;
                let prefer = p.prefer_original.unwrap_or_else(|| {
                    self.db.get_setting("prefer_original").as_deref() != Some("false")
                });
                Ok(json!(self.quark.play_source(&p.fid, prefer).await?))
            }
            "player.play_catalog" => {
                #[derive(Deserialize)]
                struct P { fid: String, prefer_original: Option<bool> }
                let p: P = self.payload(&payload)?;
                let prefer = p.prefer_original.unwrap_or_else(|| {
                    self.db.get_setting("prefer_original").as_deref() != Some("false")
                });
                Ok(json!(self.quark.play_catalog(&p.fid, prefer).await?))
            }
            "player.get_progress" => {
                #[derive(Deserialize)]
                struct P { fid: String }
                let p: P = self.payload(&payload)?;
                let progress = self.db.get_progress(&p.fid)?;
                Ok(json!(progress))
            }
            "player.save_progress" => {
                #[derive(Deserialize)]
                struct P { fid: String, album_id: i64, position: f64, duration: f64 }
                let p: P = self.payload(&payload)?;
                self.db.save_progress(&p.fid, p.album_id, p.position, p.duration, Utc::now().timestamp_millis())?;
                Ok(json!({}))
            }

            // ---------- 设置 ----------
            "settings.get_all" => {
                let keys = [
                    "theme", "tmdb_enabled", "tmdb_api_key", "prefer_original",
                    "hwdec", "default_speed", "auto_incremental_on_start",
                ];
                let mut map = serde_json::Map::new();
                for k in keys {
                    map.insert(k.to_string(), json!(self.db.get_setting(k)));
                }
                Ok(Value::Object(map))
            }
            "settings.set" => {
                #[derive(Deserialize)]
                struct P { key: String, value: String }
                let p: P = self.payload(&payload)?;
                self.db.set_setting(&p.key, &p.value)?;
                Ok(json!({}))
            }
            "settings.tmdb_enrich" => {
                #[derive(Deserialize)]
                struct P { album_id: i64 }
                let p: P = self.payload(&payload)?;
                self.enrich_album(p.album_id).await
            }

            _ => Err(CoreError::BadRequest(format!("未知命令: {cmd}"))),
        }
    }

    async fn enrich_all_tmdb(self: &Arc<Self>) -> CoreResult<()> {
        let albums = self.db.list_albums()?;
        for album in albums.into_iter().filter(|a| a.tmdb_id.is_none()).take(30) {
            let _ = self.enrich_album(album.id).await;
        }
        Ok(())
    }

    async fn enrich_album(self: &Arc<Self>, album_id: i64) -> CoreResult<Value> {
        let api_key = self.db.get_setting("tmdb_api_key").ok_or_else(|| CoreError::BadRequest("未配置 TMDB API Key".into()))?;
        let album = self
            .db
            .list_albums()?
            .into_iter()
            .find(|a| a.id == album_id)
            .ok_or_else(|| CoreError::BadRequest("专辑不存在".into()))?;
        let is_series = album.episode_count > 1;
        match tmdb::search_best(&api_key, &album.title, is_series).await? {
            Some(m) => {
                let mut cover: Option<String> = None;
                if let Some(url) = &m.poster_url {
                    let out = self.cover_dir().join(format!("tmdb_{}.jpg", m.tmdb_id));
                    if tmdb::download_poster(url, &out).await.is_ok() {
                        cover = Some(out.to_string_lossy().to_string());
                    }
                }
                let summary = if m.overview.is_empty() { None } else { Some(m.overview.as_str()) };
                self.db.set_album_meta(album_id, summary, cover.as_deref(), Some(m.tmdb_id))?;
                Ok(json!(m))
            }
            None => Err(CoreError::Internal("TMDB 未找到匹配条目".into())),
        }
    }
}

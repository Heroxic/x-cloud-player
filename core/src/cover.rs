//! 视频截帧封面生成
//!
//! Windows 端调用随应用附带的 ffmpeg；Android TV 端由原生
//! MediaMetadataRetriever 完成（通过 invoke 桥接，避免打包 ffmpeg）。

use crate::db::Db;
use crate::quark::QuarkClient;
use crate::{CoreError, CoreResult};
use std::path::{Path, PathBuf};
use tokio::process::Command;

/// 用 ffmpeg 对远程视频地址截帧，输出 JPG 封面
pub async fn capture_frame(
    ffmpeg_path: &Path,
    video_url: &str,
    cookie: &str,
    output: &Path,
    seek_ratio: f64,
    duration: f64,
) -> CoreResult<PathBuf> {
    if let Some(parent) = output.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let seek = if duration > 30.0 { (duration * seek_ratio) as u64 } else { 5 };
    let cookie_header = format!("Cookie: {cookie}\r\nReferer: https://pan.quark.cn/\r\n");

    let output_str = output.to_string_lossy().to_string();
    let mut command = Command::new(ffmpeg_path);
    command
        // 夸克签名 CDN 直连，避免本机失效代理导致全部截帧失败。
        .env_remove("HTTP_PROXY")
        .env_remove("HTTPS_PROXY")
        .env_remove("ALL_PROXY")
        .env_remove("http_proxy")
        .env_remove("https_proxy")
        .env_remove("all_proxy")
        .args([
            "-hide_banner",
            "-loglevel", "error",
            // 内置 FFmpeg 未集成 Windows 系统 CA；夸克签名 URL 本身提供访问控制。
            "-tls_verify", "0",
            "-headers", &cookie_header,
            "-ss", &seek.to_string(),
            "-i", video_url,
            "-frames:v", "1",
            "-vf", "scale=640:-2",
            "-q:v", "3",
            "-y",
            &output_str,
        ])
        .kill_on_drop(true);
    // GUI 进程内启动 ffmpeg 不允许弹出控制台窗口
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let result = command
        .output()
        .await
        .map_err(|e| CoreError::Internal(format!("ffmpeg 启动失败: {e}")))?;

    if !result.status.success() || !output.exists() {
        let stderr = String::from_utf8_lossy(&result.stderr);
        return Err(CoreError::Internal(format!("截帧失败: {}", &stderr[..stderr.len().min(300)])));
    }
    Ok(output.to_path_buf())
}

/// 批量为缺少封面的剧集生成封面，返回成功数量。
/// 失败的剧集写入空字符串标记，避免每次刷新都重复尝试。
pub async fn generate_missing_covers(
    client: &QuarkClient,
    db: &Db,
    ffmpeg_path: &Path,
    cover_dir: &Path,
    limit: usize,
) -> CoreResult<u32> {
    let episodes = db.episodes_without_cover(limit)?;
    let mut success = 0u32;
    for ep in episodes {
        let marker = cover_dir.join(format!("{}.jpg", ep.fid));
        let result = async {
            let source = match client.play_source(&ep.fid, false).await {
                Ok(source) => source,
                Err(e) => {
                    log::info!("转码流不可用，封面改用原画 fid={} err={e}", ep.fid);
                    client.play_source(&ep.fid, true).await?
                }
            };
            capture_frame(ffmpeg_path, &source.url, &source.cookie, &marker, 0.2, ep.duration).await
        }
        .await;

        match result {
            Ok(path) => {
                db.set_episode_cover(&ep.fid, &path.to_string_lossy())?;
                success += 1;
            }
            Err(e) => {
                log::warn!("封面生成失败 fid={} err={e}", ep.fid);
                db.set_episode_cover(&ep.fid, "")?;
            }
        }
    }

    // 专辑封面默认取第一集封面
    backfill_album_covers(db)?;
    Ok(success)
}

/// 为尚未设置封面的专辑回填其第一集的封面
pub fn backfill_album_covers(db: &Db) -> CoreResult<()> {
    for album in db.list_albums()? {
        if album.cover_path.is_none() {
            let eps = db.list_episodes(album.id)?;
            if let Some(cover) = eps.iter().find_map(|e| e.cover_path.as_ref().filter(|c| !c.is_empty())) {
                db.set_album_meta(album.id, None, Some(cover), None)?;
            }
        }
    }
    Ok(())
}

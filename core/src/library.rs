//! 媒体库扫描：全量/增量刷新、专辑归类、水位线管理

use crate::classify::{
    album_summary, classify_directory, directory_album_title, episode_summary, is_image_file,
    is_video_file, MediaKind, ParsedName,
};
use crate::db::{Db, FileRecord};
use crate::quark::{QuarkClient, QuarkFile};
use crate::{CoreError, CoreResult};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::Mutex;

/// 分类算法版本：升级后下一次扫描强制全量重建，成功后才写回
const CLASSIFICATION_VERSION: &str = "2";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum RefreshMode {
    Full,
    Incremental,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanStatus {
    pub running: bool,
    pub mode: Option<RefreshMode>,
    pub phase: String,
    pub dirs_scanned: u32,
    pub videos_found: u32,
    pub videos_changed: u32,
    pub message: String,
}

impl Default for ScanStatus {
    fn default() -> Self {
        Self {
            running: false,
            mode: None,
            phase: "idle".into(),
            dirs_scanned: 0,
            videos_found: 0,
            videos_changed: 0,
            message: String::new(),
        }
    }
}

pub struct Scanner {
    pub status: Arc<Mutex<ScanStatus>>,
    cancel: AtomicBool,
}

struct ScanDirectory {
    fid: String,
    path: Vec<String>,
}

struct ScannedVideo {
    file: QuarkFile,
    dir_path: Vec<String>,
    media_kind: MediaKind,
}

impl Scanner {
    pub fn new() -> Self {
        Self { status: Arc::new(Mutex::new(ScanStatus::default())), cancel: AtomicBool::new(false) }
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    async fn set_status(&self, f: impl FnOnce(&mut ScanStatus)) {
        let mut s = self.status.lock().await;
        f(&mut *s);
    }

    /// 执行扫描。全量刷新会清理网盘已删除的文件；增量刷新仅处理水位线之后的变更。
    pub async fn scan(&self, client: &QuarkClient, db: &Db, mode: RefreshMode) -> CoreResult<u32> {
        // 分类算法升级后强制一次全量重建；只有成功完成才写回版本标记
        let mode = if db.get_setting("classification_version").as_deref() != Some(CLASSIFICATION_VERSION) {
            RefreshMode::Full
        } else {
            mode
        };
        if self.status.lock().await.running {
            return Err(CoreError::BadRequest("已有扫描任务正在进行".into()));
        }
        self.cancel.store(false, Ordering::Relaxed);
        self.set_status(|s| {
            *s = ScanStatus { running: true, mode: Some(mode), phase: "listing".into(), ..Default::default() }
        })
        .await;

        let result = self.do_scan(client, db, mode).await;

        match &result {
            Ok(changed) => {
                db.set_setting("classification_version", CLASSIFICATION_VERSION)?;
                self.set_status(|s| {
                    s.running = false;
                    s.phase = "done".into();
                    s.videos_changed = *changed;
                    s.message = format!("扫描完成，{changed} 个视频有更新");
                })
                .await;
            }
            Err(e) => {
                self.set_status(|s| {
                    s.running = false;
                    s.phase = "error".into();
                    s.message = e.to_string();
                })
                .await;
            }
        }
        result
    }

    async fn do_scan(&self, client: &QuarkClient, db: &Db, mode: RefreshMode) -> CoreResult<u32> {
        let watermark = match mode {
            RefreshMode::Incremental => db.max_modified_at().unwrap_or(0),
            RefreshMode::Full => 0,
        };

        let mut queue: VecDeque<ScanDirectory> = VecDeque::new();
        queue.push_back(ScanDirectory { fid: "0".to_string(), path: Vec::new() });
        let mut all_videos: Vec<ScannedVideo> = Vec::new();
        let mut dirs_scanned = 0u32;

        // BFS 遍历网盘目录树，同时保留每个目录的完整名称路径。
        while let Some(dir) = queue.pop_front() {
            if self.cancel.load(Ordering::Relaxed) {
                return Err(CoreError::Internal("扫描已取消".into()));
            }
            let mut page = 1u32;
            loop {
                let (files, _total) = client
                    .list_files(&dir.fid, page, 200, "file_type:asc,updated_at:desc")
                    .await?;
                if files.is_empty() {
                    break;
                }
                for f in &files {
                    if f.dir {
                        let mut path = dir.path.clone();
                        path.push(f.name.clone());
                        queue.push_back(ScanDirectory { fid: f.fid.clone(), path });
                    } else if is_video_file(&f.name) || is_image_file(&f.name) || f.category == 1 {
                        let media_kind =
                            if is_image_file(&f.name) { MediaKind::Image } else { MediaKind::Video };
                        all_videos.push(ScannedVideo { file: f.clone(), dir_path: dir.path.clone(), media_kind });
                    }
                }
                if files.len() < 200 {
                    break;
                }
                page += 1;
            }
            dirs_scanned += 1;
            let found = all_videos.len() as u32;
            self.set_status(|s| {
                s.dirs_scanned = dirs_scanned;
                s.videos_found = found;
                s.message = format!("已扫描 {dirs_scanned} 个目录，发现 {found} 个视频");
            })
            .await;
        }

        self.set_status(|s| {
            s.phase = "classifying".into();
            s.message = "正在归类专辑与剧集…".into();
        })
        .await;

        let mut groups: HashMap<&str, Vec<usize>> = HashMap::new();
        for (index, video) in all_videos.iter().enumerate() {
            // 图片不入专辑，仅按文件记录
            if video.media_kind == MediaKind::Video {
                groups.entry(video.file.pdir_fid.as_str()).or_default().push(index);
            }
        }
        let mut classified: Vec<Option<ParsedName>> = Vec::with_capacity(all_videos.len());
        classified.resize_with(all_videos.len(), || None);
        let mut album_titles: HashMap<String, String> = HashMap::new();
        for (pdir, indices) in &groups {
            let dir_path = all_videos[indices[0]].dir_path.join("/");
            let names: Vec<&str> =
                indices.iter().map(|&index| all_videos[index].file.name.as_str()).collect();
            let parsed = classify_directory(&dir_path, &names);
            album_titles.insert(pdir.to_string(), directory_album_title(&dir_path, &parsed));
            for (&index, p) in indices.iter().zip(parsed) {
                classified[index] = Some(p);
            }
        }

        let now = Utc::now().timestamp_millis();
        let mut changed = 0u32;
        for (index, scanned) in all_videos.iter().enumerate() {
            let video = &scanned.file;
            if mode == RefreshMode::Incremental && video.modified_at > 0 && video.modified_at <= watermark {
                continue;
            }
            let dir_path = scanned.dir_path.join("/");
            let record = FileRecord {
                fid: video.fid.clone(),
                pdir_fid: video.pdir_fid.clone(),
                name: video.name.clone(),
                size: video.size,
                modified_at: video.modified_at,
                duration: video.duration,
                dir_path: dir_path.clone(),
                media_kind: scanned.media_kind.as_str().to_string(),
            };
            db.upsert_file(&record)?;

            if let Some(parsed) = &classified[index] {
                // 严格按所属文件夹划分：同一父目录的所有视频归入同一专辑
                let album_key = format!("pdir:{}", video.pdir_fid);
                let album_title = album_titles
                    .get(&video.pdir_fid)
                    .cloned()
                    .unwrap_or_else(|| parsed.title.clone());
                let album_id =
                    db.upsert_album(&album_key, &album_title, parsed.season, &video.pdir_fid, &dir_path, now)?;
                db.upsert_episode(
                    album_id,
                    &record,
                    &parsed.episode_title,
                    parsed.episode.unwrap_or(0) as i64,
                    &episode_summary(parsed, video.size),
                    now,
                )?;
            }
            changed += 1;
        }

        // 更新专辑简介（含集数统计）
        for album in db.list_albums()? {
            let summary = album_summary(&album.title, album.episode_count as usize, album.season);
            if album.tmdb_id.is_none() || mode == RefreshMode::Full {
                db.set_album_meta(album.id, Some(&summary), None, None)?;
            }
        }

        if mode == RefreshMode::Full {
            let fids: Vec<String> = all_videos.iter().map(|v| v.file.fid.clone()).collect();
            db.retain_files(&fids)?;
            db.prune_empty_albums()?;
        }
        db.set_setting("last_scan_mode", match mode { RefreshMode::Full => "full", RefreshMode::Incremental => "incremental" })?;
        db.set_setting("last_scan_at", &now.to_string())?;

        Ok(changed)
    }
}

#[cfg(test)]
mod real_account_tests {
    use super::*;
    use crate::quark::QuarkClient;
    use std::path::PathBuf;
    use tokio::runtime::Runtime;

    #[test]
    #[ignore]
    fn real_account_full_scan() {
        let root = PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("XCloudPlayer");
        let cookie = std::fs::read_to_string(root.join("secure/cookie.txt")).unwrap();
        let db = Db::open(&root.join("library.db")).unwrap();
        let quark = QuarkClient::new();
        quark.set_cookie(Some(cookie));
        let changed = Runtime::new().unwrap().block_on(Scanner::new().scan(&quark, &db, RefreshMode::Full)).unwrap();
        // 图片加入扫描后总量会超过纯视频数量
        assert!(changed >= 2177, "changed={changed}");
        let albums = db.list_albums().unwrap();
        assert!(albums.iter().all(|album| !matches!(album.title.as_str(), "01" | "02" | "03" | "04" | "05" | "06" | "07" | "08" | "09" | "10")));
    }
}

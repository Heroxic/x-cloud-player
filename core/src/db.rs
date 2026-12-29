//! SQLite 持久化：设置、文件索引、专辑、剧集、播放进度、扫描水位线

use crate::CoreResult;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Album {
    pub id: i64,
    pub title: String,
    pub summary: String,
    pub cover_path: Option<String>,
    pub season: Option<u32>,
    pub source_dir: Option<String>,
    /// 专辑来源目录的可读名称路径（如 "电影/科幻/某电影"）
    pub source_path: String,
    pub tmdb_id: Option<i64>,
    pub episode_count: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Episode {
    pub id: i64,
    pub album_id: i64,
    pub fid: String,
    pub title: String,
    pub ep_index: i64,
    pub summary: String,
    pub cover_path: Option<String>,
    pub file_name: String,
    /// 媒体类型：video / image
    pub media_kind: String,
    pub size: i64,
    pub duration: f64,
    pub position: f64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecentItem {
    pub fid: String,
    pub album_id: i64,
    pub album_title: String,
    pub episode_title: String,
    pub ep_index: i64,
    pub cover_path: Option<String>,
    pub position: f64,
    pub duration: f64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileRecord {
    pub fid: String,
    pub pdir_fid: String,
    pub name: String,
    pub size: i64,
    pub modified_at: i64,
    pub duration: f64,
    /// 目录内文件的完整名称路径
    pub dir_path: String,
    /// 媒体类型：video / image
    pub media_kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageItem {
    pub fid: String,
    pub name: String,
    pub dir_path: String,
    pub size: i64,
    pub modified_at: i64,
}

pub struct Db {
    conn: Mutex<Connection>,
}

/// 版本化迁移：v1 增加目录路径、媒体类型与专辑来源目录（对已存在库与新库都安全）
fn migrate(conn: &Connection) -> CoreResult<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version < 1 {
        conn.execute_batch(
            "ALTER TABLE files ADD COLUMN dir_path TEXT NOT NULL DEFAULT '';
             ALTER TABLE files ADD COLUMN media_kind TEXT NOT NULL DEFAULT 'video';
             ALTER TABLE episodes ADD COLUMN media_kind TEXT NOT NULL DEFAULT 'video';
             ALTER TABLE albums ADD COLUMN source_path TEXT NOT NULL DEFAULT '';",
        )?;
        conn.execute_batch("PRAGMA user_version=1;")?;
    }
    Ok(())
}

impl Db {
    pub fn open(path: &Path) -> CoreResult<Self> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;")?;
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS settings(
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS files(
                fid TEXT PRIMARY KEY,
                pdir_fid TEXT NOT NULL,
                name TEXT NOT NULL,
                size INTEGER NOT NULL DEFAULT 0,
                modified_at INTEGER NOT NULL DEFAULT 0,
                duration REAL NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_files_modified ON files(modified_at DESC);
            CREATE TABLE IF NOT EXISTS albums(
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                title TEXT NOT NULL,
                norm_key TEXT NOT NULL,
                summary TEXT NOT NULL DEFAULT '',
                cover_path TEXT,
                season INTEGER,
                source_dir TEXT,
                tmdb_id INTEGER,
                updated_at INTEGER NOT NULL DEFAULT 0,
                UNIQUE(norm_key)
            );
            CREATE TABLE IF NOT EXISTS episodes(
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                album_id INTEGER NOT NULL REFERENCES albums(id) ON DELETE CASCADE,
                fid TEXT NOT NULL UNIQUE,
                title TEXT NOT NULL,
                ep_index INTEGER NOT NULL DEFAULT 0,
                summary TEXT NOT NULL DEFAULT '',
                cover_path TEXT,
                file_name TEXT NOT NULL DEFAULT '',
                size INTEGER NOT NULL DEFAULT 0,
                duration REAL NOT NULL DEFAULT 0,
                updated_at INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_episodes_album ON episodes(album_id, ep_index);
            CREATE TABLE IF NOT EXISTS progress(
                fid TEXT PRIMARY KEY,
                album_id INTEGER NOT NULL DEFAULT 0,
                position REAL NOT NULL DEFAULT 0,
                duration REAL NOT NULL DEFAULT 0,
                updated_at INTEGER NOT NULL DEFAULT 0
            );
            ",
        )?;
        migrate(&conn)?;
        Ok(Self { conn: Mutex::new(conn) })
    }

    pub fn get_setting(&self, key: &str) -> Option<String> {
        let conn = self.conn.lock().unwrap();
        conn.query_row("SELECT value FROM settings WHERE key=?1", params![key], |r| r.get(0))
            .ok()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> CoreResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO settings(key,value) VALUES(?1,?2)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn upsert_file(&self, f: &FileRecord) -> CoreResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO files(fid,pdir_fid,name,size,modified_at,duration,dir_path,media_kind)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(fid) DO UPDATE SET pdir_fid=excluded.pdir_fid,name=excluded.name,
             size=excluded.size,modified_at=excluded.modified_at,duration=excluded.duration,
             dir_path=excluded.dir_path,media_kind=excluded.media_kind",
            params![f.fid, f.pdir_fid, f.name, f.size, f.modified_at, f.duration, f.dir_path, f.media_kind],
        )?;
        Ok(())
    }

    /// 全量刷新时以网盘实际文件集合为准，移除本地多余记录
    pub fn retain_files(&self, fids: &[String]) -> CoreResult<usize> {
        let conn = self.conn.lock().unwrap();
        let mut removed = 0usize;
        let mut stmt = conn.prepare("SELECT fid FROM files")?;
        let existing: Vec<String> = stmt
            .query_map([], |r| r.get(0))?
            .filter_map(|r| r.ok())
            .collect();
        drop(stmt);
        for fid in existing {
            if !fids.contains(&fid) {
                conn.execute("DELETE FROM files WHERE fid=?1", params![fid])?;
                conn.execute("DELETE FROM episodes WHERE fid=?1", params![fid])?;
                conn.execute("DELETE FROM progress WHERE fid=?1", params![fid])?;
                removed += 1;
            }
        }
        Ok(removed)
    }

    pub fn max_modified_at(&self) -> CoreResult<i64> {
        let conn = self.conn.lock().unwrap();
        let v: Option<i64> = conn.query_row("SELECT MAX(modified_at) FROM files", [], |r| r.get(0))?;
        Ok(v.unwrap_or(0))
    }

    pub fn upsert_album(&self, norm_key: &str, title: &str, season: Option<u32>, source_dir: &str, source_path: &str, now: i64) -> CoreResult<i64> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO albums(title,norm_key,season,source_dir,source_path,updated_at) VALUES(?1,?2,?3,?4,?5,?6)
             ON CONFLICT(norm_key) DO UPDATE SET title=excluded.title,season=excluded.season,
             source_dir=excluded.source_dir,source_path=excluded.source_path,updated_at=excluded.updated_at",
            params![title, norm_key, season, source_dir, source_path, now],
        )?;
        let id: i64 = conn.query_row("SELECT id FROM albums WHERE norm_key=?1", params![norm_key], |r| r.get(0))?;
        Ok(id)
    }

    pub fn upsert_episode(&self, album_id: i64, f: &FileRecord, title: &str, ep_index: i64, summary: &str, now: i64) -> CoreResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO episodes(album_id,fid,title,ep_index,summary,file_name,media_kind,size,duration,updated_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
             ON CONFLICT(fid) DO UPDATE SET album_id=excluded.album_id,title=excluded.title,
             ep_index=excluded.ep_index,summary=excluded.summary,file_name=excluded.file_name,
             media_kind=excluded.media_kind,size=excluded.size,duration=excluded.duration,updated_at=excluded.updated_at",
            params![album_id, f.fid, title, ep_index, summary, f.name, f.media_kind, f.size, f.duration, now],
        )?;
        // 剧集换专辑时同步修正播放进度里的专辑归属
        conn.execute(
            "UPDATE progress SET album_id=?1 WHERE fid=?2 AND album_id!=?1",
            params![album_id, f.fid],
        )?;
        Ok(())
    }

    pub fn set_album_meta(&self, album_id: i64, summary: Option<&str>, cover: Option<&str>, tmdb_id: Option<i64>) -> CoreResult<()> {
        let conn = self.conn.lock().unwrap();
        if let Some(s) = summary {
            conn.execute("UPDATE albums SET summary=?1 WHERE id=?2", params![s, album_id])?;
        }
        if let Some(c) = cover {
            conn.execute("UPDATE albums SET cover_path=?1 WHERE id=?2", params![c, album_id])?;
        }
        if let Some(t) = tmdb_id {
            conn.execute("UPDATE albums SET tmdb_id=?1 WHERE id=?2", params![t, album_id])?;
        }
        Ok(())
    }

    pub fn set_episode_cover(&self, fid: &str, cover: &str) -> CoreResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE episodes SET cover_path=?1 WHERE fid=?2", params![cover, fid])?;
        Ok(())
    }

    /// 手动补生成时允许重试此前的失败项，自动扫描仍只处理 NULL，避免永久失败项反复阻塞任务。
    pub fn reset_failed_covers(&self) -> CoreResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE episodes SET cover_path=NULL WHERE cover_path=''", [])?;
        Ok(())
    }

    /// 全量刷新时重置可再生成的展示数据，保留文件、专辑归类与播放进度。
    pub fn reset_generated_metadata(&self) -> CoreResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute_batch(
            "UPDATE episodes SET cover_path=NULL;
             UPDATE albums SET cover_path=NULL,tmdb_id=NULL;",
        )?;
        Ok(())
    }

    pub fn list_albums(&self) -> CoreResult<Vec<Album>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT a.id,a.title,a.summary,a.cover_path,a.season,a.source_dir,a.source_path,a.tmdb_id,a.updated_at,
             (SELECT COUNT(*) FROM episodes e WHERE e.album_id=a.id) AS cnt
             FROM albums a WHERE cnt>0 ORDER BY a.updated_at DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Album {
                id: r.get(0)?,
                title: r.get(1)?,
                summary: r.get(2)?,
                cover_path: r.get(3)?,
                season: r.get(4)?,
                source_dir: r.get(5)?,
                source_path: r.get(6)?,
                tmdb_id: r.get(7)?,
                updated_at: r.get(8)?,
                episode_count: r.get(9)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn list_episodes(&self, album_id: i64) -> CoreResult<Vec<Episode>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT e.id,e.album_id,e.fid,e.title,e.ep_index,e.summary,e.cover_path,e.file_name,
             e.media_kind,e.size,e.duration,e.updated_at,COALESCE(p.position,0)
             FROM episodes e LEFT JOIN progress p ON p.fid=e.fid
             WHERE e.album_id=?1 ORDER BY e.ep_index ASC, e.title ASC",
        )?;
        let rows = stmt.query_map(params![album_id], |r| {
            Ok(Episode {
                id: r.get(0)?,
                album_id: r.get(1)?,
                fid: r.get(2)?,
                title: r.get(3)?,
                ep_index: r.get(4)?,
                summary: r.get(5)?,
                cover_path: r.get(6)?,
                file_name: r.get(7)?,
                media_kind: r.get(8)?,
                size: r.get(9)?,
                duration: r.get(10)?,
                updated_at: r.get(11)?,
                position: r.get(12)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn episodes_without_cover(&self, limit: usize) -> CoreResult<Vec<Episode>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT e.id,e.album_id,e.fid,e.title,e.ep_index,e.summary,e.cover_path,e.file_name,
             e.media_kind,e.size,e.duration,e.updated_at,0
             FROM episodes e WHERE e.cover_path IS NULL AND e.media_kind='video' LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(Episode {
                id: r.get(0)?, album_id: r.get(1)?, fid: r.get(2)?, title: r.get(3)?,
                ep_index: r.get(4)?, summary: r.get(5)?, cover_path: r.get(6)?,
                file_name: r.get(7)?, media_kind: r.get(8)?, size: r.get(9)?, duration: r.get(10)?,
                updated_at: r.get(11)?, position: r.get(12)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// 图片条目列表（媒体库图片页签）
    pub fn list_images(&self) -> CoreResult<Vec<ImageItem>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT fid,name,dir_path,size,modified_at FROM files
             WHERE media_kind='image' ORDER BY dir_path ASC, name ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(ImageItem {
                fid: r.get(0)?,
                name: r.get(1)?,
                dir_path: r.get(2)?,
                size: r.get(3)?,
                modified_at: r.get(4)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn file_name(&self, fid: &str) -> CoreResult<Option<String>> {
        let conn = self.conn.lock().unwrap();
        Ok(conn
            .query_row("SELECT name FROM files WHERE fid=?1", params![fid], |r| r.get(0))
            .optional()?)
    }

    pub fn save_progress(&self, fid: &str, album_id: i64, position: f64, duration: f64, now: i64) -> CoreResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO progress(fid,album_id,position,duration,updated_at) VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT(fid) DO UPDATE SET position=excluded.position,duration=excluded.duration,
             album_id=excluded.album_id,updated_at=excluded.updated_at",
            params![fid, album_id, position, duration, now],
        )?;
        Ok(())
    }

    pub fn get_progress(&self, fid: &str) -> CoreResult<Option<(f64, f64)>> {
        let conn = self.conn.lock().unwrap();
        Ok(conn
            .query_row("SELECT position,duration FROM progress WHERE fid=?1", params![fid], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?)
    }

    pub fn recent(&self, limit: usize) -> CoreResult<Vec<RecentItem>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT p.fid,p.album_id,COALESCE(a.title,''),COALESCE(e.title,''),COALESCE(e.ep_index,0),
             e.cover_path,p.position,p.duration,p.updated_at
             FROM progress p
             LEFT JOIN albums a ON a.id=p.album_id
             LEFT JOIN episodes e ON e.fid=p.fid
             WHERE p.position>1 ORDER BY p.updated_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(RecentItem {
                fid: r.get(0)?,
                album_id: r.get(1)?,
                album_title: r.get(2)?,
                episode_title: r.get(3)?,
                ep_index: r.get(4)?,
                cover_path: r.get(5)?,
                position: r.get(6)?,
                duration: r.get(7)?,
                updated_at: r.get(8)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn remove_recent(&self, fid: &str) -> CoreResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM progress WHERE fid=?1", params![fid])?;
        Ok(())
    }

    /// 清理没有任何剧集的空专辑
    pub fn prune_empty_albums(&self) -> CoreResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM albums WHERE id NOT IN (SELECT DISTINCT album_id FROM episodes)",
            [],
        )?;
        Ok(())
    }
}

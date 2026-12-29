//! 可选 TMDB 刮削增强：匹配官方海报、简介
//!
//! 默认关闭。用户需在设置中开启并填入自己的 TMDB API Key。
//! 网络不可达或匹配失败时静默回退到本地方案，不影响媒体库使用。

use crate::{CoreError, CoreResult};
use serde::Deserialize;
use std::time::Duration;

const TMDB_BASE: &str = "https://api.themoviedb.org/3";
const TMDB_IMG: &str = "https://image.tmdb.org/t/p/w500";

#[derive(Debug, Deserialize)]
struct SearchResponse<T> {
    results: Vec<T>,
}

#[derive(Debug, Deserialize)]
struct SearchItem {
    id: i64,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    overview: Option<String>,
    #[serde(default)]
    poster_path: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct TmdbMatch {
    pub tmdb_id: i64,
    pub title: String,
    pub overview: String,
    pub poster_url: Option<String>,
}

/// 按专辑名搜索 TMDB（先搜剧集再搜电影），返回最佳匹配
pub async fn search_best(api_key: &str, title: &str, is_series: bool) -> CoreResult<Option<TmdbMatch>> {
    let http = reqwest::Client::builder().timeout(Duration::from_secs(12)).build()?;
    let kinds: &[&str] = if is_series { &["tv", "movie"] } else { &["movie", "tv"] };

    for kind in kinds {
        let resp = http
            .get(format!("{TMDB_BASE}/search/{kind}"))
            .query(&[
                ("api_key", api_key),
                ("query", title),
                ("language", "zh-CN"),
                ("include_adult", "false"),
            ])
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(CoreError::Internal(format!("TMDB 请求失败: {}", resp.status())));
        }
        let parsed: SearchResponse<SearchItem> = resp.json().await?;
        if let Some(item) = parsed.results.into_iter().next() {
            return Ok(Some(TmdbMatch {
                tmdb_id: item.id,
                title: item.title.or(item.name).unwrap_or_else(|| title.to_string()),
                overview: item.overview.unwrap_or_default(),
                poster_url: item.poster_path.map(|p| format!("{TMDB_IMG}{p}")),
            }));
        }
    }
    Ok(None)
}

/// 下载海报到本地封面目录
pub async fn download_poster(poster_url: &str, output: &std::path::Path) -> CoreResult<()> {
    if let Some(parent) = output.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let bytes = reqwest::get(poster_url).await?.bytes().await?;
    std::fs::write(output, bytes).map_err(|e| CoreError::Internal(e.to_string()))?;
    Ok(())
}

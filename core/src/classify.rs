//! 视频文件名智能解析：专辑名归一化、季/集号提取、标签清理

use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ParsedName {
    /// 清理后的展示用专辑名
    pub title: String,
    /// 归一化分组键（小写、去分隔符），同键文件归入同一专辑
    pub norm_key: String,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    /// 集标题（未识别到时为文件名）
    pub episode_title: String,
}

static VIDEO_EXTS: &[&str] = &[
    "mp4", "mkv", "avi", "mov", "wmv", "flv", "ts", "m2ts", "mts", "webm", "rmvb", "rm",
    "mpg", "mpeg", "vob", "3gp", "m4v", "f4v", "asf", "dat", "iso",
];

pub fn is_video_file(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower
        .rsplit('.')
        .next()
        .map(|ext| VIDEO_EXTS.contains(&ext))
        .unwrap_or(false)
}

static IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "gif", "webp", "bmp", "heic", "heif"];

pub fn is_image_file(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower
        .rsplit('.')
        .next()
        .map(|ext| IMAGE_EXTS.contains(&ext))
        .unwrap_or(false)
}

/// 媒体类型：视频可播放，图片仅查看
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Video,
    Image,
}

impl MediaKind {
    pub fn as_str(self) -> &'static str {
        match self {
            MediaKind::Video => "video",
            MediaKind::Image => "image",
        }
    }
}

static TAG_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)(2160p|1080p|720p|480p|4k|8k|hdr10\+?|hdr|dvd-?rip|dv|blu-?ray|bd-?rip|hd-?rip|web-?dl|webrip|remux|h\.?26[45]|x26[45]|hevc|avc|av1|10bit|8bit|aac|ac3|dts|ddp|truehd|atmos|flac|mp3|5\.1|7\.1|2\.0|60fps|120fps|高码|无损|国语|粤语|英语|日语|双语|双字幕?|中字|中英|特效|字幕|内嵌|内封|外挂|压制|修复|导演剪辑版|加长版|未删减|完整版|收藏版|重制版)").unwrap()
});

static AT_RELEASE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[\s._\-]*[@＠][^@＠]*$").unwrap());
static BY_CN_RELEASE_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)(?:^|[\s._\-])by[\s._\-]*[\u{4e00}-\u{9fff}][^@＠]*$").unwrap()
});
static SEASON_EN_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)(?:^|[\s._\-])season[\s._\-]*(\d{1,2})(?:$|[\s._\-])").unwrap()
});
static SHORT_SEASON_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)(?:^|[\s._\-])s(\d{1,2})(?:$|[\s._\-])").unwrap()
});
static WEAK_EPISODE_TITLE_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^\s*(?:s\d{1,2}[\s._\-]*)?ep?\d{1,3}(?:e\d{1,3})?\s*$").unwrap()
});

// S01E02 / S01E02E03 / s1e2
static SXXEXX_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)[\s._\-\[]*s(\d{1,2})[\s._\-]*e(\d{1,3})(?:e\d{1,3})?").unwrap());
// 第X季
static SEASON_CN_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"第\s*([0-9一二三四五六七八九十]+)\s*季").unwrap());
// 第02集 / 第2话 / 第2期
static EP_CN_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"第\s*([0-9一二三四五六七八九十百千]+)\s*[集话期回]").unwrap());
// E02 / EP02 / Episode 2（前面不能紧跟 SxxExx 已处理的情况由调用顺序保证）
static EP_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)(?:^|[\s._\-\[\(])ep?(\d{1,3})(?:[\s._\-\]\)]|$)").unwrap());
// 【02】/ [02] / 【第02集】已由上面处理
static BRACKET_NUM_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"[\[【]\s*(\d{1,3})\s*[\]】]").unwrap());
// 结尾数字：某某剧 02 / 某某剧-02 / 某某剧_02
static TAIL_NUM_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"[\s._\-]+(\d{1,3})(?:\s*(?:end|fin|完))?\s*$").unwrap());
// 纯数字文件名：01.mkv
static PURE_NUM_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\s*(\d{1,3})\s*$").unwrap());

fn cn_num(s: &str) -> Option<u32> {
    if let Ok(n) = s.parse::<u32>() {
        return Some(n);
    }
    let digits = ['零', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
    let val = |c: char| digits.iter().position(|&d| d == c).map(|p| p as u32);
    let chars: Vec<char> = s.chars().collect();
    match chars.len() {
        1 => val(chars[0]).or(if chars[0] == '十' { Some(10) } else { None }),
        2 => {
            if chars[0] == '十' {
                val(chars[1]).map(|v| 10 + v)
            } else if chars[1] == '十' {
                val(chars[0]).map(|v| v * 10)
            } else {
                None
            }
        }
        3 => {
            if chars[1] == '十' {
                match (val(chars[0]), val(chars[2])) {
                    (Some(a), Some(b)) => Some(a * 10 + b),
                    (Some(a), None) if chars[2] == '十' => Some(a * 10),
                    _ => None,
                }
            } else {
                None
            }
        }
        _ => None,
    }
}

fn clean_title(raw: &str) -> String {
    let no_tags = TAG_RE.replace_all(raw, " ");
    let no_at_release = AT_RELEASE_RE.replace(&no_tags, " ");
    let no_release = BY_CN_RELEASE_RE.replace(&no_at_release, " ");
    let cleaned = no_release
        .replace(['[', ']', '【', '】', '(', ')', '（', '）'], " ")
        .replace(['.', '_'], " ")
        .replace('-', " ");
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ").trim().to_string()
}

fn is_weak_title(title: &str) -> bool {
    let title = title.trim();
    if title.is_empty()
        || WEAK_EPISODE_TITLE_RE.is_match(title)
        || title.chars().all(|c| c.is_ascii_digit())
    {
        return true;
    }
    if title.chars().any(|c| c.is_whitespace()) {
        return false;
    }
    let len = title.chars().count();
    let is_long_hex = len >= 16 && title.chars().all(|c| c.is_ascii_hexdigit());
    let is_random_id = len >= 16
        && title.chars().all(|c| c.is_ascii_alphanumeric())
        && title.chars().any(|c| c.is_ascii_digit())
        && title.chars().any(|c| c.is_ascii_alphabetic());
    is_long_hex || is_random_id
}

fn parse_directory_name(name: &str) -> (String, Option<u32>) {
    let (working, season) = if let Some(caps) = SEASON_EN_RE.captures(name) {
        let season = caps.get(1).and_then(|m| m.as_str().parse().ok());
        (SEASON_EN_RE.replace(name, " ").to_string(), season)
    } else if let Some(caps) = SHORT_SEASON_RE.captures(name) {
        let season = caps.get(1).and_then(|m| m.as_str().parse().ok());
        (SHORT_SEASON_RE.replace(name, " ").to_string(), season)
    } else if let Some(caps) = SEASON_CN_RE.captures(name) {
        let season = caps.get(1).and_then(|m| cn_num(m.as_str()));
        (SEASON_CN_RE.replace(name, " ").to_string(), season)
    } else {
        (name.to_string(), None)
    };
    (clean_title(&working), season)
}

fn is_generic_dir_name(title: &str) -> bool {
    matches!(
        title.trim().to_lowercase().as_str(),
        "视频"
            | "下载"
            | "电影"
            | "电视剧"
            | "剧集"
            | "media"
            | "video"
            | "videos"
            | "download"
            | "downloads"
            | "movie"
            | "movies"
            | "tv"
            | "series"
            | "shows"
    )
}

fn directory_context(path: &str) -> (Option<String>, Option<u32>) {
    let mut title = None;
    let mut season = None;
    for component in path.split(|c| c == '/' || c == '\\').rev() {
        if component.trim().is_empty() {
            continue;
        }
        let (candidate, candidate_season) = parse_directory_name(component);
        if season.is_none() {
            season = candidate_season;
        }
        if title.is_none()
            && !is_weak_title(&candidate)
            && !is_generic_dir_name(&candidate)
        {
            title = Some(candidate);
        }
    }
    (title, season)
}

fn majority_title(parsed: &[ParsedName]) -> Option<String> {
    let mut counts: HashMap<String, (usize, String)> = HashMap::new();
    for item in parsed.iter().filter(|p| !is_weak_title(&p.title)) {
        let key = norm_key_of(&item.title, None);
        let entry = counts.entry(key).or_insert_with(|| (0, item.title.clone()));
        entry.0 += 1;
    }
    counts
        .into_values()
        .find(|(count, _)| *count * 2 > parsed.len())
        .map(|(_, title)| title)
}

/// 专辑标题：目录名优先，弱目录名（纯数字/随机 ID 等）才回退到文件多数标题
pub fn directory_album_title(dir_path: &str, parsed: &[ParsedName]) -> String {
    let (dir_title, _) = directory_context(dir_path);
    dir_title
        .or_else(|| majority_title(parsed))
        .or_else(|| parsed.iter().find(|p| !is_weak_title(&p.title)).map(|p| p.title.clone()))
        .unwrap_or_else(|| "未命名专辑".to_string())
}

/// 结合目录内全部视频分类；专辑标题以目录名为准，剧集视频标题统一为“第N集”。
pub fn classify_directory(dir_path: &str, file_names: &[&str]) -> Vec<ParsedName> {
    let mut parsed: Vec<ParsedName> = file_names.iter().map(|name| parse_file_name(name)).collect();
    let (dir_title, dir_season) = directory_context(dir_path);
    let is_series = parsed.iter().filter(|p| p.episode.is_some()).count() >= 2;

    if is_series {
        let title = dir_title
            .clone()
            .or_else(|| majority_title(&parsed))
            .or_else(|| parsed.iter().find(|p| !is_weak_title(&p.title)).map(|p| p.title.clone()))
            .unwrap_or_else(|| "未命名专辑".to_string());
        let mut seasons = parsed.iter().filter(|p| p.episode.is_some()).filter_map(|p| p.season);
        let common_season = seasons.next().and_then(|first| {
            if seasons.all(|season| season == first) { Some(first) } else { None }
        });
        let season = dir_season.or(common_season);
        for item in &mut parsed {
            item.title = title.clone();
            item.season = season;
            item.norm_key = norm_key_of(&item.title, item.season);
            if item.episode.is_none() {
                item.episode_title = item.title.clone();
            }
        }
    } else {
        for item in &mut parsed {
            if item.season.is_none() {
                item.season = dir_season;
            }
            if is_weak_title(&item.title) {
                if let Some(title) = &dir_title {
                    item.title = title.clone();
                }
            }
            if item.title.is_empty() {
                item.title = "未命名专辑".to_string();
            }
            item.norm_key = norm_key_of(&item.title, item.season);
            if item.episode.is_none() {
                item.episode_title = item.title.clone();
            }
        }
    }
    parsed
}

fn norm_key_of(title: &str, season: Option<u32>) -> String {
    let base: String = title
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace() && !"._-—–·".contains(*c))
        .collect();
    match season {
        Some(s) if s > 1 => format!("{base}#s{s}"),
        _ => base,
    }
}

pub fn parse_file_name(file_name: &str) -> ParsedName {
    let stem = match file_name.rsplit_once('.') {
        Some((s, _)) if is_video_file(file_name) => s.to_string(),
        _ => file_name.to_string(),
    };

    let mut season: Option<u32> = None;
    let mut episode: Option<u32> = None;
    let mut working = stem.clone();

    if let Some(caps) = SXXEXX_RE.captures(&stem) {
        season = caps.get(1).and_then(|m| m.as_str().parse().ok());
        episode = caps.get(2).and_then(|m| m.as_str().parse().ok());
        working = SXXEXX_RE.replace(&stem, "").to_string();
    } else {
        if let Some(caps) = SEASON_CN_RE.captures(&stem) {
            season = caps.get(1).and_then(|m| cn_num(m.as_str()));
            working = SEASON_CN_RE.replace(&working, "").to_string();
        }
        let rules: [(&Lazy<Regex>, bool); 5] = [
            (&EP_CN_RE, true),
            (&EP_RE, false),
            (&BRACKET_NUM_RE, false),
            (&PURE_NUM_RE, false),
            (&TAIL_NUM_RE, false),
        ];
        for (re, is_cn) in rules {
            if let Some(caps) = re.captures(&working) {
                let num = caps.get(1).and_then(|m| {
                    if is_cn {
                        cn_num(m.as_str())
                    } else {
                        m.as_str().parse().ok()
                    }
                });
                if let Some(n) = num {
                    // 避免把年份当集号
                    if n == 0 || n > 1900 && n < 2100 {
                        continue;
                    }
                    episode = Some(n);
                    working = re.replace(&working, "").to_string();
                    break;
                }
            }
        }
    }

    let title = clean_title(&working);
    let norm_key = norm_key_of(&title, season);
    let episode_title = match episode {
        Some(n) => format!("第{n}集"),
        None => title.clone(),
    };

    ParsedName { title, norm_key, season, episode, episode_title }
}

/// 生成剧集本地简介（无外部元数据时的模板，不暴露原始文件名）
pub fn episode_summary(parsed: &ParsedName, size: i64) -> String {
    let size_mb = size as f64 / 1024.0 / 1024.0;
    let size_text = if size_mb >= 1024.0 {
        format!("{:.2} GB", size_mb / 1024.0)
    } else {
        format!("{:.0} MB", size_mb)
    };
    match parsed.episode {
        Some(n) => format!("《{}》第{n}集 · {size_text}", parsed.title),
        None => format!("《{}》 · {size_text}", parsed.title),
    }
}

pub fn album_summary(title: &str, count: usize, season: Option<u32>) -> String {
    match (season, count) {
        (Some(s), 1) if s > 1 => format!("《{title}》第{s}季 · 共 {count} 个视频 · 夸克网盘本地媒体库"),
        (Some(s), n) if s > 1 => format!("《{title}》第{s}季 · 共 {n} 集 · 夸克网盘本地媒体库"),
        (_, 1) => format!("《{title}》 · 单视频影片 · 夸克网盘本地媒体库"),
        (_, n) => format!("《{title}》 · 共 {n} 集 · 夸克网盘本地媒体库"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_sxxexx() {
        let p = parse_file_name("The.Show.S01E02.1080p.WEB-DL.H264.mkv");
        assert_eq!(p.title, "The Show");
        assert_eq!(p.season, Some(1));
        assert_eq!(p.episode, Some(2));
        assert_eq!(p.episode_title, "第2集");
    }

    #[test]
    fn parse_cn_episode() {
        let p = parse_file_name("某部剧 第12集 1080P 中字.mp4");
        assert_eq!(p.title, "某部剧");
        assert_eq!(p.episode, Some(12));
    }

    #[test]
    fn parse_cn_season_and_ep() {
        let p = parse_file_name("某部剧 第二季 第03集 4K.mp4");
        assert_eq!(p.season, Some(2));
        assert_eq!(p.episode, Some(3));
        assert!(p.norm_key.ends_with("#s2"));
    }

    #[test]
    fn parse_tail_number() {
        let p = parse_file_name("某动画-07.mkv");
        assert_eq!(p.episode, Some(7));
        assert_eq!(p.title, "某动画");
    }

    #[test]
    fn parse_bracket_number() {
        let p = parse_file_name("某动画【05】1080p.mkv");
        assert_eq!(p.episode, Some(5));
    }

    #[test]
    fn movie_without_episode() {
        let p = parse_file_name("某电影.2024.2160p.BluRay.mkv");
        assert_eq!(p.episode, None);
        assert!(p.title.contains("某电影"));
    }

    #[test]
    fn year_not_episode() {
        let p = parse_file_name("某电影 2024.mkv");
        assert_eq!(p.episode, None);
    }

    #[test]
    fn video_ext_detect() {
        assert!(is_video_file("a.MKV"));
        assert!(is_video_file("a.mp4"));
        assert!(!is_video_file("a.srt"));
        assert!(!is_video_file("a.jpg"));
    }

    #[test]
    fn same_show_groups_together() {
        let a = parse_file_name("Show.Name.S01E01.mkv");
        let b = parse_file_name("Show Name S01E02 1080p.mp4");
        assert_eq!(a.norm_key, b.norm_key);
    }

    #[test]
    fn cn_number_conversion() {
        assert_eq!(cn_num("十二"), Some(12));
        assert_eq!(cn_num("三"), Some(3));
        assert_eq!(cn_num("二十一"), Some(21));
        assert_eq!(cn_num("十"), Some(10));
    }

    #[test]
    fn numeric_episodes_inherit_directory_title() {
        let names = ["01.mkv", "02.mkv", "10.mkv"];
        let parsed = classify_directory("视频/下载/权力的游戏", &names);
        assert_eq!(parsed[0].episode, Some(1));
        assert_eq!(parsed[2].episode, Some(10));
        assert!(parsed.iter().all(|p| p.title == "权力的游戏"));
        assert!(parsed.iter().all(|p| p.norm_key == parsed[0].norm_key));
    }

    #[test]
    fn episode_only_names_inherit_directory_title() {
        let names = ["S01E01.mkv", "S01E02.1080p.mkv"];
        let parsed = classify_directory("TV/某部剧", &names);
        assert!(parsed.iter().all(|p| p.title == "某部剧"));
        assert!(parsed.iter().all(|p| p.norm_key == parsed[0].norm_key));
    }

    #[test]
    fn season_directory_uses_parent_title_and_season() {
        let names = ["01.mkv", "02.mkv"];
        let parsed = classify_directory("movies/TV/权力的游戏/Season 2", &names);
        assert!(parsed.iter().all(|p| p.title == "权力的游戏"));
        assert!(parsed.iter().all(|p| p.season == Some(2)));
        assert!(parsed.iter().all(|p| p.norm_key.ends_with("#s2")));
    }

    #[test]
    fn movie_directory_is_not_forced_into_one_album() {
        let names = ["电影甲 01.mkv", "电影乙.2024.1080p.mkv", "电影丙.mkv"];
        let parsed = classify_directory("movies/收藏", &names);
        assert_eq!(parsed[0].title, "电影甲");
        assert!(parsed[1].title.starts_with("电影乙"));
        assert_eq!(parsed[2].title, "电影丙");
        assert_ne!(parsed[0].norm_key, parsed[1].norm_key);
        assert_ne!(parsed[1].norm_key, parsed[2].norm_key);
    }

    #[test]
    fn release_tags_and_publishers_are_removed() {
        let names = [
            "权力的游戏.S01E01.BDRIP.双字.by某某.mkv",
            "权力的游戏.S01E02.BDRIP.双字幕.@发布者.mkv",
            "权力的游戏.S01E03.BDRIP.双字.by 发布者.mkv",
        ];
        for name in names {
            assert_eq!(parse_file_name(name).title, "权力的游戏");
        }
        assert_eq!(parse_file_name("Stand by Me.2011.1080p.mkv").title, "Stand by Me 2011");
    }

    #[test]
    fn random_ids_fall_back_to_directory_title() {
        let names = ["0123456789abcdef.mkv", "a1b2c3d4e5f6g7h8.mkv"];
        let parsed = classify_directory("视频/真实片名", &names);
        assert!(parsed.iter().all(|p| p.title == "真实片名"));
    }

    #[test]
    fn album_title_prefers_directory_name() {
        let names = ["Show A.S01E01.mkv", "Show A.S01E02.mkv", "Show A.S01E03.mkv"];
        let parsed = classify_directory("媒体/真实的剧集名", &names);
        assert_eq!(directory_album_title("媒体/真实的剧集名", &parsed), "真实的剧集名");
    }

    #[test]
    fn image_ext_detect() {
        assert!(is_image_file("a.JPG"));
        assert!(is_image_file("b.webp"));
        assert!(is_image_file("c.heic"));
        assert!(!is_image_file("b.mp4"));
        assert!(!is_image_file("noext"));
    }

    #[test]
    fn media_kind_serialization() {
        assert_eq!(serde_json::to_string(&MediaKind::Video).unwrap(), "\"video\"");
        assert_eq!(serde_json::to_string(&MediaKind::Image).unwrap(), "\"image\"");
    }
}

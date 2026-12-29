//! 夸克网盘 HTTP 客户端实现

use super::endpoints::*;
use super::model::*;
use crate::{CoreError, CoreResult};
use reqwest::header::{HeaderMap, HeaderValue, COOKIE, REFERER};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::Duration;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) quark-cloud-drive/2.5.20 Chrome/100.0.4896.160 Electron/18.3.5.4-b478491100 Safari/537.36 Channel/pckk_other_ch";

pub struct QuarkClient {
    http: reqwest::Client,
    cookie: RwLock<Option<String>>,
}

impl QuarkClient {
    pub fn new() -> Self {
        let http = crate::net::apply_to_reqwest(
            reqwest::Client::builder()
                .user_agent(UA)
                .timeout(Duration::from_secs(30))
                .connect_timeout(Duration::from_secs(10)),
        )
        .build()
        .expect("http client");
        Self { http, cookie: RwLock::new(None) }
    }

    pub fn set_cookie(&self, cookie: Option<String>) {
        *self.cookie.write().unwrap() = cookie;
    }

    pub fn cookie(&self) -> Option<String> {
        self.cookie.read().unwrap().clone()
    }

    pub fn is_logged_in(&self) -> bool {
        self.cookie().map(|c| !c.is_empty()).unwrap_or(false)
    }

    fn auth_headers(&self) -> CoreResult<HeaderMap> {
        let cookie = self.cookie().ok_or(CoreError::NotLoggedIn)?;
        let mut headers = HeaderMap::new();
        headers.insert(COOKIE, HeaderValue::from_str(&cookie).map_err(|e| CoreError::Internal(e.to_string()))?);
        headers.insert(REFERER, HeaderValue::from_static("https://pan.quark.cn/"));
        Ok(headers)
    }

    fn check_api_error(v: &Value) -> CoreResult<()> {
        let code = v.get("code").and_then(|c| c.as_i64()).unwrap_or(0);
        let status = v.get("status").and_then(|c| c.as_i64()).unwrap_or(200);
        if code != 0 || (status != 200 && status != 0) {
            let msg = v
                .get("message")
                .or_else(|| v.get("msg"))
                .and_then(|m| m.as_str())
                .unwrap_or("未知错误")
                .to_string();
            // 401/22001 等鉴权失败统一视为登录过期
            if status == 401 || code == 401 || code == 22001 || code == 31001 {
                return Err(CoreError::NotLoggedIn);
            }
            return Err(CoreError::QuarkApi { code: if code != 0 { code } else { status }, msg });
        }
        Ok(())
    }

    // ---------------- 扫码登录 ----------------

    pub async fn qr_create(&self) -> CoreResult<QrSession> {
        let resp = self
            .http
            .get(qr_token_url())
            .query(&[
                ("client_id", LOGIN_CLIENT_ID),
                ("v", "1.2"),
                ("request_id", &uuid::Uuid::new_v4().to_string()),
            ])
            .send()
            .await?;
        let v: Value = resp.json().await?;
        let token = v
            .pointer("/data/members/token")
            .and_then(|t| t.as_str())
            .ok_or_else(|| CoreError::Internal(format!("二维码响应缺少 token: {v}")))?
            .to_string();
        Ok(QrSession {
            qr_content: qr_content_url(&token),
            token,
            expires_in: 180,
        })
    }

    pub async fn qr_poll(&self, token: &str) -> CoreResult<QrPollResult> {
        let resp = self
            .http
            .get(qr_status_url())
            .query(&[
                ("client_id", LOGIN_CLIENT_ID),
                ("v", "1.2"),
                ("token", token),
                ("request_id", &uuid::Uuid::new_v4().to_string()),
            ])
            .send()
            .await?;
        let v: Value = resp.json().await?;
        let status_code = v.get("status").and_then(|s| s.as_i64()).unwrap_or(0);

        match status_code {
            2000000 => {
                let ticket = v
                    .pointer("/data/members/service_ticket")
                    .and_then(|t| t.as_str())
                    .ok_or_else(|| CoreError::Internal("扫码确认但未返回 service_ticket".into()))?;
                let (cookie, nickname) = self.finish_login(ticket).await?;
                Ok(QrPollResult { status: QrStatus::Confirmed, cookie: Some(cookie), nickname })
            }
            50004002 => Ok(QrPollResult { status: QrStatus::Expired, cookie: None, nickname: None }),
            // 50004001 等待扫码；其他状态码统一按等待处理
            _ => Ok(QrPollResult { status: QrStatus::Pending, cookie: None, nickname: None }),
        }
    }

    /// 扫码确认后：account/info 换取主 Cookie，再取 drive-pc 的 __puus 等补充 Cookie
    async fn finish_login(&self, service_ticket: &str) -> CoreResult<(String, Option<String>)> {
        let resp = self.http.get(account_login_url(service_ticket)).send().await?;
        let mut jar = collect_cookies(&resp);
        let v: Value = resp.json().await.unwrap_or(Value::Null);
        let nickname = v.pointer("/data/nickname").and_then(|n| n.as_str()).map(|s| s.to_string());

        if jar.is_empty() {
            return Err(CoreError::Internal("登录成功但未获取到 Cookie".into()));
        }

        let config_resp = self
            .http
            .get(drive_config_url())
            .query(&COMMON_PARAMS)
            .header(COOKIE, jar.join("; "))
            .header(REFERER, "https://pan.quark.cn")
            .send()
            .await?;
        jar.extend(collect_cookies(&config_resp));

        // 按 key 去重，后获取的覆盖先获取的
        let mut map = std::collections::HashMap::new();
        for pair in jar {
            if let Some((k, val)) = pair.split_once('=') {
                map.insert(k.to_string(), val.to_string());
            }
        }
        let cookie = map.into_iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; ");
        Ok((cookie, nickname))
    }

    // ---------------- 文件检索 ----------------

    /// 分页拉取指定目录下的文件列表
    pub async fn list_files(&self, pdir_fid: &str, page: u32, size: u32, sort: &str) -> CoreResult<(Vec<QuarkFile>, u64)> {
        let resp = self
            .http
            .get(file_list_url())
            .headers(self.auth_headers()?)
            .query(&COMMON_PARAMS)
            .query(&[
                ("pdir_fid", pdir_fid.to_string()),
                ("_page", page.to_string()),
                ("_size", size.to_string()),
                ("_fetch_total", "1".to_string()),
                ("fetch_all_file", "1".to_string()),
                ("fetch_risk_file_name", "1".to_string()),
                ("_sort", sort.to_string()),
            ])
            .send()
            .await?;
        let v: Value = resp.json().await?;
        Self::check_api_error(&v)?;
        let total = v.pointer("/metadata/_total").and_then(|t| t.as_u64()).unwrap_or(0);
        let list = v.pointer("/data/list").and_then(|l| l.as_array()).cloned().unwrap_or_default();
        let mut files = Vec::with_capacity(list.len());
        for item in list {
            let fid = item.get("fid").and_then(|f| f.as_str()).unwrap_or_default().to_string();
            if fid.is_empty() {
                continue;
            }
            let dir = item.get("dir").and_then(|d| d.as_bool()).unwrap_or(false)
                || item.get("file_type").and_then(|t| t.as_i64()).map(|t| t == 0).unwrap_or(false)
                || item.get("file").and_then(|f| f.as_bool()).map(|f| !f).unwrap_or(false);
            files.push(QuarkFile {
                fid,
                pdir_fid: item
                    .get("pdir_fid")
                    .and_then(|f| f.as_str())
                    .unwrap_or(pdir_fid)
                    .to_string(),
                name: item.get("file_name").or_else(|| item.get("name")).and_then(|n| n.as_str()).unwrap_or("").to_string(),
                size: item.get("size").and_then(|s| s.as_i64()).unwrap_or(0),
                dir,
                modified_at: item
                    .get("updated_at")
                    .or_else(|| item.get("l_updated_at"))
                    .and_then(|t| t.as_i64())
                    .unwrap_or(0),
                duration: item
                    .get("duration")
                    .and_then(|d| d.as_f64().or_else(|| d.as_i64().map(|i| i as f64)))
                    .unwrap_or(0.0),
                category: item.get("category").and_then(|c| c.as_i64()).unwrap_or(0),
            });
        }
        Ok((files, total))
    }

    // ---------------- 播放地址 ----------------

    /// 获取视频播放地址，优先原画，失败时回退转码流
    pub async fn play_source(&self, fid: &str, prefer_original: bool) -> CoreResult<PlaySource> {
        let cookie = self.cookie().ok_or(CoreError::NotLoggedIn)?;

        if prefer_original {
            if let Ok(src) = self.original_source(fid, &cookie).await {
                return Ok(src);
            }
            // 非会员等场景原画不可用，静默回退转码
        }

        let resp = self
            .http
            .post(play_url())
            .headers(self.auth_headers()?)
            .query(&COMMON_PARAMS)
            .json(&json!({
                "fid": fid,
                "resolutions": "normal,low,high,super,2k,4k",
                "supports": "fmp4_av,m3u8,dolby_vision",
            }))
            .send()
            .await?;
        let v: Value = resp.json().await?;
        Self::check_api_error(&v)?;

        let list = v.pointer("/data/video_list").and_then(|l| l.as_array()).cloned().unwrap_or_default();
        // 按清晰度优先级挑选最高可用
        let priority = ["4k", "2k", "super", "high", "normal", "low"];
        let mut best: Option<(&Value, &str)> = None;
        for res in priority {
            if let Some(item) = list.iter().find(|item| {
                let r = item.get("resolution").and_then(|r| r.as_str()).unwrap_or("");
                let url = item.get("video_info").and_then(|vi| vi.get("url")).and_then(|u| u.as_str()).unwrap_or("");
                r.eq_ignore_ascii_case(res) && !url.is_empty()
            }) {
                best = Some((item, res));
                break;
            }
        }
        let (item, res) = best.ok_or_else(|| CoreError::QuarkApi { code: -1, msg: "未获取到可用播放地址".into() })?;
        let url = item
            .pointer("/video_info/url")
            .and_then(|u| u.as_str())
            .unwrap()
            .to_string();
        Ok(PlaySource { url, resolution: res.to_string(), cookie, is_original: false })
    }

    /// 获取文件原画下载直链（原画播放与图片查看共用）
    pub async fn download_url(&self, fid: &str) -> CoreResult<String> {
        let resp = self
            .http
            .post(download_url())
            .headers(self.auth_headers()?)
            .query(&COMMON_PARAMS)
            .json(&json!({ "fids": [fid] }))
            .send()
            .await?;
        let v: Value = resp.json().await?;
        Self::check_api_error(&v)?;
        v.pointer("/data/0/download_url")
            .and_then(|u| u.as_str())
            .map(|s| s.to_string())
            .ok_or_else(|| CoreError::QuarkApi { code: -1, msg: "未获取到原画直链".into() })
    }

    async fn original_source(&self, fid: &str, cookie: &str) -> CoreResult<PlaySource> {
        let url = self.download_url(fid).await?;
        Ok(PlaySource { url, resolution: "original".into(), cookie: cookie.to_string(), is_original: true })
    }

    /// 获取全部可选画质（含原画）及本次应使用的源
    pub async fn play_catalog(&self, fid: &str, prefer_original: bool) -> CoreResult<PlayCatalog> {
        let cookie = self.cookie().ok_or(CoreError::NotLoggedIn)?;

        let original = self.original_source(fid, &cookie).await.ok();
        let mut sources: Vec<PlaySource> = Vec::new();
        if let Some(src) = &original {
            sources.push(src.clone());
        }

        let resp = self
            .http
            .post(play_url())
            .headers(self.auth_headers()?)
            .query(&COMMON_PARAMS)
            .json(&json!({
                "fid": fid,
                "resolutions": "normal,low,high,super,2k,4k",
                "supports": "fmp4_av,m3u8,dolby_vision",
            }))
            .send()
            .await?;
        let v: Value = resp.json().await?;
        Self::check_api_error(&v)?;

        // 收集全部有效转码流，按清晰度从高到低排列
        let list = v.pointer("/data/video_list").and_then(|l| l.as_array()).cloned().unwrap_or_default();
        let priority = ["4k", "2k", "super", "high", "normal", "low"];
        for res in priority {
            if let Some(item) = list.iter().find(|item| {
                let r = item.get("resolution").and_then(|r| r.as_str()).unwrap_or("");
                let url = item.get("video_info").and_then(|vi| vi.get("url")).and_then(|u| u.as_str()).unwrap_or("");
                r.eq_ignore_ascii_case(res) && !url.is_empty()
            }) {
                let url = item
                    .pointer("/video_info/url")
                    .and_then(|u| u.as_str())
                    .unwrap_or_default()
                    .to_string();
                sources.push(PlaySource { url, resolution: res.to_string(), cookie: cookie.clone(), is_original: false });
            }
        }

        let current = if prefer_original {
            original.clone().or_else(|| sources.iter().find(|s| !s.is_original).cloned())
        } else {
            sources.iter().find(|s| !s.is_original).cloned().or_else(|| original.clone())
        };
        let current = current.ok_or_else(|| CoreError::QuarkApi { code: -1, msg: "未获取到可用播放地址".into() })?;
        Ok(PlayCatalog { current, sources })
    }

    /// 下载文件到本地（图片查看使用），返回本地路径
    pub async fn download_to_file(&self, fid: &str, output: &Path) -> CoreResult<PathBuf> {
        let url = self.download_url(fid).await?;
        let resp = self.http.get(url).headers(self.auth_headers()?).send().await?;
        let status = resp.status();
        let bytes = resp.bytes().await?;
        if !status.is_success() || bytes.is_empty() {
            return Err(CoreError::Internal(format!("下载失败: HTTP {status}")));
        }
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent).map_err(|e| CoreError::Internal(e.to_string()))?;
        }
        std::fs::write(output, &bytes).map_err(|e| CoreError::Internal(e.to_string()))?;
        Ok(output.to_path_buf())
    }

    // ---------------- 账号信息 ----------------

    pub async fn account_info(&self) -> CoreResult<AccountInfo> {
        let resp = self
            .http
            .get(user_info_url())
            .headers(self.auth_headers()?)
            .query(&COMMON_PARAMS)
            .send()
            .await?;
        let v: Value = resp.json().await?;
        Self::check_api_error(&v)?;
        Ok(AccountInfo {
            nickname: v.pointer("/data/nickname").and_then(|n| n.as_str()).unwrap_or("夸克用户").to_string(),
            avatar: v.pointer("/data/avatar_url").and_then(|a| a.as_str()).map(|s| s.to_string()),
            is_member: v
                .pointer("/data/member_type")
                .and_then(|m| m.as_str())
                .map(|s| s != "NORMAL")
                .unwrap_or(false),
        })
    }
}

impl Default for QuarkClient {
    fn default() -> Self {
        Self::new()
    }
}

/// 从响应头收集 Set-Cookie 的 name=value 对
fn collect_cookies(resp: &reqwest::Response) -> Vec<String> {
    resp.headers()
        .get_all(reqwest::header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .map(|s| s.split(';').next().unwrap_or("").trim().to_string())
        .filter(|s| s.contains('='))
        .collect()
}

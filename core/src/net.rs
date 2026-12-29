//! 网络辅助：本地代理探测。
//!
//! 企业网络对网盘 CDN 域名的 DNS 拦截 / TLS 证书替换是间歇性的：直连时
//! `dl-pc-*.pds.quark.cn` 可能被解析到拦截页（如 1.1.1.2:80）导致播放与封面
//! 全部失败。此时本机运行的代理客户端（v2rayN 等，socks5 10808 / http 10809）
//! 是唯一可靠通道：流量经代理后由远端解析 DNS，可绕过本地拦截。
//!
//! 探测优先级：环境变量（HTTPS_PROXY/ALL_PROXY 等）> 本机 socks5:10808 > http:10809。

use std::net::{SocketAddr, TcpStream};
use std::sync::OnceLock;
use std::time::Duration;

static PROXY_URL: OnceLock<Option<String>> = OnceLock::new();

/// 返回可用的代理 URL（socks5h:// 或 http://），None 表示无代理、保持直连。
pub fn local_proxy_url() -> Option<&'static str> {
    local_proxy().as_deref()
}

fn local_proxy() -> &'static Option<String> {
    PROXY_URL.get_or_init(detect)
}

fn detect() -> Option<String> {
    for key in ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"] {
        if let Ok(v) = std::env::var(key) {
            let v = v.trim().to_string();
            if !v.is_empty() {
                return Some(v);
            }
        }
    }
    for (addr, url) in [
        ("127.0.0.1:10808", "socks5h://127.0.0.1:10808"),
        ("127.0.0.1:10809", "http://127.0.0.1:10809"),
    ] {
        let addr: SocketAddr = addr.parse().expect("static addr");
        if TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_ok() {
            return Some(url.to_string());
        }
    }
    None
}

/// 把检测到的代理配置进 reqwest ClientBuilder；socks 依赖 reqwest 的 socks feature。
pub fn apply_to_reqwest(
    builder: reqwest::ClientBuilder,
) -> reqwest::ClientBuilder {
    match local_proxy_url() {
        Some(url) => match reqwest::Proxy::all(url) {
            Ok(proxy) => builder.proxy(proxy),
            Err(_) => builder,
        },
        None => builder,
    }
}

/// 把代理写入当前进程环境变量，供 mpv 内的 libcurl 读取（curl 支持 socks5h）。
pub fn apply_to_process_env() {
    if let Some(url) = local_proxy_url() {
        std::env::set_var("HTTPS_PROXY", url);
        std::env::set_var("HTTP_PROXY", url);
        std::env::set_var("ALL_PROXY", url);
        log::info!("检测到本地代理，网络流量将走代理: {url}");
    }
}

use crate::models::{CustomParserRules, TrafficSnapshot};
use crate::sam_parser::{extract_candidate_links, is_login_or_expired_page, parse_sam_response};
use encoding_rs::GB18030;
use reqwest::header::{COOKIE, REFERER, USER_AGENT};
use reqwest::{Client, redirect::Policy};
use std::time::Duration;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SamFetchError {
    #[error("会话已过期，请重新登录输入验证码")]
    SessionExpired,
    #[error("无法连接校园网服务 ({0})")]
    NetworkOffline(String),
    #[error("已登录但未在当前页面解析到流量数据，请检查目标页面或在设置中校准")]
    ParseFailed {
        url: String,
        html: String,
    },
    #[error("尚未登录校园网自助服务")]
    NoCookies,
}

/// Decode HTTP response bytes cleanly for both UTF-8 and GBK/GB2312/GB18030 Ruijie SAM portals.
pub fn decode_sam_bytes(bytes: &[u8], content_type: Option<&str>) -> String {
    let ct_lower = content_type.unwrap_or("").to_ascii_lowercase();
    if ct_lower.contains("gbk") || ct_lower.contains("gb2312") || ct_lower.contains("gb18030") {
        let (cow, _, _) = GB18030.decode(bytes);
        return cow.into_owned();
    }

    // Check ASCII prefix for <meta charset="gbk/gb2312">
    let prefix_len = bytes.len().min(2048);
    let prefix_ascii = String::from_utf8_lossy(&bytes[..prefix_len]).to_ascii_lowercase();
    if prefix_ascii.contains("charset=gbk")
        || prefix_ascii.contains("charset=gb2312")
        || prefix_ascii.contains("charset=\"gbk\"")
        || prefix_ascii.contains("charset=\"gb2312\"")
    {
        let (cow, _, _) = GB18030.decode(bytes);
        return cow.into_owned();
    }

    // Try UTF-8 first; if invalid UTF-8 sequences exist, fall back to GB18030 (superset of GBK)
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => {
            let (cow, _, _) = GB18030.decode(bytes);
            cow.into_owned()
        }
    }
}

pub struct SamHttpClient {
    client: Client,
}

impl SamHttpClient {
    pub fn new() -> Result<Self, reqwest::Error> {
        let client = Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(12))
            .redirect(Policy::limited(5))
            .build()?;
        Ok(Self { client })
    }

    /// Lightweight reachability check for detecting when the PC reconnects to HQU campus network.
    pub async fn is_portal_reachable(&self, portal_url: &str) -> bool {
        self.client
            .head(portal_url)
            .timeout(Duration::from_secs(3))
            .send()
            .await
            .is_ok()
    }

    async fn get_text(&self, url: &str, cookie_header: &str, referer: &str) -> Result<(String, String), SamFetchError> {
        let resp = self
            .client
            .get(url)
            .header(COOKIE, cookie_header)
            .header(REFERER, referer)
            .header(
                USER_AGENT,
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0",
            )
            .send()
            .await
            .map_err(|e| SamFetchError::NetworkOffline(e.to_string()))?;

        let final_url = resp.url().to_string();
        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());

        let bytes = resp
            .bytes()
            .await
            .map_err(|e| SamFetchError::NetworkOffline(e.to_string()))?;

        let body = decode_sam_bytes(&bytes, content_type.as_deref());
        Ok((final_url, body))
    }

    /// Poll the saved flow page URL (and up to 3 discovered frame/flow subpages if needed)
    /// using the authenticated Cookie header extracted after manual WebView2 login.
    pub async fn fetch_traffic(
        &self,
        target_url: &str,
        portal_url: &str,
        cookie_header: &str,
        custom_rules: &CustomParserRules,
    ) -> Result<(TrafficSnapshot, String), SamFetchError> {
        if cookie_header.trim().is_empty() {
            return Err(SamFetchError::NoCookies);
        }

        let (final_url, body) = self.get_text(target_url, cookie_header, portal_url).await?;

        if is_login_or_expired_page(&body, &final_url) {
            return Err(SamFetchError::SessionExpired);
        }

        if let Some(snap) = parse_sam_response(&body, &final_url, custom_rules) {
            return Ok((snap, final_url));
        }

        // Follow discovered frames / traffic links (classic Ruijie SAM JSF uses framesets)
        let candidates = extract_candidate_links(&body, &final_url);
        for (_, sub_url) in candidates.into_iter().take(4) {
            if sub_url == final_url {
                continue;
            }
            if let Ok((sub_final, sub_body)) =
                self.get_text(&sub_url, cookie_header, &final_url).await
            {
                if is_login_or_expired_page(&sub_body, &sub_final) {
                    continue;
                }
                if let Some(snap) = parse_sam_response(&sub_body, &sub_final, custom_rules) {
                    return Ok((snap, sub_final));
                }
            }
        }

        Err(SamFetchError::ParseFailed {
            url: final_url,
            html: body,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decode_gbk_bytes() {
        let original = "<html><head><meta charset=\"gb2312\"></head><body>剩余流量：42.35 GB</body></html>";
        let (gbk_bytes, _, _) = GB18030.encode(original);
        let decoded = decode_sam_bytes(&gbk_bytes, Some("text/html; charset=GBK"));
        assert!(decoded.contains("剩余流量：42.35 GB"));
    }

    #[test]
    fn test_decode_gbk_without_header() {
        let original = "剩余流量：12.50 GB";
        let (gbk_bytes, _, _) = GB18030.encode(original);
        let decoded = decode_sam_bytes(&gbk_bytes, None);
        assert_eq!(decoded, original);
    }
}

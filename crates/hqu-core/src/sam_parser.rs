use crate::models::{CustomParserRules, DiagnosticResult, TrafficSnapshot};
use chrono::{Local, NaiveDate, Utc};
use regex::Regex;
use scraper::{Html, Selector};
use std::collections::HashMap;
use url::Url;

/// Convert a numeric value + optional unit string into megabytes (MB, 1 GB = 1024 MB).
pub fn parse_flow_to_mb(value: f64, unit: Option<&str>) -> f64 {
    let u = unit.unwrap_or("MB").trim().to_ascii_lowercase();
    match u.as_str() {
        "tb" | "t" | "tib" => value * 1024.0 * 1024.0,
        "gb" | "g" | "gib" | "千兆" => value * 1024.0,
        "mb" | "m" | "mib" | "兆" | "mbyte" => value,
        "kb" | "k" | "kib" => value / 1024.0,
        "b" | "byte" | "bytes" | "字节" => value / (1024.0 * 1024.0),
        _ => value,
    }
}

/// Extract a traffic quantity in MB from a raw string such as:
/// - "42.35 GB"
/// - "43,366.4 MB"
/// - "130 GB 830.80 MB" (compound units summed together, as used by HQU SAM+)
/// - "51200" (uses `default_unit`, usually "MB" or derived from column header)
pub fn extract_flow_mb(text: &str, default_unit: Option<&str>) -> Option<f64> {
    let cleaned = text.replace(',', "").replace('，', "");
    // First try summing all explicit number+unit segments (e.g., "130 GB 830.80 MB")
    let unit_re = Regex::new(
        r"(?i)(\d+(?:\.\d+)?)\s*(TB|TiB|GB|GiB|MB|MiB|KB|KiB|Bytes?|千兆|兆|字节|T|G|M|K|B)\b",
    )
    .ok()?;
    let mut sum_mb = 0.0;
    let mut matched_any = false;
    for caps in unit_re.captures_iter(&cleaned) {
        if let Ok(num) = caps[1].parse::<f64>() {
            if num.is_finite() && num >= 0.0 {
                sum_mb += parse_flow_to_mb(num, Some(&caps[2]));
                matched_any = true;
            }
        }
    }
    if matched_any {
        return Some(sum_mb);
    }

    // Fallback: unitless number (e.g., inside a column titled "已用流量(MB)")
    let bare_re = Regex::new(r"(\d+(?:\.\d+)?)").ok()?;
    let caps = bare_re.captures(&cleaned)?;
    let num: f64 = caps.get(1)?.as_str().parse().ok()?;
    if !num.is_finite() || num < 0.0 {
        return None;
    }
    Some(parse_flow_to_mb(num, default_unit))
}

/// Extract a `(used_mb, total_mb)` pair from slash-delimited traffic strings such as HQU SAM+'s:
/// `"国际下行流量:130 GB 830.80 MB /200 GB 0.00 MB"` or `"57.65 GB / 100 GB"`.
pub fn extract_used_over_total_mb(text: &str) -> Option<(f64, f64)> {
    // Reject pricing expressions like "0.50元/1GB"
    let slash_idx = text.find('/')?;
    let left_raw = &text[..slash_idx];
    let right_raw = &text[slash_idx + 1..];
    if left_raw.contains('元') || right_raw.contains('元') {
        return None;
    }
    // Strip optional prefix before colon (e.g., "国际下行流量:")
    let left = match left_raw.rfind('：').or_else(|| left_raw.rfind(':')) {
        Some(idx) => {
            let sep_len = if left_raw[idx..].starts_with('：') {
                '：'.len_utf8()
            } else {
                1
            };
            &left_raw[idx + sep_len..]
        }
        None => left_raw,
    };

    // Both sides must explicitly contain a traffic unit so we don't match dates like "2026/12"
    let has_unit = |s: &str| {
        let u = s.to_ascii_uppercase();
        u.contains("GB")
            || u.contains("MB")
            || u.contains("KB")
            || u.contains("TB")
            || u.contains('G')
            || u.contains('M')
            || s.contains('兆')
    };
    if !has_unit(left) || !has_unit(right_raw) {
        return None;
    }

    let used_mb = extract_flow_mb(left, None)?;
    let total_mb = extract_flow_mb(right_raw, None)?;
    if total_mb > 0.0 {
        Some((used_mb, total_mb))
    } else {
        None
    }
}

/// Extract currency amount in yuan from text such as "¥28.50", "28.50 元", "28.5".
pub fn extract_balance_yuan(text: &str) -> Option<f64> {
    let lower = text.to_ascii_lowercase();
    if lower.contains("gb") || lower.contains("mb") || lower.contains("kb") {
        return None;
    }
    if Regex::new(r"20\d{2}[-/年.]\d{1,2}").ok()?.is_match(text) {
        return None;
    }
    let cleaned = text.replace(',', "").replace('，', "");
    let re = Regex::new(r"(-?\d+(?:\.\d{1,2})?)").ok()?;
    let caps = re.captures(&cleaned)?;
    let num: f64 = caps.get(1)?.as_str().parse().ok()?;
    if num.is_finite() {
        Some(num)
    } else {
        None
    }
}

/// Extract the billing cycle end date (YYYY-MM-DD).
/// If a date range is present (e.g. "2026-09-05 至 2026-10-05"), returns the LAST valid date.
pub fn extract_cycle_end_date(text: &str) -> Option<String> {
    let re = Regex::new(r"(20\d{2})[-/年.](\d{1,2})[-/月.](\d{1,2})").ok()?;
    let mut last_valid: Option<NaiveDate> = None;
    for caps in re.captures_iter(text) {
        let y: i32 = caps.get(1)?.as_str().parse().ok()?;
        let m: u32 = caps.get(2)?.as_str().parse().ok()?;
        let d: u32 = caps.get(3)?.as_str().parse().ok()?;
        if let Some(date) = NaiveDate::from_ymd_opt(y, m, d) {
            last_valid = Some(date);
        }
    }
    last_valid.map(|d| d.format("%Y-%m-%d").to_string())
}

/// Detect whether an HTML page is a login / session-expired screen rather than a logged-in page.
pub fn is_login_or_expired_page(html: &str, url: &str) -> bool {
    let lower_url = url.to_ascii_lowercase();
    let lower_html = html.to_ascii_lowercase();

    // Check explicit session-timeout text markers
    let timeout_markers = [
        "会话超时",
        "会话已过期",
        "登录超时",
        "请重新登录",
        "尚未登录",
        "session timeout",
        "login_judge",
    ];
    let has_timeout_marker = timeout_markers.iter().any(|m| {
        if m.is_ascii() {
            lower_html.contains(m) || lower_url.contains(m)
        } else {
            html.contains(m)
        }
    });

    // Check for login form signals (password field + captcha/checkcode or login action)
    let doc = Html::parse_document(html);
    let pwd_sel = Selector::parse("input[type='password']").ok();
    let has_password_input = pwd_sel
        .as_ref()
        .map(|s| doc.select(s).next().is_some())
        .unwrap_or(false);

    let has_captcha_signal = lower_html.contains("checkcode")
        || lower_html.contains("verifycode")
        || lower_html.contains("validatecode")
        || lower_html.contains("captcha")
        || html.contains("验证码");

    let has_login_url = lower_url.contains("login") && !lower_url.contains("userself");

    // If the page already clearly contains traffic data labels AND no password box, it's NOT a login page.
    let has_traffic_label = html.contains("剩余流量")
        || html.contains("已用流量")
        || html.contains("套餐流量")
        || html.contains("剩余免费流量");

    if has_traffic_label && !has_password_input {
        return false;
    }

    if has_password_input && (has_captcha_signal || has_login_url || html.contains("登录")) {
        return true;
    }

    if has_timeout_marker && !has_traffic_label {
        return true;
    }

    false
}

/// Extract candidate links and iframe/frame sources that may contain the traffic summary page.
pub fn extract_candidate_links(html: &str, base_url: &str) -> Vec<(String, String)> {
    let doc = Html::parse_document(html);
    let base = Url::parse(base_url).ok();
    let mut results = Vec::new();
    let mut seen = std::collections::HashSet::new();

    let interesting_keywords = [
        "首页",
        "流量",
        "套餐",
        "账户",
        "用户",
        "个人",
        "计费",
        "明细",
        "信息",
        "userself",
        "flow",
        "account",
        "home",
        "index",
        "main",
    ];

    let mut push_url = |label: String, href: &str| {
        let trimmed = href.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("javascript:")
            || trimmed.starts_with('#')
            || trimmed.starts_with("mailto:")
        {
            return;
        }
        let resolved = match &base {
            Some(b) => b
                .join(trimmed)
                .map(|u| u.to_string())
                .unwrap_or_else(|_| trimmed.to_string()),
            None => trimmed.to_string(),
        };
        if seen.insert(resolved.clone()) {
            results.push((label, resolved));
        }
    };

    // Frames & iframes are very common in classic Ruijie SAM JSF portals
    if let Ok(sel) = Selector::parse("iframe[src], frame[src]") {
        for el in doc.select(&sel) {
            if let Some(src) = el.value().attr("src") {
                let name = el
                    .value()
                    .attr("name")
                    .or_else(|| el.value().attr("id"))
                    .unwrap_or("frame");
                push_url(format!("[框架] {}", name), src);
            }
        }
    }

    if let Ok(sel) = Selector::parse("a[href]") {
        for el in doc.select(&sel) {
            if let Some(href) = el.value().attr("href") {
                let text = el.text().collect::<Vec<_>>().join(" ");
                let text = normalize_whitespace(&text);
                let lower_href = href.to_ascii_lowercase();
                if interesting_keywords
                    .iter()
                    .any(|kw| text.contains(kw) || lower_href.contains(kw))
                {
                    let label = if text.is_empty() {
                        href.to_string()
                    } else {
                        text
                    };
                    push_url(label, href);
                }
            }
        }
    }

    results
}

fn normalize_whitespace(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn unit_hint_from_label(label: &str) -> Option<&'static str> {
    let lower = label.to_ascii_lowercase();
    if lower.contains("(gb)")
        || lower.contains("（gb）")
        || lower.contains("(g)")
        || lower.contains("（g）")
        || lower.contains("单位:g")
        || lower.contains("单位：g")
    {
        Some("GB")
    } else if lower.contains("(mb)")
        || lower.contains("（mb）")
        || lower.contains("(m)")
        || lower.contains("（m）")
        || lower.contains("单位:m")
        || lower.contains("单位：m")
    {
        Some("MB")
    } else if lower.contains("(kb)") || lower.contains("（kb）") {
        Some("KB")
    } else {
        None
    }
}

/// Extract key-value pairs from HTML tables, definition lists, and colon-separated text blocks.
fn extract_kv_pairs(html: &str) -> Vec<(String, String)> {
    let doc = Html::parse_document(html);
    let mut pairs = Vec::new();

    // Strategy 1: Table rows (<tr><td>Label</td><td>Value</td>...</tr>)
    if let (Ok(tr_sel), Ok(cell_sel)) = (Selector::parse("tr"), Selector::parse("th, td")) {
        for tr in doc.select(&tr_sel) {
            let cells: Vec<String> = tr
                .select(&cell_sel)
                .map(|c| normalize_whitespace(&c.text().collect::<Vec<_>>().join(" ")))
                .filter(|s| !s.is_empty())
                .collect();

            // Check horizontal header->value pairs inside the same row
            if cells.len() >= 2 {
                let mut i = 0;
                while i + 1 < cells.len() {
                    let k = cells[i].trim_end_matches(&[':', '：', ' '][..]).to_string();
                    let v = cells[i + 1].clone();
                    if !k.is_empty() && k.chars().count() <= 32 {
                        pairs.push((k, v));
                    }
                    i += 2;
                }
            }
            // Also check single cell containing "Label: Value"
            for cell in &cells {
                if let Some((k, v)) = split_colon_pair(cell) {
                    pairs.push((k, v));
                }
            }
        }
    }

    // Strategy 2: Columnar tables (<thead>/first row headers matching data rows below)
    if let (Ok(table_sel), Ok(tr_sel), Ok(cell_sel)) = (
        Selector::parse("table"),
        Selector::parse("tr"),
        Selector::parse("th, td"),
    ) {
        for table in doc.select(&table_sel) {
            let rows: Vec<Vec<String>> = table
                .select(&tr_sel)
                .map(|tr| {
                    tr.select(&cell_sel)
                        .map(|c| normalize_whitespace(&c.text().collect::<Vec<_>>().join(" ")))
                        .collect()
                })
                .filter(|r: &Vec<String>| r.len() >= 2)
                .collect();

            if rows.len() >= 2 && rows[0].len() == rows[1].len() {
                let headers = &rows[0];
                let first_data = &rows[1];
                let looks_like_header = headers.iter().any(|h| {
                    h.contains("流量") || h.contains("套餐") || h.contains("余额") || h.contains("周期")
                });
                if looks_like_header {
                    for (h, v) in headers.iter().zip(first_data.iter()) {
                        if !h.is_empty() && !v.is_empty() {
                            pairs.push((h.clone(), v.clone()));
                        }
                    }
                }
            }
        }
    }

    // Strategy 3: <dl><dt>Label</dt><dd>Value</dd></dl>
    if let (Ok(dt_sel), Ok(dd_sel)) = (Selector::parse("dt"), Selector::parse("dd")) {
        let dts: Vec<String> = doc
            .select(&dt_sel)
            .map(|e| normalize_whitespace(&e.text().collect::<Vec<_>>().join(" ")))
            .collect();
        let dds: Vec<String> = doc
            .select(&dd_sel)
            .map(|e| normalize_whitespace(&e.text().collect::<Vec<_>>().join(" ")))
            .collect();
        for (k, v) in dts.into_iter().zip(dds.into_iter()) {
            pairs.push((k.trim_end_matches(&[':', '：', ' '][..]).to_string(), v));
        }
    }

    // Strategy 4: <li>, <p>, <div>, <span> leaf-ish elements with "Label: Value"
    if let Ok(sel) = Selector::parse("li, p, div, span") {
        for el in doc.select(&sel) {
            let text = normalize_whitespace(&el.text().collect::<Vec<_>>().join(" "));
            if text.chars().count() >= 3 && text.chars().count() <= 80 {
                if let Some((k, v)) = split_colon_pair(&text) {
                    pairs.push((k, v));
                }
            }
        }
    }

    // Strategy 5: Line-based adjacent pairs for modern Ruijie SAM+ card UIs
    // Handles both "剩余流量\n42.35 GB" (label above value) and "42.35 GB\n剩余流量" (value above label),
    // as well as plain innerText captures sent from same-origin iframes.
    let raw_lines: Vec<String> = html
        .lines()
        .map(|l| normalize_whitespace(l))
        .filter(|l| !l.is_empty() && l.chars().count() <= 80)
        .collect();

    let label_hints = [
        "流量", "套餐", "余额", "周期", "到期", "截止", "学号", "用户名", "账号", "状态",
    ];
    let looks_like_label = |s: &str| -> bool {
        s.chars().count() <= 24
            && label_hints.iter().any(|h| s.contains(h))
            && !s.chars().any(|c| c.is_ascii_digit())
            && !s.contains('{')
            && !s.contains(';')
    };
    let looks_like_value = |s: &str| -> bool {
        s.chars().any(|c| c.is_ascii_digit())
            || s.contains("套餐")
            || s.contains("在线")
            || s.contains("正常")
    };

    let mut used_value = vec![false; raw_lines.len()];
    for i in 0..raw_lines.len() {
        let line = &raw_lines[i];
        if let Some((k, v)) = split_colon_pair(line) {
            pairs.push((k, v));
            continue;
        }
        if !looks_like_label(line) {
            continue;
        }

        let prev_is_free_val = i > 0
            && !used_value[i - 1]
            && !looks_like_label(&raw_lines[i - 1])
            && looks_like_value(&raw_lines[i - 1]);
        let next_is_free_val = i + 1 < raw_lines.len()
            && !used_value[i + 1]
            && !looks_like_label(&raw_lines[i + 1])
            && looks_like_value(&raw_lines[i + 1]);
        let next_belongs_to_following_label =
            i + 2 < raw_lines.len() && looks_like_label(&raw_lines[i + 2]);

        let key = line.trim_end_matches(&[':', '：', ' '][..]).to_string();
        if prev_is_free_val && (!next_is_free_val || next_belongs_to_following_label) {
            used_value[i - 1] = true;
            pairs.push((key, raw_lines[i - 1].clone()));
        } else if next_is_free_val {
            used_value[i + 1] = true;
            pairs.push((key, raw_lines[i + 1].clone()));
        }
    }

    pairs
}

fn split_colon_pair(text: &str) -> Option<(String, String)> {
    let idx = text.find('：').or_else(|| text.find(':'))?;
    let sep_len = if text[idx..].starts_with('：') {
        '：'.len_utf8()
    } else {
        1
    };
    let key = text[..idx].trim();
    let val = text[idx + sep_len..].trim();
    if key.is_empty() || val.is_empty() || key.chars().count() > 24 {
        return None;
    }
    // Avoid splitting URLs like http://...
    if val.starts_with("//") {
        return None;
    }
    Some((key.to_string(), val.to_string()))
}

fn find_kv_match(pairs: &[(String, String)], keywords: &[&str]) -> Option<(String, String)> {
    for kw in keywords {
        let kw_lower = kw.to_ascii_lowercase();
        for (k, v) in pairs {
            if k.contains(kw) || k.to_ascii_lowercase().contains(&kw_lower) {
                if !v.trim().is_empty() {
                    return Some((k.clone(), v.clone()));
                }
            }
        }
    }
    None
}

fn apply_custom_flow_regex(pattern: &Option<String>, text: &str) -> Option<f64> {
    let pat = pattern.as_deref()?.trim();
    if pat.is_empty() {
        return None;
    }
    let re = Regex::new(pat).ok()?;
    let caps = re.captures(text)?;
    let num: f64 = caps
        .get(1)?
        .as_str()
        .replace(',', "")
        .parse()
        .ok()?;
    let unit = caps.get(2).map(|m| m.as_str());
    Some(parse_flow_to_mb(num, unit))
}

fn apply_custom_str_regex(pattern: &Option<String>, text: &str) -> Option<String> {
    let pat = pattern.as_deref()?.trim();
    if pat.is_empty() {
        return None;
    }
    let re = Regex::new(pat).ok()?;
    let caps = re.captures(text)?;
    Some(caps.get(1)?.as_str().trim().to_string())
}

/// Try parsing a JSON body directly (for newer Ruijie SAM+ / REST portals).
fn parse_json_payload(body: &str, source_url: &str, today: NaiveDate) -> Option<TrafficSnapshot> {
    let val: serde_json::Value = serde_json::from_str(body.trim()).ok()?;
    let mut flat: HashMap<String, String> = HashMap::new();
    flatten_json("", &val, &mut flat);

    let find_any = |keys: &[&str]| -> Option<String> {
        for target in keys {
            let t = target.to_ascii_lowercase();
            for (k, v) in &flat {
                let kl = k.to_ascii_lowercase();
                if kl == t || kl.ends_with(&format!(".{}", t)) {
                    if !v.is_empty() && v != "null" {
                        return Some(v.clone());
                    }
                }
            }
        }
        None
    };

    let rem = find_any(&[
        "remainingFlow",
        "remainFlow",
        "surplusFlow",
        "leftFlow",
        "remaining_flow",
        "flowLeft",
        "freeFlowLeft",
        "remain",
        "surplus",
        "flowBalance",
    ])
    .and_then(|s| extract_flow_mb(&s, Some("MB")));

    let used = find_any(&[
        "usedFlow",
        "used_flow",
        "consumeFlow",
        "flowUsed",
        "currentUsedFlow",
        "useFlow",
        "used",
    ])
    .and_then(|s| extract_flow_mb(&s, Some("MB")));

    let total = find_any(&[
        "totalFlow",
        "total_flow",
        "packageFlow",
        "packageTotalFlow",
        "cycleFlow",
        "maxFlow",
        "freeFlow",
        "total",
    ])
    .and_then(|s| extract_flow_mb(&s, Some("MB")));

    if rem.is_none() && used.is_none() {
        return None;
    }

    let (remaining_mb, used_mb, total_mb) = reconcile_flow_triple(rem, used, total);

    let mut snap = TrafficSnapshot {
        remaining_mb,
        used_mb,
        total_mb,
        remaining_percent: 0.0,
        package_name: find_any(&[
            "packageName",
            "userGroup",
            "billingName",
            "serviceName",
            "pkgName",
        ]),
        balance_yuan: find_any(&[
            "balance",
            "accountBalance",
            "accountFee",
            "money",
            "leftMoney",
            "fee",
        ])
        .and_then(|s| extract_balance_yuan(&s)),
        cycle_end_date: find_any(&[
            "cycleEnd",
            "cycleEndDate",
            "expireDate",
            "endTime",
            "endDate",
            "nextCycleDate",
            "billCycle",
        ])
        .and_then(|s| extract_cycle_end_date(&s)),
        days_remaining: None,
        daily_budget_mb: None,
        account_name: find_any(&["userName", "account", "userId"]),
        online_state: find_any(&["onlineStatus", "status", "userState"]),
        source_url: source_url.to_string(),
        fetched_at: Utc::now(),
    };
    snap.recompute_derived(today);
    Some(snap)
}

fn flatten_json(prefix: &str, val: &serde_json::Value, out: &mut HashMap<String, String>) {
    match val {
        serde_json::Value::Object(map) => {
            for (k, v) in map {
                let next = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{}.{}", prefix, k)
                };
                flatten_json(&next, v, out);
            }
        }
        serde_json::Value::Array(arr) => {
            for (idx, v) in arr.iter().enumerate() {
                let next = format!("{}[{}]", prefix, idx);
                flatten_json(&next, v, out);
            }
        }
        serde_json::Value::String(s) => {
            out.insert(prefix.to_string(), s.clone());
        }
        serde_json::Value::Number(n) => {
            out.insert(prefix.to_string(), n.to_string());
        }
        serde_json::Value::Bool(b) => {
            out.insert(prefix.to_string(), b.to_string());
        }
        serde_json::Value::Null => {}
    }
}

fn reconcile_flow_triple(
    rem: Option<f64>,
    used: Option<f64>,
    total: Option<f64>,
) -> (f64, f64, f64) {
    match (rem, used, total) {
        (Some(r), Some(u), Some(t)) => (r, u, t.max(r + u)),
        (Some(r), Some(u), None) => (r, u, r + u),
        (Some(r), None, Some(t)) => (r, (t - r).max(0.0), t),
        (None, Some(u), Some(t)) => ((t - u).max(0.0), u, t),
        (Some(r), None, None) => (r, 0.0, 0.0),
        (None, Some(u), None) => (0.0, u, 0.0),
        _ => (0.0, 0.0, 0.0),
    }
}

/// Primary multi-strategy parser for Ruijie SAM HTML/JSON/text responses.
pub fn parse_sam_response(
    body: &str,
    source_url: &str,
    custom_rules: &CustomParserRules,
) -> Option<TrafficSnapshot> {
    parse_sam_response_on_date(body, source_url, custom_rules, Local::now().date_naive())
}

pub fn parse_sam_response_on_date(
    body: &str,
    source_url: &str,
    custom_rules: &CustomParserRules,
    today: NaiveDate,
) -> Option<TrafficSnapshot> {
    // 1. Check JSON first if body looks like JSON
    let trimmed = body.trim();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        if let Some(snap) = parse_json_payload(trimmed, source_url, today) {
            return Some(snap);
        }
    }

    // 2. Extract structured key-value pairs + flat plain text
    let pairs = extract_kv_pairs(body);
    let doc = Html::parse_document(body);
    let plain_text = normalize_whitespace(&doc.root_element().text().collect::<Vec<_>>().join(" "));

    // 3. Apply custom regex rules first (highest priority)
    let mut rem = apply_custom_flow_regex(&custom_rules.remaining_regex, body)
        .or_else(|| apply_custom_flow_regex(&custom_rules.remaining_regex, &plain_text));
    let mut used = apply_custom_flow_regex(&custom_rules.used_regex, body)
        .or_else(|| apply_custom_flow_regex(&custom_rules.used_regex, &plain_text));
    let mut total = apply_custom_flow_regex(&custom_rules.total_regex, body)
        .or_else(|| apply_custom_flow_regex(&custom_rules.total_regex, &plain_text));

    let mut balance = apply_custom_str_regex(&custom_rules.balance_regex, &plain_text)
        .and_then(|s| extract_balance_yuan(&s));
    let mut package_name = apply_custom_str_regex(&custom_rules.package_regex, &plain_text);
    let mut cycle_end_date = apply_custom_str_regex(&custom_rules.cycle_end_regex, &plain_text)
        .and_then(|s| extract_cycle_end_date(&s));

    // 4a. Check HQU SAM+ combined "套餐流量 (已用量/总免费量)" -> "国际下行流量:130 GB 830.80 MB /200 GB 0.00 MB"
    if used.is_none() && total.is_none() {
        for (k, v) in &pairs {
            if k.contains("流量") || k.contains("已用量") || v.contains("流量") {
                if let Some((u_mb, t_mb)) = extract_used_over_total_mb(v) {
                    used = Some(u_mb);
                    total = Some(t_mb);
                    break;
                }
            }
        }
    }

    // Also scan full plain text for HQU's "国际下行流量: <used> / <total>" or "<used> / <total>" after "已用量/总免费量"
    if used.is_none() && total.is_none() {
        let slash_re = Regex::new(
            r"(?i)(?:国际下行流量|国内流量|下行流量|套餐流量|总免费量\)?)\s*[:：]?\s*((?:\d+(?:\.\d+)?\s*(?:TB|GB|MB|KB|G|M|K|B)\s*)+)/\s*((?:\d+(?:\.\d+)?\s*(?:TB|GB|MB|KB|G|M|K|B)\s*)+)",
        )
        .ok();
        if let Some(caps) = slash_re.and_then(|r| r.captures(&plain_text)) {
            if let (Some(u_mb), Some(t_mb)) = (
                extract_flow_mb(&caps[1], None),
                extract_flow_mb(&caps[2], None),
            ) {
                if t_mb > 0.0 {
                    used = Some(u_mb);
                    total = Some(t_mb);
                }
            }
        }
    }

    // 4b. Structured KV matching for Ruijie SAM standard Chinese/English labels
    if rem.is_none() {
        if let Some((k, v)) = find_kv_match(
            &pairs,
            &[
                "套餐剩余流量",
                "周期剩余流量",
                "剩余免费流量",
                "剩余套餐流量",
                "当前剩余流量",
                "剩余流量",
                "可用流量",
                "Remaining Flow",
            ],
        ) {
            rem = extract_flow_mb(&v, unit_hint_from_label(&k));
        }
    }

    if used.is_none() {
        if let Some((k, v)) = find_kv_match(
            &pairs,
            &[
                "本周期已用流量",
                "周期已用流量",
                "当月已用流量",
                "套餐已用流量",
                "已使用流量",
                "已用流量",
                "使用流量",
                "消费流量",
                "Used Flow",
            ],
        ) {
            used = extract_flow_mb(&v, unit_hint_from_label(&k));
        }
    }

    if total.is_none() {
        if let Some((k, v)) = find_kv_match(
            &pairs,
            &[
                "周期总流量",
                "套餐总流量",
                "套餐流量",
                "总流量",
                "免费流量",
                "包含流量",
                "周期流量",
                "Total Flow",
            ],
        ) {
            if let Some((u_mb, t_mb)) = extract_used_over_total_mb(&v) {
                if used.is_none() {
                    used = Some(u_mb);
                }
                total = Some(t_mb);
            } else {
                total = extract_flow_mb(&v, unit_hint_from_label(&k));
            }
        }
    }

    // 5. Regex fallback across flat plain text for inline labels
    if rem.is_none() {
        let re = Regex::new(
            r"(?i)(?:套餐剩余流量|周期剩余流量|剩余免费流量|剩余流量|可用流量)\s*[:：]?\s*(\d+(?:,\d{3})*(?:\.\d+)?)\s*(TB|GB|MB|KB|T|G|M|K|兆|B)?",
        )
        .ok();
        if let Some(caps) = re.and_then(|r| r.captures(&plain_text)) {
            if let Ok(num) = caps[1].replace(',', "").parse::<f64>() {
                rem = Some(parse_flow_to_mb(num, caps.get(2).map(|m| m.as_str())));
            }
        }
    }

    if used.is_none() {
        let re = Regex::new(
            r"(?i)(?:本周期已用流量|周期已用流量|当月已用流量|已使用流量|已用流量|使用流量)\s*[:：]?\s*(\d+(?:,\d{3})*(?:\.\d+)?)\s*(TB|GB|MB|KB|T|G|M|K|兆|B)?",
        )
        .ok();
        if let Some(caps) = re.and_then(|r| r.captures(&plain_text)) {
            if let Ok(num) = caps[1].replace(',', "").parse::<f64>() {
                used = Some(parse_flow_to_mb(num, caps.get(2).map(|m| m.as_str())));
            }
        }
    }

    if total.is_none() {
        let re = Regex::new(
            r"(?i)(?:周期总流量|套餐总流量|套餐流量|总流量|免费流量)\s*[:：]?\s*(\d+(?:,\d{3})*(?:\.\d+)?)\s*(TB|GB|MB|KB|T|G|M|K|兆|B)?",
        )
        .ok();
        if let Some(caps) = re.and_then(|r| r.captures(&plain_text)) {
            if let Ok(num) = caps[1].replace(',', "").parse::<f64>() {
                total = Some(parse_flow_to_mb(num, caps.get(2).map(|m| m.as_str())));
            }
        }
    }

    if rem.is_none() && used.is_none() {
        return None;
    }

    // Extract metadata fields
    if balance.is_none() {
        if let Some((_, v)) = find_kv_match(
            &pairs,
            &["账户余额", "当前余额", "可用余额", "预存款", "余额"],
        ) {
            balance = extract_balance_yuan(&v);
        }
    }

    if package_name.is_none() {
        if let Some((_, v)) = find_kv_match(
            &pairs,
            &["当前套餐", "计费套餐", "用户套餐", "套餐名称", "计费策略", "用户组"],
        ) {
            // Strip inline action links such as "(变更)" / "（变更）"
            let cleaned_pkg = v
                .replace("(变更)", "")
                .replace("（变更）", "")
                .trim()
                .to_string();
            if !cleaned_pkg.is_empty() && cleaned_pkg.chars().count() <= 40 {
                package_name = Some(cleaned_pkg);
            }
        }
    }

    if cycle_end_date.is_none() {
        if let Some((_, v)) = find_kv_match(
            &pairs,
            &[
                "周期时间范围",
                "周期到期",
                "计费周期",
                "周期结束",
                "到期日期",
                "到期时间",
                "下次扣费",
                "截止日期",
            ],
        ) {
            cycle_end_date = extract_cycle_end_date(&v);
        }
    }

    let explicit_days_remaining = find_kv_match(&pairs, &["套餐剩余天数", "周期剩余天数", "剩余天数"])
        .and_then(|(_, v)| {
            Regex::new(r"(\d+)")
                .ok()
                .and_then(|re| re.captures(&v))
                .and_then(|c| c[1].parse::<i64>().ok())
        });

    let account_name = find_kv_match(&pairs, &["用户名", "账号", "学号", "登录名"])
        .map(|(_, v)| v.trim().to_string())
        .filter(|s| !s.is_empty() && s.chars().count() <= 32);

    let online_state = find_kv_match(&pairs, &["用户状态", "在线状态", "账号状态", "当前状态"])
        .map(|(_, v)| v.trim().to_string())
        .filter(|s| !s.is_empty() && s.chars().count() <= 24);

    let (remaining_mb, used_mb, total_mb) = reconcile_flow_triple(rem, used, total);

    let mut snap = TrafficSnapshot {
        remaining_mb,
        used_mb,
        total_mb,
        remaining_percent: 0.0,
        package_name,
        balance_yuan: balance,
        cycle_end_date,
        days_remaining: explicit_days_remaining,
        daily_budget_mb: None,
        account_name,
        online_state,
        source_url: source_url.to_string(),
        fetched_at: Utc::now(),
    };
    snap.recompute_derived(today);
    if let Some(d) = explicit_days_remaining {
        if snap.days_remaining.is_none() {
            snap.days_remaining = Some(d);
            if d > 0 {
                snap.daily_budget_mb = Some(snap.remaining_mb.max(0.0) / d as f64);
            }
        }
    }
    Some(snap)
}

/// Produce a privacy-safe diagnostic summary of a captured SAM page so users can calibrate or report layout differences
/// without exposing student IDs, names, IPs, MAC addresses, or phone numbers.
pub fn diagnose_sam_page(
    html: &str,
    url: &str,
    custom_rules: &CustomParserRules,
) -> DiagnosticResult {
    let is_login = is_login_or_expired_page(html, url);
    let parsed = if is_login {
        None
    } else {
        parse_sam_response(html, url, custom_rules)
    };
    let candidate_links = extract_candidate_links(html, url);
    let sanitized_excerpt = sanitize_html_for_diagnostic(html);

    let mut parse_notes = Vec::new();
    if is_login {
        parse_notes.push("检测到登录页或会话已过期（含密码/验证码表单）。".to_string());
    } else if let Some(ref s) = parsed {
        parse_notes.push(format!(
            "解析成功：剩余 {:.2} GB / 已用 {:.2} GB / 总额 {:.2} GB。",
            s.remaining_gb(),
            s.used_gb(),
            s.total_gb()
        ));
        if s.cycle_end_date.is_none() {
            parse_notes.push("提示：未识别到计费周期到期日，可在校准规则中补充正则。".to_string());
        }
        if s.balance_yuan.is_none() {
            parse_notes.push("提示：未识别到账户余额（部分页面余额在单独的账户子页中）。".to_string());
        }
    } else {
        parse_notes.push("未在该页面提取到流量字段，请检查下方候选子页链接或配置自定义正则。".to_string());
    }

    DiagnosticResult {
        url: url.to_string(),
        is_login_page: is_login,
        parsed,
        candidate_links,
        sanitized_excerpt,
        parse_notes,
    }
}

pub fn sanitize_html_for_diagnostic(html: &str) -> String {
    let pairs = extract_kv_pairs(html);
    let mut lines = Vec::new();
    if !pairs.is_empty() {
        lines.push("=== 检测到的键值字段 (已脱敏) ===".to_string());
        for (k, v) in pairs.iter().take(40) {
            lines.push(format!("{}: {}", mask_pii(k), mask_pii(v)));
        }
    } else {
        let doc = Html::parse_document(html);
        let text = normalize_whitespace(&doc.root_element().text().collect::<Vec<_>>().join(" "));
        lines.push("=== 页面文本摘要 (已脱敏) ===".to_string());
        let excerpt: String = mask_pii(&text).chars().take(1200).collect();
        lines.push(excerpt);
    }
    lines.join("\n")
}

pub fn mask_pii(input: &str) -> String {
    let mut s = input.to_string();
    // Mask IPv4 addresses
    if let Ok(re) = Regex::new(r"\b(?:\d{1,3}\.){3}\d{1,3}\b") {
        s = re.replace_all(&s, "[IP]").to_string();
    }
    // Mask MAC addresses
    if let Ok(re) = Regex::new(r"(?i)\b(?:[0-9a-f]{2}[:-]){5}[0-9a-f]{2}\b") {
        s = re.replace_all(&s, "[MAC]").to_string();
    }
    // Mask 8-18 digit numbers (student IDs, phone numbers, ID card numbers) while avoiding flow decimals
    if let Ok(re) = Regex::new(r"\b\d{8,18}[Xx]?\b") {
        s = re.replace_all(&s, "[ID/PHONE]").to_string();
    }
    // Mask emails
    if let Ok(re) = Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}") {
        s = re.replace_all(&s, "[EMAIL]").to_string();
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_ruijie_sam_classic_table() {
        let html = r#"
        <html><body>
          <table class="user_info">
            <tr><th>用户名：</th><td>2023123456</td><th>当前套餐：</th><td>学生套餐B（100G）</td></tr>
            <tr><th>已用流量：</th><td>57.65 GB</td><th>剩余流量：</th><td>42.35 GB</td></tr>
            <tr><th>账户余额：</th><td>28.50 元</td><th>计费周期：</th><td>2026-09-05 至 2026-10-05</td></tr>
            <tr><th>在线状态：</th><td>在线</td><th>IP地址：</th><td>10.22.33.44</td></tr>
          </table>
        </body></html>
        "#;
        let today = NaiveDate::from_ymd_opt(2026, 9, 16).unwrap();
        let snap = parse_sam_response_on_date(
            html,
            "http://sam.hqu.edu.cn/selfservice/module/userself/web/userself_index.jsf",
            &CustomParserRules::default(),
            today,
        )
        .expect("should parse classic table");

        assert!((snap.remaining_gb() - 42.35).abs() < 0.01);
        assert!((snap.used_gb() - 57.65).abs() < 0.01);
        assert!((snap.total_gb() - 100.0).abs() < 0.01);
        assert!((snap.remaining_percent - 42.35).abs() < 0.1);
        assert_eq!(snap.package_name.as_deref(), Some("学生套餐B（100G）"));
        assert_eq!(snap.balance_yuan, Some(28.5));
        assert_eq!(snap.cycle_end_date.as_deref(), Some("2026-10-05"));
        assert_eq!(snap.days_remaining, Some(20)); // Sep 16 to Oct 5 inclusive = 20 days
        assert!((snap.daily_budget_mb.unwrap() / 1024.0 - 2.1175).abs() < 0.01);
    }

    #[test]
    fn test_parse_mb_unit_and_header_hint() {
        let html = r#"
        <table>
          <tr><th>套餐流量(GB)</th><th>已用流量(MB)</th><th>剩余流量(MB)</th></tr>
          <tr><td>50</td><td>10240</td><td>40960</td></tr>
        </table>
        "#;
        let today = NaiveDate::from_ymd_opt(2026, 10, 1).unwrap();
        let snap = parse_sam_response_on_date(
            html,
            "http://sam.hqu.edu.cn/selfservice/",
            &CustomParserRules::default(),
            today,
        )
        .expect("should parse columnar table");

        assert!((snap.total_gb() - 50.0).abs() < 0.01);
        assert!((snap.used_gb() - 10.0).abs() < 0.01);
        assert!((snap.remaining_gb() - 40.0).abs() < 0.01);
        assert!((snap.remaining_percent - 80.0).abs() < 0.01);
    }

    #[test]
    fn test_parse_json_sam_plus() {
        let json = r#"{
            "code": 0,
            "data": {
                "userName": "20230001",
                "packageName": "学生套餐A",
                "remainingFlow": "25600 MB",
                "totalFlow": "50 GB",
                "balance": "15.20",
                "cycleEnd": "2026-11-01"
            }
        }"#;
        let today = NaiveDate::from_ymd_opt(2026, 10, 22).unwrap();
        let snap = parse_sam_response_on_date(
            json,
            "http://sam.hqu.edu.cn/api/flow",
            &CustomParserRules::default(),
            today,
        )
        .expect("should parse json");

        assert!((snap.remaining_gb() - 25.0).abs() < 0.01);
        assert!((snap.used_gb() - 25.0).abs() < 0.01);
        assert!((snap.total_gb() - 50.0).abs() < 0.01);
        assert_eq!(snap.balance_yuan, Some(15.2));
        assert_eq!(snap.days_remaining, Some(11));
    }

    #[test]
    fn test_detect_login_page() {
        let login_html = r#"
        <html><body>
          <form action="login_judge.jsf">
            <input name="name" type="text" />
            <input name="password" type="password" />
            <input name="checkcode" type="text" />
            <span>验证码</span>
            <button>登录</button>
          </form>
        </body></html>
        "#;
        assert!(is_login_or_expired_page(
            login_html,
            "http://sam.hqu.edu.cn/selfservice/module/scgroup/web/login_judge.jsf"
        ));
    }

    #[test]
    fn test_custom_regex_override() {
        let html = "<div>MyCustomLeft: 18.5G | MyCustomMax: 50G</div>";
        let rules = CustomParserRules {
            remaining_regex: Some(r"MyCustomLeft:\s*([\d.]+)\s*([GMK]B?)".to_string()),
            total_regex: Some(r"MyCustomMax:\s*([\d.]+)\s*([GMK]B?)".to_string()),
            ..Default::default()
        };
        let today = NaiveDate::from_ymd_opt(2026, 10, 1).unwrap();
        let snap = parse_sam_response_on_date(html, "http://sam.hqu.edu.cn/", &rules, today)
            .expect("custom regex should match");
        assert!((snap.remaining_gb() - 18.5).abs() < 0.01);
        assert!((snap.used_gb() - 31.5).abs() < 0.01);
        assert!((snap.total_gb() - 50.0).abs() < 0.01);
    }

    #[test]
    fn test_mask_pii_and_extract_frames() {
        let frameset_html = r#"
        <html>
          <frameset>
            <frame name="mainFrame" src="module/userself/web/userself_index.jsf" />
          </frameset>
        </html>
        "#;
        let links = extract_candidate_links(
            frameset_html,
            "http://sam.hqu.edu.cn/selfservice/index.jsf",
        );
        assert!(links.iter().any(|(_, u)| {
            u == "http://sam.hqu.edu.cn/selfservice/module/userself/web/userself_index.jsf"
        }));

        let table_html = r#"
        <html><body>
          <table>
            <tr><td>学号</td><td>202312345678</td></tr>
            <tr><td>IP</td><td>10.12.34.56</td></tr>
            <tr><td>MAC</td><td>AA:BB:CC:DD:EE:FF</td></tr>
          </table>
        </body></html>
        "#;
        let sanitized = sanitize_html_for_diagnostic(table_html);
        assert!(!sanitized.contains("202312345678"));
        assert!(!sanitized.contains("10.12.34.56"));
        assert!(!sanitized.contains("AA:BB:CC:DD:EE:FF"));
        assert!(sanitized.contains("[ID/PHONE]"));
        assert!(sanitized.contains("[IP]"));
        assert!(sanitized.contains("[MAC]"));
    }

    #[test]
    fn test_parse_sam_plus_card_innertext() {
        let text = "\
我的套餐
学生套餐B（100G）
42.35 GB
剩余流量
57.65 GB
已用流量
计费周期
2026-09-05 至 2026-10-05
账户余额
28.50 元
";
        let today = NaiveDate::from_ymd_opt(2026, 9, 16).unwrap();
        let snap = parse_sam_response_on_date(
            text,
            "http://sam.hqu.edu.cn/selfservice/module/webcontent/web/package_info.jsf",
            &CustomParserRules::default(),
            today,
        )
        .expect("should parse value-above-label card innerText");

        assert!((snap.remaining_gb() - 42.35).abs() < 0.01);
        assert!((snap.used_gb() - 57.65).abs() < 0.01);
        assert!((snap.total_gb() - 100.0).abs() < 0.01);
        assert_eq!(snap.balance_yuan, Some(28.5));
        assert_eq!(snap.cycle_end_date.as_deref(), Some("2026-10-05"));
    }

    #[test]
    fn test_parse_real_hqu_my_package_screenshot() {
        let html = r#"
        <html><body>
          <h2>我的套餐</h2>
          <div>概览 流量</div>
          <table>
            <tr><td>余额</td><td>0.00元</td></tr>
            <tr><td>消费</td><td>30.00元</td></tr>
            <tr><td>用户状态</td><td>正常</td></tr>
            <tr><td>当前套餐</td><td>套餐C (变更)</td></tr>
            <tr><td>计费策略</td><td>套餐C</td></tr>
            <tr><td></td><td>0.00—200.00GB内免费;200.00GB以上0.50元/1GB</td></tr>
            <tr><td>周期时间范围</td><td>2026-11-26 至 2026-12-25</td></tr>
            <tr><td>套餐剩余天数</td><td>21天</td></tr>
            <tr><td>待扣款</td><td>0.00元</td></tr>
            <tr><td>套餐流量<br/>(已用量/总免费量)</td><td>国际下行流量:130 GB 830.80 MB /200 GB 0.00 MB</td></tr>
          </table>
        </body></html>
        "#;
        let today = NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
        let snap = parse_sam_response_on_date(
            html,
            "http://sam.hqu.edu.cn/selfservice/module/userself/web/package_info.jsf",
            &CustomParserRules::default(),
            today,
        )
        .expect("should parse exact HQU My Package table");

        // 130 * 1024 + 830.80 = 133950.80 MB (~130.81 GB)
        assert!((snap.used_mb - 133_950.80).abs() < 0.05);
        // 200 * 1024 = 204800.00 MB (200.00 GB)
        assert!((snap.total_mb - 204_800.00).abs() < 0.05);
        // Remaining = 70849.20 MB (~69.19 GB)
        assert!((snap.remaining_mb - 70_849.20).abs() < 0.05);
        assert!((snap.remaining_gb() - 69.1887).abs() < 0.01);
        assert_eq!(snap.package_name.as_deref(), Some("套餐C"));
        assert_eq!(snap.balance_yuan, Some(0.0));
        assert_eq!(snap.cycle_end_date.as_deref(), Some("2026-12-25"));
        assert_eq!(snap.days_remaining, Some(21));
        assert_eq!(snap.online_state.as_deref(), Some("正常"));
    }

    #[test]
    fn test_parse_compact_hqu_captured_lines() {
        let compact = "\
余额: 0.00元
消费: 30.00元
用户状态: 正常
当前套餐: 套餐C (变更)
计费策略: 套餐C
0.00—200.00GB内免费;200.00GB以上0.50元/1GB
周期时间范围: 2026-11-26 至 2026-12-25
套餐剩余天数: 21天
待扣款: 0.00元
套餐流量 (已用量/总免费量): 国际下行流量:130 GB 830.80 MB /200 GB 0.00 MB";
        let today = NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
        let snap = parse_sam_response_on_date(
            compact,
            "http://sam.hqu.edu.cn/selfservice/module/userself/web/package_info.jsf",
            &CustomParserRules::default(),
            today,
        )
        .expect("should parse compact HQU captured lines");

        assert!((snap.remaining_gb() - 69.1887).abs() < 0.01);
        assert!((snap.used_gb() - 130.8113).abs() < 0.01);
        assert!((snap.total_gb() - 200.0).abs() < 0.01);
        assert_eq!(snap.package_name.as_deref(), Some("套餐C"));
        assert_eq!(snap.balance_yuan, Some(0.0));
        assert_eq!(snap.cycle_end_date.as_deref(), Some("2026-12-25"));
        assert_eq!(snap.days_remaining, Some(21));
    }
}

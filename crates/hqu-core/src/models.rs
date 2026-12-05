use chrono::{DateTime, Local, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DisplayFormat {
    /// e.g. "余 42.3G · 42%"
    RemainingWithPercent,
    /// e.g. "57.7 / 100G"
    UsedOverTotal,
    /// e.g. "余 42.3G" + live speed on second line
    RemainingWithSpeed,
    /// e.g. "42.3G"
    CompactRemaining,
}

impl Default for DisplayFormat {
    fn default() -> Self {
        Self::RemainingWithPercent
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TaskbarPosition {
    /// Embedded on the right side of the taskbar (just left of TrayNotifyWnd)
    TaskbarRight,
    /// Embedded on the left side of the taskbar
    TaskbarLeft,
    /// Floating mini-bar pinned above taskbar (free horizontal offset)
    FloatingOverlay,
}

impl Default for TaskbarPosition {
    fn default() -> Self {
        Self::TaskbarRight
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FetchMode {
    /// Extract cookies after manual WebView2 login, then poll via lightweight Rust HTTP
    HttpCookiePoll,
    /// Keep a hidden WebView2 page for JS-heavy portals (higher memory, max compatibility)
    WebViewCompat,
}

impl Default for FetchMode {
    fn default() -> Self {
        Self::HttpCookiePoll
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionStatus {
    Online,
    OfflineCached,
    SessionExpired,
    NotConfigured,
    Demo,
}

impl Default for ConnectionStatus {
    fn default() -> Self {
        Self::NotConfigured
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AlertLevel {
    Normal,
    Warning,
    Critical,
    Inactive,
}

impl Default for AlertLevel {
    fn default() -> Self {
        Self::Inactive
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ThemePreference {
    System,
    Dark,
    Light,
}

impl Default for ThemePreference {
    fn default() -> Self {
        Self::System
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomParserRules {
    /// Optional explicit regex with capture group 1 = number, optional group 2 = unit
    pub remaining_regex: Option<String>,
    pub used_regex: Option<String>,
    pub total_regex: Option<String>,
    pub balance_regex: Option<String>,
    pub package_regex: Option<String>,
    pub cycle_end_regex: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub portal_url: String,
    pub flow_page_url: Option<String>,
    pub refresh_interval_minutes: u32,
    pub display_format: DisplayFormat,
    pub show_taskbar_widget: bool,
    pub taskbar_position: TaskbarPosition,
    pub taskbar_offset_x: i32,
    pub warning_gb: f64,
    pub warning_percent: f64,
    pub critical_gb: f64,
    pub critical_percent: f64,
    pub enable_low_traffic_notifications: bool,
    pub enable_session_expired_notifications: bool,
    pub auto_start: bool,
    pub fetch_mode: FetchMode,
    pub theme: ThemePreference,
    pub demo_mode: bool,
    pub custom_rules: CustomParserRules,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            portal_url: "http://sam.hqu.edu.cn/selfservice/".to_string(),
            flow_page_url: None,
            refresh_interval_minutes: 5,
            display_format: DisplayFormat::RemainingWithPercent,
            show_taskbar_widget: true,
            taskbar_position: TaskbarPosition::TaskbarRight,
            taskbar_offset_x: 0,
            warning_gb: 10.0,
            warning_percent: 20.0,
            critical_gb: 3.0,
            critical_percent: 5.0,
            enable_low_traffic_notifications: true,
            enable_session_expired_notifications: true,
            auto_start: false,
            fetch_mode: FetchMode::HttpCookiePoll,
            theme: ThemePreference::System,
            demo_mode: false,
            custom_rules: CustomParserRules::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrafficSnapshot {
    pub remaining_mb: f64,
    pub used_mb: f64,
    pub total_mb: f64,
    pub remaining_percent: f64,
    pub package_name: Option<String>,
    pub balance_yuan: Option<f64>,
    pub cycle_end_date: Option<String>, // YYYY-MM-DD
    pub days_remaining: Option<i64>,
    pub daily_budget_mb: Option<f64>,
    pub account_name: Option<String>,
    pub online_state: Option<String>,
    pub source_url: String,
    pub fetched_at: DateTime<Utc>,
}

impl TrafficSnapshot {
    pub fn recompute_derived(&mut self, today: NaiveDate) {
        if self.total_mb <= 0.0 && (self.remaining_mb > 0.0 || self.used_mb > 0.0) {
            self.total_mb = (self.remaining_mb.max(0.0) + self.used_mb.max(0.0)).max(0.0);
        }
        if self.total_mb > 0.0 {
            self.remaining_percent =
                ((self.remaining_mb / self.total_mb) * 100.0).clamp(0.0, 100.0);
        } else {
            self.remaining_percent = 0.0;
        }
        if let Some(ref end_str) = self.cycle_end_date {
            if let Ok(end_date) = NaiveDate::parse_from_str(end_str, "%Y-%m-%d") {
                let diff = (end_date - today).num_days();
                let days = if diff >= 0 { diff + 1 } else { 0 };
                self.days_remaining = Some(days);
                if days > 0 {
                    self.daily_budget_mb = Some(self.remaining_mb.max(0.0) / days as f64);
                } else {
                    self.daily_budget_mb = Some(0.0);
                }
            }
        }
    }

    pub fn remaining_gb(&self) -> f64 {
        self.remaining_mb / 1024.0
    }

    pub fn used_gb(&self) -> f64 {
        self.used_mb / 1024.0
    }

    pub fn total_gb(&self) -> f64 {
        self.total_mb / 1024.0
    }

    pub fn demo_snapshot() -> Self {
        let today = Local::now().date_naive();
        let cycle_end = today + chrono::Duration::days(19);
        let mut snap = Self {
            remaining_mb: 42.35 * 1024.0,
            used_mb: 57.65 * 1024.0,
            total_mb: 100.0 * 1024.0,
            remaining_percent: 42.35,
            package_name: Some("学生套餐B（100G）".to_string()),
            balance_yuan: Some(28.50),
            cycle_end_date: Some(cycle_end.format("%Y-%m-%d").to_string()),
            days_remaining: None,
            daily_budget_mb: None,
            account_name: Some("演示账号".to_string()),
            online_state: Some("在线".to_string()),
            source_url: "http://sam.hqu.edu.cn/selfservice/".to_string(),
            fetched_at: Utc::now(),
        };
        snap.recompute_derived(today);
        snap
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetSpeed {
    pub download_bps: u64,
    pub upload_bps: u64,
}

impl NetSpeed {
    pub fn format_short(bps: u64) -> String {
        let kb = bps as f64 / 1024.0;
        if kb < 1024.0 {
            format!("{:.0}K/s", kb)
        } else {
            format!("{:.1}M/s", kb / 1024.0)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyUsageEntry {
    pub date: String, // YYYY-MM-DD
    pub used_mb: f64,
    pub start_used_mb: f64,
    pub end_used_mb: f64,
    pub remaining_mb_end: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageHistory {
    pub cycle_id: Option<String>,
    pub last_used_mb: Option<f64>,
    pub days: Vec<DailyUsageEntry>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrendSummary {
    pub days: Vec<DailyUsageEntry>,
    pub today_used_gb: f64,
    pub seven_day_avg_gb: f64,
    pub cycle_total_used_gb: f64,
    pub projected_days_left: Option<f64>,
    pub will_exceed_cycle: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticResult {
    pub url: String,
    pub is_login_page: bool,
    pub parsed: Option<TrafficSnapshot>,
    pub candidate_links: Vec<(String, String)>,
    pub sanitized_excerpt: String,
    pub parse_notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStatePayload {
    pub status: ConnectionStatus,
    pub alert_level: AlertLevel,
    pub snapshot: Option<TrafficSnapshot>,
    pub trend: TrendSummary,
    pub net_speed: NetSpeed,
    pub config: AppConfig,
    pub has_saved_credentials: bool,
    pub saved_username: Option<String>,
    pub last_error: Option<String>,
    pub taskbar_text: String,
    pub taskbar_subtext: Option<String>,
    pub taskbar_progress: Option<f64>,
}

pub fn format_taskbar_display(
    status: ConnectionStatus,
    snapshot: Option<&TrafficSnapshot>,
    format: DisplayFormat,
    net_speed: &NetSpeed,
) -> (String, Option<String>, Option<f64>) {
    let Some(snap) = snapshot else {
        return match status {
            ConnectionStatus::SessionExpired => ("需重新登录".to_string(), None, None),
            ConnectionStatus::OfflineCached => ("校园网离线".to_string(), None, None),
            _ => ("未登录 SAM".to_string(), None, None),
        };
    };

    let rem_gb = snap.remaining_gb();
    let used_gb = snap.used_gb();
    let total_gb = snap.total_gb();
    let pct = snap.remaining_percent;

    let prefix = match status {
        ConnectionStatus::OfflineCached => "离线 ",
        ConnectionStatus::SessionExpired => "过期 ",
        _ => "",
    };

    let fmt_gb = |v: f64| -> String {
        if v >= 100.0 {
            format!("{:.0}G", v)
        } else if v >= 10.0 {
            format!("{:.1}G", v)
        } else {
            format!("{:.2}G", v)
        }
    };

    let primary = match format {
        DisplayFormat::RemainingWithPercent => {
            if total_gb > 0.0 {
                format!("{}余 {} · {:.0}%", prefix, fmt_gb(rem_gb), pct)
            } else {
                format!("{}余 {}", prefix, fmt_gb(rem_gb))
            }
        }
        DisplayFormat::UsedOverTotal => {
            if total_gb > 0.0 {
                format!("{}{} / {}", prefix, fmt_gb(used_gb), fmt_gb(total_gb))
            } else {
                format!("{}已用 {}", prefix, fmt_gb(used_gb))
            }
        }
        DisplayFormat::RemainingWithSpeed => {
            format!("{}余 {}", prefix, fmt_gb(rem_gb))
        }
        DisplayFormat::CompactRemaining => {
            format!("{}{}", prefix, fmt_gb(rem_gb))
        }
    };

    let subtext = match format {
        DisplayFormat::RemainingWithSpeed => Some(format!(
            "↓{} ↑{}",
            NetSpeed::format_short(net_speed.download_bps),
            NetSpeed::format_short(net_speed.upload_bps)
        )),
        _ => None,
    };

    let progress = if total_gb > 0.0 {
        Some((pct / 100.0).clamp(0.0, 1.0))
    } else {
        None
    };

    (primary, subtext, progress)
}

use crate::models::{AlertLevel, AppConfig, ConnectionStatus, TrafficSnapshot};
use chrono::{DateTime, Duration, Utc};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingNotification {
    LowTrafficWarning { remaining_gb: String, percent: u32 },
    LowTrafficCritical { remaining_gb: String, percent: u32 },
    SessionExpired,
}

pub fn evaluate_alert_level(
    status: ConnectionStatus,
    snapshot: Option<&TrafficSnapshot>,
    config: &AppConfig,
) -> AlertLevel {
    if matches!(
        status,
        ConnectionStatus::OfflineCached
            | ConnectionStatus::SessionExpired
            | ConnectionStatus::NotConfigured
    ) {
        return AlertLevel::Inactive;
    }

    let Some(snap) = snapshot else {
        return AlertLevel::Inactive;
    };

    let rem_gb = snap.remaining_gb();
    let pct = snap.remaining_percent;
    let has_total = snap.total_mb > 0.0;

    if rem_gb <= config.critical_gb || (has_total && pct <= config.critical_percent) {
        AlertLevel::Critical
    } else if rem_gb <= config.warning_gb || (has_total && pct <= config.warning_percent) {
        AlertLevel::Warning
    } else {
        AlertLevel::Normal
    }
}

/// Stateful notification deduplicator so warnings/session alerts never spam every poll interval.
#[derive(Debug, Default)]
pub struct AlertTracker {
    last_notified_level: Option<AlertLevel>,
    last_low_traffic_at: Option<DateTime<Utc>>,
    session_expired_notified: bool,
}

impl AlertTracker {
    pub fn check_traffic(
        &mut self,
        status: ConnectionStatus,
        snapshot: Option<&TrafficSnapshot>,
        config: &AppConfig,
        now: DateTime<Utc>,
    ) -> Option<PendingNotification> {
        if status == ConnectionStatus::SessionExpired {
            if config.enable_session_expired_notifications && !self.session_expired_notified {
                self.session_expired_notified = true;
                return Some(PendingNotification::SessionExpired);
            }
            return None;
        }

        if status == ConnectionStatus::Online {
            self.session_expired_notified = false;
        }

        let level = evaluate_alert_level(status, snapshot, config);
        if !config.enable_low_traffic_notifications {
            self.last_notified_level = Some(level);
            return None;
        }

        let Some(snap) = snapshot else {
            return None;
        };

        let cooldown_passed = self
            .last_low_traffic_at
            .map(|t| now - t >= Duration::hours(6))
            .unwrap_or(true);

        let escalated = match (self.last_notified_level, level) {
            (Some(AlertLevel::Critical), AlertLevel::Critical) => cooldown_passed,
            (Some(AlertLevel::Warning), AlertLevel::Warning) => cooldown_passed,
            (_, AlertLevel::Critical) => true,
            (Some(AlertLevel::Critical), AlertLevel::Warning) => false,
            (_, AlertLevel::Warning) => true,
            _ => false,
        };

        self.last_notified_level = Some(level);

        if !escalated {
            return None;
        }

        self.last_low_traffic_at = Some(now);
        let rem_str = format!("{:.2}", snap.remaining_gb());
        let pct = snap.remaining_percent.round() as u32;

        match level {
            AlertLevel::Critical => Some(PendingNotification::LowTrafficCritical {
                remaining_gb: rem_str,
                percent: pct,
            }),
            AlertLevel::Warning => Some(PendingNotification::LowTrafficWarning {
                remaining_gb: rem_str,
                percent: pct,
            }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn snap_with(rem_gb: f64, total_gb: f64) -> TrafficSnapshot {
        let mut s = TrafficSnapshot {
            remaining_mb: rem_gb * 1024.0,
            used_mb: (total_gb - rem_gb) * 1024.0,
            total_mb: total_gb * 1024.0,
            remaining_percent: 0.0,
            package_name: None,
            balance_yuan: None,
            cycle_end_date: None,
            days_remaining: None,
            daily_budget_mb: None,
            account_name: None,
            online_state: None,
            source_url: "http://sam.hqu.edu.cn/".to_string(),
            fetched_at: Utc::now(),
        };
        s.recompute_derived(NaiveDate::from_ymd_opt(2026, 9, 20).unwrap());
        s
    }

    #[test]
    fn test_alert_escalation_and_deduplication() {
        let cfg = AppConfig::default(); // warn 10G/20%, crit 3G/5%
        let mut tracker = AlertTracker::default();
        let t0 = Utc::now();

        // Normal: no notification
        assert!(tracker
            .check_traffic(ConnectionStatus::Online, Some(&snap_with(50.0, 100.0)), &cfg, t0)
            .is_none());

        // Drops to Warning: notifies once
        let n1 = tracker.check_traffic(
            ConnectionStatus::Online,
            Some(&snap_with(9.5, 100.0)),
            &cfg,
            t0 + Duration::minutes(5),
        );
        assert!(matches!(n1, Some(PendingNotification::LowTrafficWarning { .. })));

        // Still Warning 5 min later: deduplicated (no spam)
        assert!(tracker
            .check_traffic(
                ConnectionStatus::Online,
                Some(&snap_with(9.0, 100.0)),
                &cfg,
                t0 + Duration::minutes(10),
            )
            .is_none());

        // Drops to Critical: escalates immediately
        let n2 = tracker.check_traffic(
            ConnectionStatus::Online,
            Some(&snap_with(2.5, 100.0)),
            &cfg,
            t0 + Duration::minutes(15),
        );
        assert!(matches!(n2, Some(PendingNotification::LowTrafficCritical { .. })));

        // Session expired notifies once, then deduplicates
        assert_eq!(
            tracker.check_traffic(
                ConnectionStatus::SessionExpired,
                Some(&snap_with(2.5, 100.0)),
                &cfg,
                t0 + Duration::minutes(20),
            ),
            Some(PendingNotification::SessionExpired)
        );
        assert!(tracker
            .check_traffic(
                ConnectionStatus::SessionExpired,
                Some(&snap_with(2.5, 100.0)),
                &cfg,
                t0 + Duration::minutes(25),
            )
            .is_none());
    }
}

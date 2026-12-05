use crate::models::{DailyUsageEntry, TrafficSnapshot, TrendSummary, UsageHistory};
use chrono::{Duration, Local, NaiveDate};

impl UsageHistory {
    /// Record a freshly synced traffic snapshot into the daily ledger.
    /// Automatically detects billing cycle resets when `cycle_end_date` changes or `used_mb` drops significantly.
    pub fn record_snapshot(&mut self, snap: &TrafficSnapshot, today: NaiveDate) {
        let today_str = today.format("%Y-%m-%d").to_string();

        // Detect billing cycle reset
        let cycle_changed = match (&self.cycle_id, &snap.cycle_end_date) {
            (Some(prev), Some(curr)) => prev != curr,
            _ => false,
        };
        let used_dropped = self
            .last_used_mb
            .map(|prev| snap.used_mb + 50.0 < prev)
            .unwrap_or(false);

        if cycle_changed || used_dropped {
            self.days.clear();
            self.last_used_mb = None;
        }

        if let Some(ref cid) = snap.cycle_end_date {
            self.cycle_id = Some(cid.clone());
        }

        let prev_used = self.last_used_mb.unwrap_or(snap.used_mb);
        let delta_mb = (snap.used_mb - prev_used).max(0.0);

        if let Some(entry) = self.days.iter_mut().find(|d| d.date == today_str) {
            entry.end_used_mb = snap.used_mb;
            entry.remaining_mb_end = snap.remaining_mb;
            entry.used_mb = (entry.end_used_mb - entry.start_used_mb)
                .max(entry.used_mb + delta_mb)
                .max(0.0);
        } else {
            let start_used = if self.days.is_empty() {
                snap.used_mb
            } else {
                prev_used
            };
            self.days.push(DailyUsageEntry {
                date: today_str,
                used_mb: (snap.used_mb - start_used).max(0.0),
                start_used_mb: start_used,
                end_used_mb: snap.used_mb,
                remaining_mb_end: snap.remaining_mb,
            });
        }

        // Keep at most 45 days in current cycle history
        self.days.sort_by(|a, b| a.date.cmp(&b.date));
        if self.days.len() > 45 {
            let drain_count = self.days.len() - 45;
            self.days.drain(0..drain_count);
        }

        self.last_used_mb = Some(snap.used_mb);
    }

    /// Build a 7-day + current cycle trend summary for the dashboard UI.
    pub fn build_trend_summary(
        &self,
        snapshot: Option<&TrafficSnapshot>,
        today: NaiveDate,
    ) -> TrendSummary {
        let today_str = today.format("%Y-%m-%d").to_string();

        // Build contiguous 7-day window ending today
        let mut seven_days = Vec::with_capacity(7);
        for offset in (0..7).rev() {
            let d = today - Duration::days(offset);
            let ds = d.format("%Y-%m-%d").to_string();
            if let Some(existing) = self.days.iter().find(|e| e.date == ds) {
                seven_days.push(existing.clone());
            } else {
                seven_days.push(DailyUsageEntry {
                    date: ds,
                    used_mb: 0.0,
                    start_used_mb: 0.0,
                    end_used_mb: 0.0,
                    remaining_mb_end: 0.0,
                });
            }
        }

        let today_used_gb = self
            .days
            .iter()
            .find(|e| e.date == today_str)
            .map(|e| e.used_mb / 1024.0)
            .unwrap_or(0.0);

        // Average over active days in the last 7 days (or all recorded days with > 0 usage)
        let active_days: Vec<&DailyUsageEntry> = self
            .days
            .iter()
            .rev()
            .take(7)
            .filter(|e| e.used_mb > 0.0)
            .collect();

        let seven_day_avg_gb = if !active_days.is_empty() {
            let sum_mb: f64 = active_days.iter().map(|e| e.used_mb).sum();
            (sum_mb / active_days.len() as f64) / 1024.0
        } else {
            0.0
        };

        let cycle_total_used_gb = snapshot
            .map(|s| s.used_gb())
            .unwrap_or_else(|| self.days.iter().map(|e| e.used_mb).sum::<f64>() / 1024.0);

        let projected_days_left = match (snapshot, seven_day_avg_gb > 0.05) {
            (Some(snap), true) => Some(snap.remaining_gb() / seven_day_avg_gb),
            _ => None,
        };

        let will_exceed_cycle = match (projected_days_left, snapshot.and_then(|s| s.days_remaining))
        {
            (Some(proj), Some(days_left)) if days_left > 0 => proj < days_left as f64,
            _ => false,
        };

        TrendSummary {
            days: seven_days,
            today_used_gb,
            seven_day_avg_gb,
            cycle_total_used_gb,
            projected_days_left,
            will_exceed_cycle,
        }
    }

    pub fn demo_history() -> Self {
        let today = Local::now().date_naive();
        let sample_daily_gb = [2.4, 3.8, 1.9, 4.6, 3.1, 2.7, 1.85];
        let mut cumulative_mb = 37.3 * 1024.0;
        let total_mb = 100.0 * 1024.0;
        let mut days = Vec::new();
        for (idx, gb) in sample_daily_gb.iter().enumerate() {
            let d = today - Duration::days((6 - idx) as i64);
            let start = cumulative_mb;
            let used = gb * 1024.0;
            cumulative_mb += used;
            days.push(DailyUsageEntry {
                date: d.format("%Y-%m-%d").to_string(),
                used_mb: used,
                start_used_mb: start,
                end_used_mb: cumulative_mb,
                remaining_mb_end: (total_mb - cumulative_mb).max(0.0),
            });
        }
        let cycle_end = (today + Duration::days(19)).format("%Y-%m-%d").to_string();
        Self {
            cycle_id: Some(cycle_end),
            last_used_mb: Some(cumulative_mb),
            days,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn make_snap(used_gb: f64, total_gb: f64, cycle_end: &str) -> TrafficSnapshot {
        let mut s = TrafficSnapshot {
            remaining_mb: (total_gb - used_gb) * 1024.0,
            used_mb: used_gb * 1024.0,
            total_mb: total_gb * 1024.0,
            remaining_percent: 0.0,
            package_name: None,
            balance_yuan: None,
            cycle_end_date: Some(cycle_end.to_string()),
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
    fn test_daily_usage_tracking_and_cycle_reset() {
        let mut h = UsageHistory::default();
        let d1 = NaiveDate::from_ymd_opt(2026, 9, 18).unwrap();
        let d2 = NaiveDate::from_ymd_opt(2026, 9, 19).unwrap();

        h.record_snapshot(&make_snap(20.0, 100.0, "2026-10-05"), d1);
        h.record_snapshot(&make_snap(22.5, 100.0, "2026-10-05"), d1);
        h.record_snapshot(&make_snap(26.0, 100.0, "2026-10-05"), d2);

        assert_eq!(h.days.len(), 2);
        assert!((h.days[0].used_mb / 1024.0 - 2.5).abs() < 0.01);
        assert!((h.days[1].used_mb / 1024.0 - 3.5).abs() < 0.01);

        let snap_now = make_snap(26.0, 100.0, "2026-10-05");
        let summary = h.build_trend_summary(Some(&snap_now), d2);
        assert_eq!(summary.days.len(), 7);
        assert!((summary.today_used_gb - 3.5).abs() < 0.01);
        assert!((summary.seven_day_avg_gb - 3.0).abs() < 0.01);

        // New cycle resets history cleanly
        let d3 = NaiveDate::from_ymd_opt(2026, 10, 6).unwrap();
        h.record_snapshot(&make_snap(1.0, 100.0, "2026-11-05"), d3);
        assert_eq!(h.days.len(), 1);
        assert_eq!(h.cycle_id.as_deref(), Some("2026-11-05"));
    }
}

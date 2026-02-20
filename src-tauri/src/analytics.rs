use std::collections::VecDeque;

use chrono::{DateTime, Duration, Utc};

use crate::models::BurstEvent;

pub struct AnalyticsEngine {
    switches: VecDeque<DateTime<Utc>>,
    in_burst: bool,
}

impl AnalyticsEngine {
    pub fn new() -> Self {
        Self {
            switches: VecDeque::new(),
            in_burst: false,
        }
    }

    pub fn on_switch(&mut self, now: DateTime<Utc>) -> Option<BurstEvent> {
        let window_start = now - Duration::minutes(3);
        self.switches.push_back(now);

        while let Some(front) = self.switches.front() {
            if *front < window_start {
                self.switches.pop_front();
            } else {
                break;
            }
        }

        let count = self.switches.len();
        if count >= 7 {
            if !self.in_burst {
                self.in_burst = true;
                let start = self.switches.front().copied().unwrap_or(now);
                return Some(BurstEvent {
                    start_ts_utc: start,
                    end_ts_utc: now,
                    switch_count: count,
                });
            }
        } else {
            self.in_burst = false;
        }

        None
    }

    pub fn score(total_switches: usize, burst_count: usize, active_minutes: usize) -> u8 {
        let safe_minutes = active_minutes.max(1) as f64;
        let switch_rate = total_switches as f64 / safe_minutes;
        let base = 100.0 - (switch_rate * 8.0).min(60.0);
        let penalty = ((burst_count as f64) * 5.0).min(30.0);
        let score = (base - penalty).clamp(0.0, 100.0);
        score.round() as u8
    }
}

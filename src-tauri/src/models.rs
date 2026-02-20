use chrono::{DateTime, Utc};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct FocusEvent {
    pub ts_utc: DateTime<Utc>,
    pub process_name: String,
    pub exe_path_hash: String,
    pub session_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BurstEvent {
    pub start_ts_utc: DateTime<Utc>,
    pub end_ts_utc: DateTime<Utc>,
    pub switch_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct TodaySummary {
    pub total_switches: usize,
    pub burst_count: usize,
    pub active_minutes: usize,
    pub focus_score: u8,
}

#[derive(Debug, Clone, Serialize)]
pub struct TimelinePoint {
    pub bucket_start_ts_utc: DateTime<Utc>,
    pub switches: usize,
    pub bursts: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppStat {
    pub process_name: String,
    pub switch_count: usize,
    pub percent: f64,
}

#[derive(Debug, Clone)]
pub struct ActiveWindowInfo {
    pub process_name: String,
    pub exe_path: String,
}

#[derive(Debug, Serialize)]
pub struct StatusResponse {
    pub status: String,
}

use std::collections::BTreeMap;
use std::path::PathBuf;

use chrono::{DateTime, Datelike, Duration, Local, TimeZone, Utc};
use rusqlite::{params, Connection};

use crate::analytics::AnalyticsEngine;
use crate::models::{AppStat, BurstEvent, FocusEvent, TimelinePoint, TodaySummary};

#[derive(Clone)]
pub struct Storage {
    db_path: PathBuf,
}

impl Storage {
    pub fn new(db_path: PathBuf) -> Result<Self, String> {
        let storage = Self { db_path };
        storage.init()?;
        Ok(storage)
    }

    fn conn(&self) -> Result<Connection, String> {
        Connection::open(&self.db_path).map_err(|e| format!("failed to open db: {e}"))
    }

    fn init(&self) -> Result<(), String> {
        let conn = self.conn()?;
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS focus_events (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                ts_utc TEXT NOT NULL,
                process_name TEXT NOT NULL,
                exe_hash TEXT NOT NULL,
                session_id TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS burst_events (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                start_ts_utc TEXT NOT NULL,
                end_ts_utc TEXT NOT NULL,
                switch_count INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS daily_metrics (
                day_local TEXT PRIMARY KEY,
                switches INTEGER NOT NULL,
                bursts INTEGER NOT NULL,
                active_minutes INTEGER NOT NULL,
                score INTEGER NOT NULL
            );
            ",
        )
        .map_err(|e| format!("failed init schema: {e}"))?;

        Ok(())
    }

    pub fn insert_focus_event(&self, event: &FocusEvent) -> Result<(), String> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO focus_events(ts_utc, process_name, exe_hash, session_id) VALUES (?1, ?2, ?3, ?4)",
            params![
                event.ts_utc.to_rfc3339(),
                event.process_name,
                event.exe_path_hash,
                event.session_id
            ],
        )
        .map_err(|e| format!("insert focus event failed: {e}"))?;
        Ok(())
    }

    pub fn insert_burst_event(&self, event: &BurstEvent) -> Result<(), String> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO burst_events(start_ts_utc, end_ts_utc, switch_count) VALUES (?1, ?2, ?3)",
            params![
                event.start_ts_utc.to_rfc3339(),
                event.end_ts_utc.to_rfc3339(),
                event.switch_count as i64
            ],
        )
        .map_err(|e| format!("insert burst event failed: {e}"))?;
        Ok(())
    }

    pub fn recompute_today_metrics(&self) -> Result<TodaySummary, String> {
        let conn = self.conn()?;
        let (start_utc, end_utc, day_key) = Self::today_bounds();

        let total_switches: usize = conn
            .query_row(
                "SELECT COUNT(*) FROM focus_events WHERE ts_utc >= ?1 AND ts_utc < ?2",
                params![start_utc.to_rfc3339(), end_utc.to_rfc3339()],
                |row| row.get::<_, i64>(0),
            )
            .map_err(|e| format!("count switches failed: {e}"))? as usize;

        let burst_count: usize = conn
            .query_row(
                "SELECT COUNT(*) FROM burst_events WHERE end_ts_utc >= ?1 AND end_ts_utc < ?2",
                params![start_utc.to_rfc3339(), end_utc.to_rfc3339()],
                |row| row.get::<_, i64>(0),
            )
            .map_err(|e| format!("count bursts failed: {e}"))? as usize;

        let first_last: (Option<String>, Option<String>) = conn
            .query_row(
                "SELECT MIN(ts_utc), MAX(ts_utc) FROM focus_events WHERE ts_utc >= ?1 AND ts_utc < ?2",
                params![start_utc.to_rfc3339(), end_utc.to_rfc3339()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(|e| format!("fetch min/max failed: {e}"))?;

        let active_minutes = match (first_last.0, first_last.1) {
            (Some(first), Some(last)) => {
                let first_dt = DateTime::parse_from_rfc3339(&first)
                    .map_err(|e| format!("parse first ts failed: {e}"))?
                    .with_timezone(&Utc);
                let last_dt = DateTime::parse_from_rfc3339(&last)
                    .map_err(|e| format!("parse last ts failed: {e}"))?
                    .with_timezone(&Utc);
                ((last_dt - first_dt).num_minutes().max(0) as usize) + 1
            }
            _ => 0,
        };

        let score = AnalyticsEngine::score(total_switches, burst_count, active_minutes);
        conn.execute(
            "INSERT OR REPLACE INTO daily_metrics(day_local, switches, bursts, active_minutes, score) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                day_key,
                total_switches as i64,
                burst_count as i64,
                active_minutes as i64,
                score as i64
            ],
        )
        .map_err(|e| format!("upsert daily metrics failed: {e}"))?;

        Ok(TodaySummary {
            total_switches,
            burst_count,
            active_minutes,
            focus_score: score,
        })
    }

    pub fn get_today_summary(&self) -> Result<TodaySummary, String> {
        self.recompute_today_metrics()
    }

    pub fn get_today_timeline(&self) -> Result<Vec<TimelinePoint>, String> {
        let conn = self.conn()?;
        let (start_utc, end_utc, _) = Self::today_bounds();
        let mut buckets: BTreeMap<i64, TimelinePoint> = BTreeMap::new();

        {
            let mut stmt = conn
                .prepare(
                    "SELECT ts_utc FROM focus_events WHERE ts_utc >= ?1 AND ts_utc < ?2 ORDER BY ts_utc ASC",
                )
                .map_err(|e| format!("prepare focus timeline failed: {e}"))?;
            let rows = stmt
                .query_map(params![start_utc.to_rfc3339(), end_utc.to_rfc3339()], |row| {
                    row.get::<_, String>(0)
                })
                .map_err(|e| format!("query focus timeline failed: {e}"))?;

            for row in rows {
                let ts = row.map_err(|e| format!("row focus timeline failed: {e}"))?;
                let ts = DateTime::parse_from_rfc3339(&ts)
                    .map_err(|e| format!("parse focus timeline ts failed: {e}"))?
                    .with_timezone(&Utc);
                let bucket_ts = Self::bucket_5m(ts);
                let key = bucket_ts.timestamp();
                let entry = buckets.entry(key).or_insert(TimelinePoint {
                    bucket_start_ts_utc: bucket_ts,
                    switches: 0,
                    bursts: 0,
                });
                entry.switches += 1;
            }
        }

        {
            let mut stmt = conn
                .prepare(
                    "SELECT end_ts_utc FROM burst_events WHERE end_ts_utc >= ?1 AND end_ts_utc < ?2 ORDER BY end_ts_utc ASC",
                )
                .map_err(|e| format!("prepare burst timeline failed: {e}"))?;
            let rows = stmt
                .query_map(params![start_utc.to_rfc3339(), end_utc.to_rfc3339()], |row| {
                    row.get::<_, String>(0)
                })
                .map_err(|e| format!("query burst timeline failed: {e}"))?;

            for row in rows {
                let ts = row.map_err(|e| format!("row burst timeline failed: {e}"))?;
                let ts = DateTime::parse_from_rfc3339(&ts)
                    .map_err(|e| format!("parse burst timeline ts failed: {e}"))?
                    .with_timezone(&Utc);
                let bucket_ts = Self::bucket_5m(ts);
                let key = bucket_ts.timestamp();
                let entry = buckets.entry(key).or_insert(TimelinePoint {
                    bucket_start_ts_utc: bucket_ts,
                    switches: 0,
                    bursts: 0,
                });
                entry.bursts += 1;
            }
        }

        Ok(buckets.values().cloned().collect())
    }

    pub fn get_app_breakdown(&self) -> Result<Vec<AppStat>, String> {
        let conn = self.conn()?;
        let (start_utc, end_utc, _) = Self::today_bounds();

        let total: usize = conn
            .query_row(
                "SELECT COUNT(*) FROM focus_events WHERE ts_utc >= ?1 AND ts_utc < ?2",
                params![start_utc.to_rfc3339(), end_utc.to_rfc3339()],
                |row| row.get::<_, i64>(0),
            )
            .map_err(|e| format!("app total count failed: {e}"))? as usize;

        if total == 0 {
            return Ok(Vec::new());
        }

        let mut stmt = conn
            .prepare(
                "SELECT process_name, COUNT(*) AS c
                 FROM focus_events
                 WHERE ts_utc >= ?1 AND ts_utc < ?2
                 GROUP BY process_name
                 ORDER BY c DESC",
            )
            .map_err(|e| format!("prepare app breakdown failed: {e}"))?;

        let rows = stmt
            .query_map(params![start_utc.to_rfc3339(), end_utc.to_rfc3339()], |row| {
                let name: String = row.get(0)?;
                let count: i64 = row.get(1)?;
                Ok((name, count as usize))
            })
            .map_err(|e| format!("query app breakdown failed: {e}"))?;

        let mut out = Vec::new();
        for row in rows {
            let (process_name, count) = row.map_err(|e| format!("row app breakdown failed: {e}"))?;
            out.push(AppStat {
                process_name,
                switch_count: count,
                percent: (count as f64 / total as f64) * 100.0,
            });
        }

        Ok(out)
    }

    fn today_bounds() -> (DateTime<Utc>, DateTime<Utc>, String) {
        let now_local = Local::now();
        let day_key = format!(
            "{:04}-{:02}-{:02}",
            now_local.year(),
            now_local.month(),
            now_local.day()
        );
        let start_local = Local
            .with_ymd_and_hms(now_local.year(), now_local.month(), now_local.day(), 0, 0, 0)
            .single()
            .expect("valid local midnight");
        let end_local = start_local + Duration::days(1);
        (
            start_local.with_timezone(&Utc),
            end_local.with_timezone(&Utc),
            day_key,
        )
    }

    fn bucket_5m(ts: DateTime<Utc>) -> DateTime<Utc> {
        let secs = ts.timestamp();
        let bucket = secs - (secs % 300);
        Utc.timestamp_opt(bucket, 0)
            .single()
            .expect("valid bucket timestamp")
    }
}

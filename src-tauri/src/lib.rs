mod analytics;
mod models;
mod storage;
mod tracking;

use std::sync::{Arc, Mutex};

use analytics::AnalyticsEngine;
use chrono::Utc;
use models::{AppStat, StatusResponse, TimelinePoint, TodaySummary};
use storage::Storage;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::watch;
use tokio::time::{interval, Duration};
use tracking::{get_active_window_info, make_focus_event};

#[derive(Clone)]
struct AppState {
    storage: Storage,
    analytics: Arc<Mutex<AnalyticsEngine>>,
    tracker: Arc<Mutex<TrackerRuntime>>,
}

#[derive(Default)]
struct TrackerRuntime {
    running: bool,
    stop_tx: Option<watch::Sender<bool>>,
    session_id: Option<String>,
}

#[tauri::command]
fn start_tracking(app: AppHandle, state: State<'_, AppState>) -> Result<StatusResponse, String> {
    let (mut rx, session_id) = {
        let mut tracker = state
            .tracker
            .lock()
            .map_err(|_| "tracker lock poisoned".to_string())?;

        if tracker.running {
            return Ok(StatusResponse {
                status: "already_running".to_string(),
            });
        }

        let (tx, rx) = watch::channel(false);
        tracker.running = true;
        tracker.stop_tx = Some(tx);
        let session_id = format!("session-{}", Utc::now().timestamp());
        tracker.session_id = Some(session_id.clone());
        (rx, session_id)
    };

    let app_state = state.inner().clone();
    tauri::async_runtime::spawn(async move {
        let mut tick = interval(Duration::from_secs(1));
        let mut previous_process: Option<String> = None;

        loop {
            tokio::select! {
                _ = tick.tick() => {
                    if let Some(active) = get_active_window_info() {
                        if previous_process.as_deref() != Some(active.process_name.as_str()) {
                            previous_process = Some(active.process_name.clone());
                            let event = make_focus_event(&active, &session_id);
                            if let Err(err) = app_state.storage.insert_focus_event(&event) {
                                eprintln!("insert focus event error: {err}");
                                continue;
                            }

                            let maybe_burst = {
                                let mut analytics = match app_state.analytics.lock() {
                                    Ok(lock) => lock,
                                    Err(_) => {
                                        eprintln!("analytics lock poisoned");
                                        continue;
                                    }
                                };
                                analytics.on_switch(event.ts_utc)
                            };

                            if let Some(burst) = maybe_burst {
                                if let Err(err) = app_state.storage.insert_burst_event(&burst) {
                                    eprintln!("insert burst event error: {err}");
                                }
                                if let Err(err) = app.emit("focus://distraction_burst", burst) {
                                    eprintln!("emit burst event error: {err}");
                                }
                            }

                            if let Err(err) = app_state.storage.recompute_today_metrics() {
                                eprintln!("recompute metrics error: {err}");
                            }
                        }
                    }
                }
                changed = rx.changed() => {
                    if changed.is_ok() && *rx.borrow() {
                        break;
                    }
                }
            }
        }

        if let Ok(mut tracker) = app_state.tracker.lock() {
            tracker.running = false;
            tracker.stop_tx = None;
            tracker.session_id = None;
        }
    });

    Ok(StatusResponse {
        status: "ok".to_string(),
    })
}

#[tauri::command]
fn stop_tracking(state: State<'_, AppState>) -> Result<StatusResponse, String> {
    let mut tracker = state
        .tracker
        .lock()
        .map_err(|_| "tracker lock poisoned".to_string())?;

    if !tracker.running {
        return Ok(StatusResponse {
            status: "already_stopped".to_string(),
        });
    }

    if let Some(tx) = tracker.stop_tx.take() {
        let _ = tx.send(true);
    }

    tracker.running = false;
    tracker.session_id = None;

    Ok(StatusResponse {
        status: "ok".to_string(),
    })
}

#[tauri::command]
fn get_today_summary(state: State<'_, AppState>) -> Result<TodaySummary, String> {
    state.storage.get_today_summary()
}

#[tauri::command]
fn get_today_timeline(state: State<'_, AppState>) -> Result<Vec<TimelinePoint>, String> {
    state.storage.get_today_timeline()
}

#[tauri::command]
fn get_app_breakdown(state: State<'_, AppState>) -> Result<Vec<AppStat>, String> {
    state.storage.get_app_breakdown()
}

#[tauri::command]
fn tracking_status(state: State<'_, AppState>) -> Result<StatusResponse, String> {
    let tracker = state
        .tracker
        .lock()
        .map_err(|_| "tracker lock poisoned".to_string())?;
    let status = if tracker.running {
        "running"
    } else {
        "stopped"
    };
    Ok(StatusResponse {
        status: status.to_string(),
    })
}

fn init_storage(app: &AppHandle) -> Result<Storage, String> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("failed to resolve app data dir: {e}"))?;
    std::fs::create_dir_all(&data_dir)
        .map_err(|e| format!("failed to create app data dir {}: {e}", data_dir.display()))?;
    let db_path = data_dir.join("focus.db");
    Storage::new(db_path)
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let storage = init_storage(app.handle())?;
            let app_state = AppState {
                storage,
                analytics: Arc::new(Mutex::new(AnalyticsEngine::new())),
                tracker: Arc::new(Mutex::new(TrackerRuntime::default())),
            };
            app.manage(app_state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            start_tracking,
            stop_tracking,
            get_today_summary,
            get_today_timeline,
            get_app_breakdown,
            tracking_status
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

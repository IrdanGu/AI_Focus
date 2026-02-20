# AI Focus (Windows MVP)

Desktop app (Tauri + Rust) that tracks foreground app switches, detects distraction bursts, and computes a daily focus score.

## MVP Features
- Foreground app switch tracking (process-level)
- Distraction detection: `>= 7` switches in `3` minutes
- Daily score (`0-100`) based on switch rate and burst penalty
- Local-only SQLite storage
- Dashboard: summary, timeline, app breakdown

## Project Structure
- `src-tauri/` Rust backend + Tauri app
- `ui/` static frontend (HTML/CSS/JS)

## Run on Windows
1. Install prerequisites:
   - Rust stable (`rustup`)
   - Node.js LTS
   - WebView2 Runtime (usually already installed on Windows 10/11)
   - Visual Studio Build Tools (Desktop C++ workload)
2. Install Tauri CLI:
   - `cargo install tauri-cli --version "^2.0"`
3. Run app in dev mode:
   - `cd src-tauri`
   - `cargo tauri dev`

## Build `.msi` Installer
1. `cd src-tauri`
2. `cargo tauri build`
3. Output should be under:
   - `src-tauri/target/release/bundle/msi/`

## Storage Location
SQLite DB is created at Tauri app-data directory as `focus.db`.

## Current Limitation
In this Linux-based coding environment, `cargo` is unavailable, so compile checks were not executed here. Build and run on your Windows machine with the commands above.

const invoke = window.__TAURI__?.core?.invoke;
const listen = window.__TAURI__?.event?.listen;

const scoreEl = document.getElementById("score");
const switchesEl = document.getElementById("switches");
const burstsEl = document.getElementById("bursts");
const minutesEl = document.getElementById("minutes");
const statusEl = document.getElementById("status");
const timelineEl = document.getElementById("timelineTable");
const appEl = document.getElementById("appTable");

async function call(cmd) {
  if (!invoke) {
    throw new Error("Tauri API not found");
  }
  return invoke(cmd);
}

function setStatus(message, isError = false) {
  statusEl.textContent = `Status: ${message}`;
  statusEl.classList.toggle("error", isError);
}

function renderTimeline(rows) {
  timelineEl.innerHTML = rows
    .map(
      (row) => `
      <tr>
        <td>${new Date(row.bucket_start_ts_utc).toISOString()}</td>
        <td>${row.switches}</td>
        <td>${row.bursts}</td>
      </tr>`
    )
    .join("");
}

function renderApps(rows) {
  appEl.innerHTML = rows
    .map(
      (row) => `
      <tr>
        <td>${row.process_name}</td>
        <td>${row.switch_count}</td>
        <td>${row.percent.toFixed(1)}%</td>
      </tr>`
    )
    .join("");
}

async function refresh() {
  try {
    const [summary, timeline, apps, status] = await Promise.all([
      call("get_today_summary"),
      call("get_today_timeline"),
      call("get_app_breakdown"),
      call("tracking_status"),
    ]);

    scoreEl.textContent = summary.focus_score;
    switchesEl.textContent = summary.total_switches;
    burstsEl.textContent = summary.burst_count;
    minutesEl.textContent = summary.active_minutes;
    renderTimeline(timeline);
    renderApps(apps);
    setStatus(status.status);
  } catch (error) {
    setStatus(String(error), true);
  }
}

document.getElementById("startBtn").addEventListener("click", async () => {
  try {
    await call("start_tracking");
    await refresh();
  } catch (error) {
    setStatus(String(error), true);
  }
});

document.getElementById("stopBtn").addEventListener("click", async () => {
  try {
    await call("stop_tracking");
    await refresh();
  } catch (error) {
    setStatus(String(error), true);
  }
});

if (listen) {
  listen("focus://distraction_burst", async (event) => {
    const payload = event.payload;
    setStatus(`distraction burst: ${payload.switch_count} switches in 3m`);
    await refresh();
  });
}

refresh();
setInterval(refresh, 5000);

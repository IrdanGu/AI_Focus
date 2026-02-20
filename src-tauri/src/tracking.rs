use chrono::Utc;
use sha2::{Digest, Sha256};

use crate::models::{ActiveWindowInfo, FocusEvent};

pub fn make_focus_event(info: &ActiveWindowInfo, session_id: &str) -> FocusEvent {
    let mut hasher = Sha256::new();
    hasher.update(info.exe_path.as_bytes());
    let exe_path_hash = hex::encode(hasher.finalize());

    FocusEvent {
        ts_utc: Utc::now(),
        process_name: info.process_name.clone(),
        exe_path_hash,
        session_id: session_id.to_string(),
    }
}

#[cfg(target_os = "windows")]
pub fn get_active_window_info() -> Option<ActiveWindowInfo> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, HWND};
    use windows::Win32::System::ProcessStatus::K32GetModuleBaseNameW;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ};
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

    unsafe {
        let hwnd: HWND = GetForegroundWindow();
        if hwnd.0 == 0 {
            return None;
        }

        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }

        let process = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid).ok()?;

        let mut name_buf = vec![0u16; 1024];
        let name_len = K32GetModuleBaseNameW(process, None, PWSTR(name_buf.as_mut_ptr()), name_buf.len() as u32);

        if name_len == 0 {
            let _ = CloseHandle(process);
            return None;
        }

        let process_name = OsString::from_wide(&name_buf[..name_len as usize])
            .to_string_lossy()
            .trim()
            .to_string();

        let exe_path = process_name.clone();
        let _ = CloseHandle(process);

        if process_name.is_empty() {
            return None;
        }

        Some(ActiveWindowInfo {
            process_name,
            exe_path,
        })
    }
}

#[cfg(not(target_os = "windows"))]
pub fn get_active_window_info() -> Option<ActiveWindowInfo> {
    None
}

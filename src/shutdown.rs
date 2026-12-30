use super::*;
use windows_sys::Win32::System::RestartManager::*;

// Smart Connect has a separate service which relaunches an abruptly killed client.
// Register only the exact desktop process. Never register files or services.
pub fn managed(key: &str) -> bool {
    key.to_ascii_lowercase()
        .ends_with(r"\ready for assistant\smartconnect.exe")
}
struct Session(u32);
impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            RmEndSession(self.0);
        }
    }
}
pub fn request(pid: u32, key: &str) -> bool {
    let outcome = unsafe { shutdown(pid, key) };
    match outcome {
        Ok(()) => {
            log(&format!("Windows shutdown accepted for PID {pid}: {key}"));
            true
        }
        Err((stage, err)) => {
            log(&format!(
                "Windows shutdown failed at {stage}, code {err}, PID {pid}: {key}"
            ));
            false
        }
    }
}
unsafe fn shutdown(pid: u32, key: &str) -> Result<(), (&'static str, u32)> {
    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | 0x00100000, 0, pid);
    if h.is_null() {
        return Err(("open", GetLastError()));
    }
    let proc = crate::engine::Handle(h);
    let mut path = [0u16; 4096];
    let mut size = 4096;
    if QueryFullProcessImageNameW(proc.0, 0, path.as_mut_ptr(), &mut size) == 0 {
        return Err(("identity", GetLastError()));
    }
    if !managed(key) || !String::from_utf16_lossy(&path[..size as usize]).eq_ignore_ascii_case(key)
    {
        return Err(("identity changed", 0));
    }
    let mut app = RM_UNIQUE_PROCESS::default();
    app.dwProcessId = pid;
    let mut exit = FILETIME::default();
    let mut kernel = exit;
    let mut user = exit;
    if GetProcessTimes(
        proc.0,
        &mut app.ProcessStartTime,
        &mut exit,
        &mut kernel,
        &mut user,
    ) == 0
    {
        return Err(("creation time", GetLastError()));
    }
    let mut id = 0;
    let mut token = [0u16; 33];
    let code = RmStartSession(&mut id, 0, token.as_mut_ptr());
    if code != 0 {
        return Err(("session", code));
    }
    let session = Session(id);
    let code = RmRegisterResources(session.0, 0, null(), 1, &app, 0, null());
    if code != 0 {
        return Err(("register", code));
    }
    let mut need = 0;
    let mut count = 1;
    let mut info = RM_PROCESS_INFO::default();
    let mut reboot = 0;
    let code = RmGetList(session.0, &mut need, &mut count, &mut info, &mut reboot);
    if code != 0
        || count != 1
        || reboot != 0
        || info.Process.dwProcessId != pid
        || info.Process.ProcessStartTime.dwLowDateTime != app.ProcessStartTime.dwLowDateTime
        || info.Process.ProcessStartTime.dwHighDateTime != app.ProcessStartTime.dwHighDateTime
        || !(info.ApplicationType == RmMainWindow || info.ApplicationType == RmOtherWindow)
        || WaitForSingleObject(proc.0, 0) != WAIT_TIMEOUT
    {
        return Err(("affected app check", code));
    }
    let code = RmShutdown(session.0, 0, None);
    if code != 0 && WaitForSingleObject(proc.0, 0) != WAIT_OBJECT_0 {
        return Err(("shutdown", code));
    }
    Ok(())
}

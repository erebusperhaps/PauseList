use super::*;
use std::{collections::HashMap, io::Write, time::Instant};
use windows_sys::Win32::{
    Storage::Packaging::Appx::*,
    System::{Diagnostics::ToolHelp::*, RemoteDesktop::*},
};
pub type Set = BTreeSet<String>;
pub fn data(file: &str) -> PathBuf {
    root().join(file)
}
pub fn log(msg: &str) -> bool {
    if !LOG.load(std::sync::atomic::Ordering::Relaxed) {
        return true;
    }
    let mut t = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut t) };
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(data("Activity.log"))
        .and_then(|mut f| {
            writeln!(
                f,
                "{:04}-{:02}-{:02} {:02}:{:02}:{:02}  {}",
                t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, msg
            )
        })
        .is_ok()
}
pub fn packaged(k: &str) -> bool {
    !k.contains('\\') && k.contains('!')
}
pub fn name_only(k: &str) -> bool {
    k.strip_prefix("process:").is_some_and(|n| {
        !n.contains(['/', '\\', ':', '!']) && n.to_ascii_lowercase().ends_with(".exe")
    })
}
pub fn valid(k: &str) -> bool {
    packaged(k) || (std::path::Path::new(k).is_absolute() && k.to_lowercase().ends_with(".exe"))
}
pub fn basename(s: &str) -> &str {
    s.rsplit('\\').next().unwrap_or(s)
}
fn matches_name(k: &str, exe: &[u16]) -> bool {
    let k = k.strip_prefix("process:").unwrap_or(k);
    let b = basename(k);
    if !b.is_ascii() {
        return b == from(exe);
    }
    let bytes = b.as_bytes();
    bytes.len() < exe.len()
        && exe[bytes.len()] == 0
        && bytes
            .iter()
            .zip(exe)
            .all(|(a, b)| *b <= 127 && a.eq_ignore_ascii_case(&(*b as u8)))
}
pub(crate) struct Handle(pub(crate) HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
#[derive(Default)]
pub struct Processes {
    pub names: Set,
    ids: HashMap<String, Vec<u32>>,
}
impl Processes {
    pub fn live(&self, k: &str) -> bool {
        self.ids.contains_key(k) || self.ids.keys().any(|key| key.eq_ignore_ascii_case(k))
    }
    pub fn triggered(&self, k: &str) -> bool {
        self.live(k)
            || (!packaged(k) && !name_only(k) && self.live(&format!("process:{}", basename(k))))
    }
    pub fn scan(filter: Option<&Set>) -> Option<Self> {
        unsafe {
            let mut result = Self::default();
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return None;
            }
            let snap = Handle(snap);
            let mut e = PROCESSENTRY32W::default();
            e.dwSize = size_of::<PROCESSENTRY32W>() as _;
            let mut session = 0;
            ProcessIdToSessionId(std::process::id(), &mut session);
            let mut ok = Process32FirstW(snap.0, &mut e);
            let all = filter.is_none_or(|s| s.iter().any(|k| packaged(k)));
            let mut buf = [0u16; 4096];
            while ok != 0 {
                let pid = e.th32ProcessID;
                let mut sid = 0;
                if pid != std::process::id()
                    && pid != 0
                    && (all
                        || filter
                            .unwrap()
                            .iter()
                            .any(|k| matches_name(k, &e.szExeFile)))
                    && ProcessIdToSessionId(pid, &mut sid) != 0
                    && sid == session
                {
                    let mut identified = false;
                    if let Some(k) = filter.and_then(|f| {
                        f.iter()
                            .find(|k| name_only(k) && matches_name(k, &e.szExeFile))
                    }) {
                        result.ids.entry(k.clone()).or_default().push(pid);
                    }
                    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                    if !h.is_null() {
                        let h = Handle(h);
                        let mut n = 4096;
                        let mut keys = Vec::new();
                        if filter.is_none_or(|f| {
                            !all || f
                                .iter()
                                .any(|k| !packaged(k) && matches_name(k, &e.szExeFile))
                        }) && QueryFullProcessImageNameW(h.0, 0, buf.as_mut_ptr(), &mut n) != 0
                        {
                            keys.push(String::from_utf16_lossy(&buf[..n as usize]));
                        }
                        n = 4096;
                        if all && GetApplicationUserModelId(h.0, &mut n, buf.as_mut_ptr()) == 0 {
                            let id = from(&buf);
                            if packaged(&id) && filter.is_none_or(|f| f.contains(&id)) {
                                let mut path = [0u16; 4096];
                                let mut len = 4096;
                                if QueryFullProcessImageNameW(h.0, 0, path.as_mut_ptr(), &mut len)
                                    != 0
                                {
                                    let exe = String::from_utf16_lossy(&path[..len as usize]);
                                    if identity::primary(h.0, &id, &exe) {
                                        keys.push(id)
                                    } else if filter.is_none() {
                                        keys.clear();
                                        identified = true;
                                    }
                                }
                            }
                        }
                        identified |= !keys.is_empty();
                        if filter.is_none() {
                            if let Some(key) = keys.last() {
                                result.names.insert(key.clone());
                            }
                        }
                        for key in keys {
                            let key = if let Some(f) = filter {
                                let Some(k) = f.iter().find(|k| k.eq_ignore_ascii_case(&key))
                                else {
                                    continue;
                                };
                                k.clone()
                            } else {
                                key
                            };
                            result.ids.entry(key).or_default().push(pid);
                        }
                    }
                    if !identified {
                        let n = from(&e.szExeFile);
                        let key = format!("process:{n}");
                        if name_only(&key) {
                            if filter.is_none() {
                                result.names.insert(key.clone());
                            }
                            result.ids.entry(key).or_default().push(pid);
                        }
                    }
                }
                ok = Process32NextW(snap.0, &mut e);
            }
            if GetLastError() != ERROR_NO_MORE_FILES {
                return None;
            }
            Some(result)
        }
    }
}

struct Requests {
    pids: HashMap<u32, String>,
    sent: Set,
    preview: bool,
}
unsafe extern "system" fn close_window(w: HWND, l: LPARAM) -> i32 {
    let r = &mut *(l as *mut Requests);
    let mut pid = 0;
    GetWindowThreadProcessId(w, &mut pid);
    if let Some(k) = r.pids.get(&pid) {
        // Tray apps often hide their primary window. Do not message hidden helper windows.
        let style = GetWindowLongPtrW(w, GWL_STYLE) as u32;
        let main_frame = (style & (WS_CAPTION | WS_SYSMENU)) == (WS_CAPTION | WS_SYSMENU)
            && GetWindowLongPtrW(w, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW == 0
            && GetWindowTextLengthW(w) > 0;
        if (IsWindowVisible(w) != 0 || main_frame)
            && GetWindow(w, GW_OWNER).is_null()
            && (r.preview || PostMessageW(w, WM_CLOSE, 0, 0) != 0)
        {
            r.sent.insert(k.clone());
        }
    }
    1
}
fn requests(p: &Processes, rule: &Profile) -> Requests {
    let mut req = Requests {
        pids: HashMap::new(),
        sent: Set::new(),
        preview: true,
    };
    let trigger_ids: std::collections::HashSet<_> = rule
        .triggers()
        .iter()
        .flat_map(|k| p.ids.get(k).into_iter().flatten().copied())
        .collect();
    for k in rule.allowed() {
        if let Some(ids) = p.ids.get(&k) {
            if ids.iter().any(|id| trigger_ids.contains(id)) {
                continue;
            }
            for id in ids {
                req.pids.entry(*id).or_insert_with(|| k.clone());
            }
        }
    }
    unsafe {
        EnumWindows(Some(close_window), &mut req as *mut _ as _);
    }
    req
}
pub fn preview(p: &Processes, rule: &Profile) -> Set {
    let mut r = requests(p, rule);
    for k in r.pids.values() {
        if rule.force.contains(k) || shutdown::managed(k) {
            r.sent.insert(k.clone());
        }
    }
    r.sent
}
fn working_set(pid: u32) -> usize {
    unsafe {
        use windows_sys::Win32::System::ProcessStatus::*;
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, 0, pid);
        if h.is_null() {
            return 0;
        }
        let h = Handle(h);
        let mut m = PROCESS_MEMORY_COUNTERS::default();
        GetProcessMemoryInfo(h.0, &mut m, size_of::<PROCESS_MEMORY_COUNTERS>() as _);
        m.WorkingSetSize
    }
}
fn terminate_app(id: u32, key: &str) -> bool {
    if shutdown::managed(key) {
        return shutdown::request(id, key);
    }
    if identity::broker(key) {
        return false;
    }
    unsafe {
        if id == std::process::id() {
            return false;
        }
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, 0, id);
        if h.is_null() {
            return false;
        }
        let h = Handle(h);
        let mut buf = [0; 4096];
        let mut n = 4096;
        if QueryFullProcessImageNameW(h.0, 0, buf.as_mut_ptr(), &mut n) == 0 {
            return false;
        }
        let path = String::from_utf16_lossy(&buf[..n as usize]);
        if path.to_lowercase().starts_with(
            &std::env::var("SystemRoot")
                .unwrap_or_default()
                .to_lowercase(),
        ) {
            return false;
        }
        if packaged(key) {
            n = 4096;
            if GetApplicationUserModelId(h.0, &mut n, buf.as_mut_ptr()) != 0
                || from(&buf) != key
                || !identity::primary(h.0, key, &path)
            {
                return false;
            }
        } else if !path.eq_ignore_ascii_case(key) {
            return false;
        }
        TerminateProcess(h.0, 1) != 0
    }
}
#[derive(Default)]
pub struct Engine {
    siblings: Set,
    held: Set,
    deferred: Set,
    verify_until: Option<Instant>,
    guards: Vec<Handle>,
    pub active: bool,
    pub pending: Set,
    pub remaining: Set,
    originals: HashMap<String, Vec<(u32, Handle)>>,
    waiting: Set,
    start: Option<Instant>,
    opened: Option<Instant>,
    ended: Option<Instant>,
    pub mb: usize,
    sizes: HashMap<String, usize>,
    pub note: String,
}
impl Engine {
    fn report(&mut self) {
        self.note = format!(
            "{} closed  ·  {} still running",
            self.pending.len(),
            self.remaining.len()
        );
        if !self.waiting.is_empty() {
            self.note
                .push_str(&format!("  ·  {} closing", self.waiting.len()));
        }
    }
    // Only allow an explicit retry for the same live instances present at the trigger.
    pub fn retry_once(&mut self, c: &Config, selection: &Set) {
        if !self.active || c.test || selection.is_empty() {
            return;
        }
        let mut keys = c.profile().triggers();
        keys.extend(selection.clone());
        let Some(p) = Processes::scan(Some(&keys)) else {
            return;
        };
        if !c.profile().matches(&p) {
            self.note = "Trigger ended. No retry.".into();
            return;
        }
        let mut eligible = Set::new();
        for k in self.remaining.intersection(selection) {
            if self.originals.get(k).is_some_and(|v|v.iter().any(|(id,h)|unsafe{WaitForSingleObject(h.0,0)==WAIT_TIMEOUT}&&p.ids.get(k).is_some_and(|ids|ids.contains(id)))){
                eligible.insert(k.clone());
            }
        }
        if eligible.is_empty() {
            self.note = "No original instances left to retry".into();
            return;
        }
        self.waiting.extend(eligible.clone());
        if !self.journal(c) {
            self.waiting.retain(|k| !eligible.contains(k));
            self.note = "Recovery file unavailable".into();
            return;
        }
        for k in eligible {
            let mut sent = false;
            for (id, h) in &self.originals[&k] {
                if unsafe { WaitForSingleObject(h.0, 0) == WAIT_TIMEOUT }
                    && p.ids.get(&k).is_some_and(|ids| ids.contains(id))
                {
                    sent |= terminate_app(*id, &k);
                }
            }
            if sent {
                self.remaining.remove(&k);
                log(&format!("One-time force close requested: {k}"));
            } else {
                self.waiting.remove(&k);
                log(&format!("Force close unavailable: {k}"));
            }
        }
        self.start = Some(Instant::now());
        self.journal(c);
        self.report();
    }
    pub fn journal(&self, c: &Config) -> bool {
        let path = data("pending.json");
        if !c.recovery
            || self.pending.is_empty() && self.waiting.is_empty() && self.siblings.is_empty()
        {
            let _ = fs::remove_file(path);
            return true;
        }
        write_json(
            path,
            &self
                .waiting
                .union(&self.pending)
                .chain(self.siblings.iter())
                .collect::<BTreeSet<_>>(),
        )
    }
    pub fn restore(&mut self, c: &Config) {
        let Some(p) = Processes::scan(Some(&self.pending)) else {
            return;
        };
        self.guards.clear();
        self.active = false;
        self.verify_until = None;
        self.remaining.clear();
        self.originals.clear();
        self.opened = None;
        self.ended = None;
        let was = self.pending.len();
        self.deferred.clear();
        self.pending.retain(|k| {
            if self.held.contains(k) {
                self.deferred.insert(k.clone());
                return true;
            }
            self.deferred.remove(k);
            if p.live(k) {
                log(&format!("Already running: {k}"));
                return false;
            }
            let ok = if !packaged(k) {
                let parent = std::path::Path::new(k).parent();
                parent
                    .and_then(|dir| shell::desktop_launch(k, dir.to_str()?))
                    .unwrap_or_else(|| {
                        log("Desktop shell unavailable. Using direct launch.");
                        let mut command = std::process::Command::new(k);
                        if let Some(dir) = parent {
                            command.current_dir(dir);
                        }
                        command.spawn().is_ok()
                    })
            } else {
                let path = format!("shell:AppsFolder\\{k}");
                unsafe {
                    ShellExecuteW(
                        null_mut(),
                        wide("open").as_ptr(),
                        wide(&path).as_ptr(),
                        null(),
                        null(),
                        SW_SHOWNORMAL,
                    ) as isize
                        > 32
                }
            };
            log(&format!(
                "{}: {k}",
                if ok {
                    "Launch requested"
                } else {
                    "Launch failed"
                },
            ));
            !ok
        });
        self.journal(c);
        self.note = if !self.pending.is_empty() {
            "Some launches failed".into()
        } else {
            format!("Restored session ({was} apps)")
        };
    }
    // A live representative of every required trigger proves the rule still matches.
    // Avoid a system-wide snapshot until one of those handles signals.
    pub fn stable(&self) -> bool {
        self.active
            && self.waiting.is_empty()
            && self.verify_until.is_none()
            && !self.guards.is_empty()
            && self
                .guards
                .iter()
                .all(|h| unsafe { WaitForSingleObject(h.0, 0) == WAIT_TIMEOUT })
    }
    fn guard(&mut self, p: &Processes, r: &Profile) {
        self.guards.clear();
        for k in r.triggers() {
            let Some(ids) = p.ids.get(&k) else { continue };
            let Some(h) = ids.iter().find_map(|&id| unsafe {
                let h = OpenProcess(0x00100000 | PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
                if h.is_null() {
                    return None;
                }
                let guard = Handle(h);
                let mut b = [0; 4096];
                let mut n = 4096;
                let ok = if packaged(&k) {
                    GetApplicationUserModelId(h, &mut n, b.as_mut_ptr()) == 0 && from(&b) == k
                } else {
                    QueryFullProcessImageNameW(h, 0, b.as_mut_ptr(), &mut n) != 0
                        && String::from_utf16_lossy(&b[..n as usize]).eq_ignore_ascii_case(&k)
                };
                ok.then_some(guard)
            }) else {
                if r.and {
                    self.guards.clear();
                    return;
                }
                continue;
            };
            self.guards.push(h);
            if !r.and {
                return;
            }
        }
    }
    #[cfg(test)]
    pub fn tick(&mut self, c: &Config, stop: bool) {
        self.run(c, stop, None)
    }
    fn run(&mut self, c: &Config, stop: bool, shared: Option<&Processes>) {
        let rule = c.profile();
        let mut keys = rule.triggers();
        keys.extend(self.waiting.clone());
        if self.verify_until.is_some() {
            keys.extend(self.pending.iter().filter(|k| !packaged(k)).cloned());
        }
        let local;
        let p = if let Some(view) = shared {
            view
        } else {
            let Some(scan) = Processes::scan(Some(&keys)) else {
                return;
            };
            local = scan;
            &local
        };
        let on = !stop && rule.matches(&p);
        if let Some(until) = self.verify_until {
            if on {
                let reopened: Vec<_> = self
                    .pending
                    .iter()
                    .filter(|k| !packaged(k) && p.live(k))
                    .cloned()
                    .collect();
                if !reopened.is_empty() {
                    for k in reopened {
                        log(&format!("Reappeared after exit: {k}"));
                        self.pending.remove(&k);
                        self.remaining.insert(k);
                    }
                    self.journal(c);
                    self.report();
                }
            }
            if !on || Instant::now() >= until {
                self.verify_until = None;
            }
        }
        if !on {
            self.opened = None;
        }
        if !self.active && on {
            if self
                .opened
                .get_or_insert_with(Instant::now)
                .elapsed()
                .as_secs()
                < c.before as u64
            {
                self.note = "Waiting to close apps".into();
                return;
            }
            keys.extend(rule.allowed());
            let Some(snapshot) = Processes::scan(Some(&keys)) else {
                return;
            };
            let p = snapshot;
            if !rule.matches(&p) {
                self.opened = None;
                return;
            }
            self.active = true;
            self.guard(&p, rule);
            self.start = Some(Instant::now());
            self.mb = 0;
            self.sizes.clear();
            if !log(&format!("Trigger matched: {}", rule.name)) {
                self.note = "Log unavailable".into();
                return;
            }
            let mut req = requests(&p, rule);
            req.pids.retain(|_, k| !self.siblings.contains(k));
            req.sent.retain(|k| !self.siblings.contains(k));
            for k in req.pids.values().collect::<BTreeSet<_>>() {
                if !log(&format!("Running: {k}")) {
                    self.note = "Log unavailable".into();
                    return;
                }
                if c.memory {
                    self.sizes
                        .insert(k.clone(), p.ids[k].iter().map(|&id| working_set(id)).sum());
                }
            }
            if c.test {
                self.note = format!("Test only: {} candidates", preview(&p, rule).len());
                return;
            }
            self.remaining.clear();
            self.originals.clear();
            for (&id, k) in &req.pids {
                let h = unsafe { OpenProcess(0x00100000, 0, id) };
                if !h.is_null() {
                    self.originals
                        .entry(k.clone())
                        .or_default()
                        .push((id, Handle(h)));
                }
            }
            let initial: Set = req.pids.values().cloned().collect();
            self.waiting = req.sent.clone();
            for k in req.pids.values() {
                if rule.force.contains(k) || shutdown::managed(k) {
                    self.waiting.insert(k.clone());
                }
            }
            if !self.journal(c) {
                self.waiting.clear();
                self.note = "Recovery file unavailable".into();
                return;
            }
            req.sent.clear();
            req.preview = false;
            req.pids.retain(|&pid, k| {
                if rule.force.contains(k) || shutdown::managed(k) {
                    if terminate_app(pid, k) {
                        req.sent.insert(k.clone());
                    }
                    false
                } else {
                    true
                }
            });
            unsafe {
                EnumWindows(Some(close_window), &mut req as *mut _ as _);
            }
            for k in initial.difference(&req.sent) {
                let reason = if shutdown::managed(k) {
                    "Windows shutdown unavailable"
                } else if rule.force.contains(k) {
                    "Force close denied"
                } else {
                    "No accessible main window"
                };
                log(&format!("{reason}: {k}"));
                self.remaining.insert(k.clone());
            }
            self.waiting = req.sent;
            self.journal(c);
            self.report();
            return;
        }
        let expired = stop || self.start.is_some_and(|t| t.elapsed().as_secs() >= 15);
        let count = self.waiting.len();
        self.waiting.retain(|k| {
            if !p.live(k) {
                log(&format!("Closed: {k}"));
                if !packaged(k) {
                    self.verify_until = Some(Instant::now() + std::time::Duration::from_secs(10));
                }
                self.pending.insert(k.clone());
                self.originals.remove(k);
                self.mb += self.sizes.get(k).copied().unwrap_or(0) / 1048576;
                false
            } else if expired {
                log(&format!("Still running: {k}"));
                self.remaining.insert(k.clone());
                false
            } else {
                true
            }
        });
        if self.waiting.len() != count {
            self.journal(c);
            self.report();
        }
        if on
            && self.active
            && self.verify_until.is_none()
            && self.waiting.is_empty()
            && !self.stable()
        {
            self.guard(&p, rule);
        }
        if on {
            self.ended = None;
        }
        if !on && (self.active || stop) && self.waiting.is_empty() {
            if !stop
                && self
                    .ended
                    .get_or_insert_with(Instant::now)
                    .elapsed()
                    .as_secs()
                    < c.after as u64
            {
                self.note = "Waiting to restore".into();
                return;
            }
            self.restore(c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trigger_policy_and_exclusions() {
        let mut rule = Profile {
            trigger: r"C:\Tests\a.exe".into(),
            extra: Set::from([r"C:\Tests\b.exe".into()]),
            targets: Set::from([
                r"C:\Tests\b.exe".into(),
                r"C:\Tests\c.exe".into(),
                r"C:\Tests\d.exe".into(),
            ]),
            exclusions: Set::from([r"C:\Tests\d.exe".into()]),
            ..Default::default()
        };
        let mut p = Processes::default();
        assert!(!rule.matches(&p));
        p.ids.insert(r"C:\Tests\b.exe".into(), vec![7]);
        assert!(rule.matches(&p));
        rule.and = true;
        assert!(!rule.matches(&p));
        p.ids.insert(r"C:\Tests\a.exe".into(), vec![6]);
        assert!(rule.matches(&p));
        assert_eq!(rule.allowed(), Set::from([r"C:\Tests\c.exe".into()]));
    }
    #[test]
    fn restricted_process_is_a_trigger_only() {
        let mut p = Processes::default();
        let key = "process:VALORANT-Win64-Shipping.exe";
        p.ids.insert(key.into(), vec![42]);
        assert!(p.triggered(r"C:\Games\VALORANT-Win64-Shipping.exe"));
        assert!(!p.triggered(r"C:\Games\RiotClientServices.exe"));
        let mut profile = Profile::default();
        profile.targets.insert(key.into());
        assert!(profile.allowed().is_empty());
        assert!(matches_name(key, &wide("VALORANT-Win64-Shipping.exe")));
    }
    #[test]
    fn filename_match_is_exact() {
        assert!(matches_name(r"C:\Apps\AbC.exe", &wide("abc.exe")));
        assert!(!matches_name(r"C:\Apps\AbC.exe", &wide("abc.exe.bak")));
    }
}
#[cfg(test)]
#[path = "fixtures/scenario.rs"]
mod integration;

#[derive(Default)]
pub struct Watch {
    jobs: Vec<(usize, Engine)>,
    pub pending: Set,
    pub remaining: Set,
    pub active: bool,
    pub mb: usize,
    pub note: String,
}
impl Watch {
    pub fn stable(&self) -> bool {
        !self.jobs.is_empty() && self.jobs.iter().all(|(_, e)| e.stable())
    }
    pub fn restore(&mut self, c: &Config) {
        let mut recovery = Engine {
            pending: std::mem::take(&mut self.pending),
            ..Default::default()
        };
        recovery.restore(c);
        self.pending = recovery.pending;
        self.note = recovery.note;
    }
    fn summarize(&mut self) {
        self.remaining.clear();
        self.pending.clear();
        self.mb = 0;
        let mut count = 0;
        for (_, e) in &self.jobs {
            self.remaining.extend(e.remaining.iter().cloned());
            self.pending.extend(e.pending.iter().cloned());
            if e.active {
                count += 1;
                self.mb += e.mb;
            }
        }
        self.active = count > 0;
        self.note = if self.jobs.len() == 1 {
            self.jobs[0].1.note.clone()
        } else {
            format!(
                "{count} active · {} closed · {} still open",
                self.pending.len(),
                self.remaining.len()
            )
        };
    }
    pub fn retry_once(&mut self, c: &Config, selected: &Set) {
        let mut config = c.clone();
        for (i, e) in &mut self.jobs {
            if e.active && !e.remaining.is_disjoint(selected) {
                config.index = *i;
                e.retry_once(&config, selected);
            }
        }
        self.summarize();
    }
    pub fn tick(&mut self, c: &Config, stop: bool) {
        if self.jobs.is_empty() {
            if stop {
                self.restore(c);
                return;
            }
            self.jobs = c
                .profiles
                .iter()
                .enumerate()
                .filter(|(_, r)| r.ready())
                .map(|(i, _)| (i, Engine::default()))
                .collect();
        }
        let mut keys = Set::new();
        for (i, e) in &self.jobs {
            keys.extend(c.profiles[*i].triggers());
            keys.extend(e.waiting.iter().cloned());
            if e.verify_until.is_some() {
                keys.extend(e.pending.iter().filter(|k| !packaged(k)).cloned());
            }
        }
        let Some(view) = Processes::scan(Some(&keys)) else {
            return;
        };
        if !stop
            && self
                .jobs
                .iter()
                .all(|(i, e)| !e.active && e.opened.is_none() && !c.profiles[*i].matches(&view))
        {
            return;
        }
        let mut config = c.clone();
        // Start newly matching rules before releasing another rule's targets.
        let mut order: Vec<_> = (0..self.jobs.len()).collect();
        order.sort_by_key(|&j| !c.profiles[self.jobs[j].0].matches(&view));
        for j in order {
            let i = self.jobs[j].0;
            let mut siblings = Set::new();
            let mut held = Set::new();
            for (other, job) in &self.jobs {
                if *other == i {
                    continue;
                }
                siblings.extend(job.pending.iter().chain(job.waiting.iter()).cloned());
                if !stop && job.active {
                    held.extend(c.profiles[*other].allowed());
                }
            }
            let e = &mut self.jobs[j].1;
            e.siblings = siblings;
            e.held = held;
            if !stop && e.stable() {
                continue;
            }
            config.index = i;
            // Never close another enabled trigger.
            for (other, _) in &self.jobs {
                if *other != i {
                    config.profiles[i]
                        .exclusions
                        .extend(c.profiles[*other].triggers());
                }
            }
            self.jobs[j].1.run(&config, stop, Some(&view));
        }
        let held: Set = self
            .jobs
            .iter()
            .filter(|(_, e)| e.active)
            .flat_map(|(i, _)| c.profiles[*i].allowed())
            .collect();
        for j in 0..self.jobs.len() {
            let e = &self.jobs[j].1;
            if !e.active
                && !e.deferred.is_empty()
                && e.pending
                    .iter()
                    .any(|k| e.deferred.contains(k) && !held.contains(k))
            {
                let siblings: Set = self
                    .jobs
                    .iter()
                    .enumerate()
                    .filter(|(n, _)| *n != j)
                    .flat_map(|(_, (_, e))| e.pending.iter().chain(e.waiting.iter()).cloned())
                    .collect();
                let e = &mut self.jobs[j].1;
                e.siblings = siblings;
                e.held = held.clone();
                e.restore(c);
            }
        }
        self.summarize();
        if stop {
            self.jobs.clear();
        }
    }
}

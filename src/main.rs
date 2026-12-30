#![windows_subsystem = "windows"]
use std::{
    collections::BTreeSet,
    path::PathBuf,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{LibraryLoader::*, Threading::*},
    UI::{Controls::Dialogs::*, HiDpi::*, Shell::*, WindowsAndMessaging::*},
};
mod engine;
mod identity;
mod rules;
mod shutdown;
use engine::*;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn from(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|&v| v == 0).unwrap_or(s.len())])
}
use std::fs;
mod config;
mod settings;
mod shell;
use config::*;
use shell::catalog;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
const RED: u32 = 0x5050ff;

const ROW: i32 = 44;
const START: i32 = 186;
const COUNT: usize = 8;
const SIDE: i32 = 402;
const TRAY: u32 = WM_APP + 1;
const READY: u32 = WM_APP + 2;
#[derive(Default)]
struct Ui {
    running: [bool; 2],
    mouse: (i32, i32),
    dynamic: Set,
    private_font: HANDLE,
    cfg: Config,
    tab: usize,
    links: [bool; 3],
    rename: HWND,
    loading: bool,
    hidden: bool,
    h: HWND,
    edit: [HWND; 2],
    font: [HFONT; 3],
    scale: f32,
    items: Vec<(String, String)>,
    live: Processes,
    offset: [usize; 2],
    trigger: String,
    chosen: Set,
    only: bool,
    watch: bool,
    engine: Watch,
    editing: bool,
    new_rule: bool,
    draft: Profile,
    before_pick: Profile,
    picker: usize,
    home_offset: usize,
    loaded: bool,
    status: String,
}
static INVENTORY: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
fn fallback_name(key: &str) -> String {
    let key = key.strip_prefix("process:").unwrap_or(key);
    if basename(key).eq_ignore_ascii_case("VALORANT-Win64-Shipping.exe") {
        return "VALORANT".into();
    }
    if packaged(key) {
        return key
            .split('_')
            .next()
            .unwrap_or("App")
            .rsplit('.')
            .next()
            .unwrap_or("App")
            .to_string();
    }
    let leaf = basename(key);
    if leaf.to_lowercase().ends_with(".exe") {
        leaf[..leaf.len() - 4].to_string()
    } else {
        leaf.to_string()
    }
}
impl Ui {
    fn px(&self, v: i32) -> i32 {
        (v as f32 * self.scale).round() as i32
    }
    fn rect(&self, x: i32, y: i32, w: i32, h: i32) -> RECT {
        RECT {
            left: self.px(x),
            top: self.px(y),
            right: self.px(x + w),
            bottom: self.px(y + h),
        }
    }
    fn width(&self) -> i32 {
        804
    }
    fn name(&self, key: &str) -> String {
        self.items
            .iter()
            .find(|i| i.1 == key)
            .map(|i| i.0.clone())
            .unwrap_or_else(|| fallback_name(key))
    }
    fn add(&mut self, name: &str, k: &str) {
        if !identity::broker(k)
            && (valid(k) || name_only(k))
            && !self.items.iter().any(|i| i.1.eq_ignore_ascii_case(k))
            && std::env::current_exe()
                .ok()
                .is_none_or(|p| !p.to_string_lossy().eq_ignore_ascii_case(k))
        {
            let label = if basename(k).eq_ignore_ascii_case("RiotClientServices.exe") {
                "Riot Client Services".to_owned()
            } else if basename(k).eq_ignore_ascii_case("VALORANT-Win64-Shipping.exe") {
                "VALORANT".to_owned()
            } else if name_only(k) || name == k || name.to_lowercase().ends_with(".exe") {
                fallback_name(k)
            } else {
                name.to_string()
            };
            self.items.push((label, k.to_string()));
        }
    }
    fn sort(&mut self) {
        self.items.sort_by_cached_key(|i| {
            (
                !(self.cfg.pins && self.cfg.favorites.contains(&i.1)),
                i.0.to_lowercase(),
            )
        });
    }
    fn refresh(&mut self) -> bool {
        let Some(p) = Processes::scan(None) else {
            return false;
        };
        let changed = self.live.names != p.names;
        self.live = p;
        if !changed && !self.items.is_empty() && self.loaded {
            return false;
        }
        self.items.retain(|i| {
            !self.dynamic.contains(&i.1)
                || self.live.names.contains(&i.1)
                || self.trigger == i.1
                || self.cfg.profile().extra.contains(&i.1)
                || self.chosen.contains(&i.1)
                || self.cfg.manual.contains(&i.1)
        });
        self.dynamic.retain(|k| self.live.names.contains(k));
        for k in self.live.names.clone() {
            if name_only(&k)
                && self
                    .items
                    .iter()
                    .any(|i| !name_only(&i.1) && basename(&i.1).eq_ignore_ascii_case(&k[8..]))
            {
                continue;
            }
            let len = self.items.len();
            self.add(basename(&k), &k);
            if self.items.len() != len {
                self.dynamic.insert(k);
            }
        }
        self.sort();
        true
    }
    unsafe fn rows(&self, n: usize) -> Vec<usize> {
        let mut b = [0; 256];
        GetWindowTextW(self.edit[n], b.as_mut_ptr(), 256);
        let q = from(&b).to_lowercase();
        self.items
            .iter()
            .enumerate()
            .filter(|(_, i)| {
                (n == 0
                    || i.1 != self.draft.trigger
                        && !self.draft.extra.contains(&i.1)
                        && (!self.only || self.draft.targets.contains(&i.1)))
                    && (!self.running[n] || self.live.triggered(&i.1))
                    && (i.0.to_lowercase().contains(&q)
                        || basename(&i.1).to_lowercase().contains(&q))
            })
            .map(|(j, _)| j)
            .collect()
    }
    unsafe fn resize(&self) {
        let mut r = self.rect(0, 0, self.width(), self.height());
        AdjustWindowRectExForDpi(
            &mut r,
            (WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX) as _,
            0,
            0,
            GetDpiForWindow(self.h),
        );
        let mut area = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut area as *mut _ as _, 0);
        let mut old = RECT::default();
        GetWindowRect(self.h, &mut old);
        let w = r.right - r.left;
        let h = r.bottom - r.top;
        let x = if IsWindowVisible(self.h) == 0 {
            (area.right - w) / 2
        } else {
            old.left.min(area.right - w)
        };
        SetWindowPos(
            self.h,
            null_mut(),
            if self.cfg.remember && !self.rename.is_null() {
                self.cfg.pos.unwrap_or((x, 0)).0.min(area.right - w)
            } else {
                x
            }
            .max(0),
            if self.cfg.remember && !self.rename.is_null() {
                self.cfg
                    .pos
                    .unwrap_or((0, (area.bottom - h) / 2))
                    .1
                    .min(area.bottom - h)
            } else {
                (area.bottom - h) / 2
            }
            .max(0),
            w,
            h,
            SWP_NOZORDER,
        );
    }
    unsafe fn fill(&self, d: HDC, x: i32, y: i32, w: i32, h: i32, c: u32) {
        let brush = CreateSolidBrush(c);
        FillRect(d, &self.rect(x, y, w, h), brush);
        DeleteObject(brush);
    }
    unsafe fn text(&self, d: HDC, x: i32, y: i32, w: i32, s: &str, font: usize, color: u32) {
        SelectObject(d, self.font[font]);
        SetTextColor(d, color);
        let mut t = wide(s);
        DrawTextW(
            d,
            t.as_mut_ptr(),
            -1,
            &mut self.rect(x, y, w, [19, 24, 34][font]),
            DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX | DT_VCENTER,
        );
    }
    fn surface(&self) -> u32 {
        let t = &self.cfg.theme;
        mix(t.bg, if t.bg == 0 { 0xf8f4ff } else { t.text }, 8)
    }
    fn muted(&self) -> u32 {
        let t = &self.cfg.theme;
        if t.bg == 0 && t.text == RED {
            0xa9a3b2
        } else {
            mix(t.bg, t.text, 72)
        }
    }
    unsafe fn round(&self, d: HDC, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32) {
        let brush = CreateSolidBrush(c);
        let old = SelectObject(d, brush);
        let pen = SelectObject(d, GetStockObject(NULL_PEN));
        let b = self.rect(x, y, w, h);
        RoundRect(
            d,
            b.left,
            b.top,
            b.right,
            b.bottom,
            self.px(r * 2),
            self.px(r * 2),
        );
        SelectObject(d, pen);
        SelectObject(d, old);
        DeleteObject(brush);
    }
    unsafe fn centered(&self, d: HDC, x: i32, y: i32, w: i32, h: i32, s: &str, f: usize, c: u32) {
        SelectObject(d, self.font[f]);
        SetTextColor(d, c);
        let mut buf = wide(s);
        DrawTextW(
            d,
            buf.as_mut_ptr(),
            -1,
            &mut self.rect(x, y, w, h),
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }
    unsafe fn button(&self, d: HDC, x: i32, y: i32, w: i32, s: &str, primary: bool) {
        let t = &self.cfg.theme;
        let over = self.over(x, y, w, 34);
        let bg = if primary { t.accent } else { self.surface() };
        self.round(
            d,
            x,
            y,
            w,
            34,
            9,
            if over { mix(bg, t.text, 20) } else { bg },
        );
        self.centered(
            d,
            x + 4,
            y,
            w - 8,
            34,
            s,
            1,
            if primary { t.bg } else { t.text },
        );
    }
    fn over(&self, x: i32, y: i32, w: i32, h: i32) -> bool {
        (x..x + w).contains(&self.mouse.0) && (y..y + h).contains(&self.mouse.1)
    }
    unsafe fn brand(&self, d: HDC) {
        DrawIconEx(
            d,
            self.px(21),
            self.px(13),
            LoadIconW(GetModuleHandleW(null()), 1 as _),
            self.px(32),
            self.px(32),
            0,
            null_mut(),
            DI_NORMAL,
        );
        self.text(d, 62, 12, 155, "PauseList", 2, self.cfg.theme.text);
    }
    unsafe fn draw(&self) {
        let mut ps = PAINTSTRUCT::default();
        let target = BeginPaint(self.h, &mut ps);
        let d = CreateCompatibleDC(target);
        let w = self.px(self.width());
        let h = self.px(self.height());
        let bitmap = CreateCompatibleBitmap(target, w, h);
        let old = SelectObject(d, bitmap);
        SetBkMode(d, TRANSPARENT as _);
        self.fill(d, 0, 0, self.width(), self.height(), self.cfg.theme.bg);
        if self.tab != 0 {
            self.settings_draw(d)
        } else {
            self.checklist(d)
        }
        BitBlt(target, 0, 0, w, h, d, 0, 0, SRCCOPY);
        SelectObject(d, old);
        DeleteObject(bitmap);
        DeleteDC(d);
        EndPaint(self.h, &ps);
    }
    fn save(&mut self) {
        LOG.store(self.cfg.logging, std::sync::atomic::Ordering::Relaxed);
        if !write_json(data("settings.json"), &self.cfg) {
            self.status = "Cannot save settings".into();
        }
    }
    unsafe fn review(&mut self) {
        if self.watch && !self.engine.remaining.is_empty() {
            self.refresh();
            let keys: Vec<_> = self
                .engine
                .remaining
                .iter()
                .filter(|k| self.live.live(k))
                .cloned()
                .collect();
            if keys.is_empty() {
                self.info("The apps left open have since exited. No changes were made.");
                return;
            }
            let mut choices: Vec<_> = keys
                .iter()
                .map(|k| format!("Force close {} once...", self.name(k)))
                .collect();
            choices.push("Force close all listed apps once...".into());
            choices.push("Leave running".into());
            let item = settings::menu(
                self.h,
                &choices.iter().map(String::as_str).collect::<Vec<_>>(),
            );
            if item == 0 || item > keys.len() + 1 {
                return;
            }
            let selected: Set = if item <= keys.len() {
                Set::from([keys[item - 1].clone()])
            } else {
                keys.into_iter().collect()
            };
            let names = selected
                .iter()
                .map(|k| self.name(k))
                .collect::<Vec<_>>()
                .join("\n");
            if self.confirm(&format!("Force close these apps for this session only?\n\n{names}\n\nUnsaved work can be lost. This will not change your saved rule.")){
 self.engine.retry_once(&self.cfg,&selected);self.status=self.engine.note.clone();
 }
            return;
        }
    }
    unsafe fn toggle_watch(&mut self) {
        if self.watch {
            self.stop()
        } else if !self.cfg.profiles.iter().any(Profile::ready) {
            self.info("Enable a rule first.");
        } else if log("Monitoring started") {
            self.watch = true;
            self.status = "Watching".into();
            SetTimer(self.h, 1, self.cfg.interval, None);
            PostMessageW(self.h, WM_TIMER, 1, 0);
        } else {
            self.info("Cannot write the activity log.");
        }
    }
    unsafe fn stop(&mut self) {
        KillTimer(self.h, 1);
        self.engine.tick(&self.cfg, true);
        self.watch = false;
        if !self.hidden {
            self.refresh();
        }
        self.status = if self.engine.pending.is_empty() {
            "Monitoring off"
        } else {
            "Restart failed. See activity log."
        }
        .into();
    }
}
thread_local! {static UI:std::cell::RefCell<Ui>=Default::default();}
unsafe fn tray(h: HWND, show: bool) {
    let mut t = NOTIFYICONDATAW::default();
    t.cbSize = size_of::<NOTIFYICONDATAW>() as _;
    t.hWnd = h;
    t.uID = 1;
    t.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    t.uCallbackMessage = TRAY;
    t.hIcon = LoadIconW(GetModuleHandleW(null()), 1 as _);
    let s = wide("PauseList  |  Click to open");
    t.szTip[..s.len()].copy_from_slice(&s);
    Shell_NotifyIconW(if show { NIM_ADD } else { NIM_DELETE }, &t);
}
unsafe extern "system" fn procwin(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_CTLCOLOREDIT => {
            let (fg, bg) = UI.with(|c| {
                c.try_borrow()
                    .map(|u| (u.cfg.theme.text, u.surface()))
                    .unwrap_or((RED, 0))
            });
            SetTextColor(w as _, fg);
            SetBkColor(w as _, bg);
            SetDCBrushColor(w as _, bg);
            return GetStockObject(DC_BRUSH) as _;
        }
        WM_ERASEBKGND => return 1,
        WM_COMMAND if w >> 16 == EN_CHANGE as usize => {
            PostMessageW(h, WM_APP + 4, w & 65535, 0);
            return 0;
        }
        WM_DESTROY => {
            tray(h, false);
            PostQuitMessage(0);
            return 0;
        }
        WM_SHOWWINDOW if w != 0 => {
            PostMessageW(h, WM_APP + 5, 0, 0);
        }
        TRAY if l == WM_LBUTTONUP as isize || l == WM_RBUTTONUP as isize => {
            ShowWindow(h, SW_RESTORE);
            SetWindowPos(
                h,
                null_mut(),
                0,
                0,
                0,
                0,
                SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
            );
            SetForegroundWindow(h);
            tray(h, false);
            return 0;
        }
        WM_SYSCOMMAND if w & 0xfff0 == SC_MINIMIZE as usize => {
            if !UI.with(|c| c.try_borrow().is_ok_and(|u| u.cfg.hide_tray)) {
                tray(h, true);
            }
            ShowWindow(h, SW_HIDE);
            KillTimer(h, 2);
            PostMessageW(h, WM_APP + 6, 0, 0);
            return 0;
        }
        _ if m == WM_CLOSE || m == WM_APP + 9 => {
            let exit = UI.with(|cell| {
                let Ok(mut u) = cell.try_borrow_mut() else {
                    return false;
                };
                if !u.hidden {
                    u.position();
                }
                if m == WM_CLOSE && u.cfg.close_tray {
                    PostMessageW(h, WM_SYSCOMMAND, SC_MINIMIZE as _, 0);
                    return false;
                }
                if u.watch {
                    u.stop()
                }
                true
            });
            if exit {
                DestroyWindow(h);
            }
            return 0;
        }
        _ => {}
    }
    if m == WM_APP + 3 {
        let mut path = [0; 4096];
        let mut dlg = OPENFILENAMEW::default();
        dlg.lStructSize = size_of::<OPENFILENAMEW>() as _;
        dlg.hwndOwner = h;
        dlg.lpstrFile = path.as_mut_ptr();
        dlg.nMaxFile = 4096;
        let f = wide("Applications\0*.exe\0");
        dlg.lpstrFilter = f.as_ptr();
        dlg.Flags = OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR;
        if GetOpenFileNameW(&mut dlg) != 0 {
            let k = from(&path);
            UI.with_borrow_mut(|u| {
                u.cfg.manual.insert(k.clone());
                u.save();
                u.add(basename(&k), &k);
                u.sort();
                if u.picker != 0 {
                    SetWindowTextW(u.edit[u.picker - 1], wide(&u.name(&k)).as_ptr());
                }
                u.status = "Added to both lists".into();
            });
        }
        return 0;
    }
    let handled = UI.with(|cell| {
        let Ok(mut u) = cell.try_borrow_mut() else {
            return false;
        };
        if u.h.is_null() {
            return false;
        }
        match m {
            WM_PAINT => {
                if u.rename.is_null() {
                    ValidateRect(h, null());
                    return true;
                }
                u.draw();
                return true;
            }
            WM_MOUSEMOVE => {
                let pos = (
                    ((l & 65535) as f32 / u.scale) as i32,
                    ((l >> 16) as f32 / u.scale) as i32,
                );
                let zone = |(x, y): (i32, i32)| {
                    (
                        x / SIDE,
                        x % SIDE >= 338,
                        if y < START {
                            y / 35
                        } else if y < 495 {
                            (y - START) / ROW + 10
                        } else {
                            y / 28 + 20
                        },
                        if y > 535 || u.tab > 0 { x / 64 } else { 0 },
                    )
                };
                let different = zone(u.mouse) != zone(pos);
                u.mouse = pos;
                if different {
                    InvalidateRect(h, null(), 0);
                }
                return true;
            }
            WM_TIMER if w == 2 => {
                if u.hidden || u.tab != 0 || !u.loaded || !u.refresh() {
                    return true;
                }
            }
            WM_LBUTTONUP => {
                let x = ((l & 65535) as f32 / u.scale) as i32;
                let y = ((l >> 16) as f32 / u.scale) as i32;
                if u.tab != 0 {
                    u.settings_click(x, y);
                    InvalidateRect(h, null(), 0);
                    return true;
                }
                u.click(x, y);
            }
            WM_MOUSEWHEEL => {
                let delta = (w >> 16) as i16;
                let step = if delta > 0 { -1 } else { 1 };
                if u.tab == 0 && u.picker != 0 {
                    let n = u.picker - 1;
                    u.offset[n] = u.offset[n].saturating_add_signed(step * 3);
                } else if u.tab == 0 && !u.editing {
                    u.home_offset = u
                        .home_offset
                        .saturating_add_signed(step)
                        .min(u.cfg.profiles.len().saturating_sub(6));
                }
            }
            READY => {
                u.loading = false;
                let Some(s) = INVENTORY.lock().unwrap().take() else {
                    return true;
                };
                if u.hidden {
                    return true;
                }
                u.items.clear();
                u.dynamic.clear();
                u.loaded = false;
                for line in s.lines() {
                    if let Some((name, key)) = line.split_once('\t') {
                        u.add(name, key)
                    }
                }
                u.refresh();
                for k in u
                    .chosen
                    .clone()
                    .into_iter()
                    .chain([u.trigger.clone()])
                    .chain(u.cfg.manual.clone())
                    .chain(u.cfg.profile().extra.clone())
                {
                    u.add(basename(&k), &k);
                }
                u.sort();
                u.loaded = true;
                u.status = if u.watch {
                    "Watching for trigger"
                } else if s.is_empty() {
                    "Running apps only"
                } else {
                    "Monitoring off"
                }
                .into();
            }
            WM_TIMER if w == 1 && u.watch => {
                let u = &mut *u;
                if u.engine.stable() {
                    return true;
                }
                let old = (u.engine.active, u.engine.pending.len(), u.status.clone());
                let prev = u.engine.note.clone();
                u.engine.tick(&u.cfg, false);
                if !u.cfg.hide_tray
                    && u.cfg.notifications
                    && prev != u.engine.note
                    && !u.engine.note.is_empty()
                {
                    notify(h, &u.engine.note);
                }
                u.status = if u.cfg.test {
                    format!("TEST   {}", u.engine.note)
                } else if u.engine.active {
                    if u.cfg.memory {
                        format!("{}   /   ~{} MB", u.engine.note, u.engine.mb)
                    } else {
                        u.engine.note.clone()
                    }
                } else if !u.engine.pending.is_empty() {
                    "Restore failed".into()
                } else {
                    "Watching for trigger".into()
                };
                if IsWindowVisible(h) == 0 {
                    return true;
                }
                if old != (u.engine.active, u.engine.pending.len(), u.status.clone()) {
                    u.refresh();
                } else {
                    return true;
                }
            }
            _ if m == WM_APP + 4 => {
                if w < 2 {
                    u.offset[w] = 0;
                }
            }
            WM_HOTKEY if w == 22 => {
                u.toggle_watch();
            }
            _ if m == WM_APP + 6 => {
                if IsWindowVisible(h) == 0 {
                    if !u.hidden {
                        u.position();
                    }
                    u.hidden = true;
                    u.release();
                    if !u.rename.is_null() {
                        u.drop_fonts();
                    }
                }
                return true;
            }
            _ if m == WM_APP + 5 => {
                u.hidden = false;
                SetTimer(h, 2, 3500, None);
                if u.rename.is_null() {
                    init_controls(&mut u);
                }
                if u.font[0].is_null() {
                    u.fonts()
                }
                if !u.loaded {
                    u.discover()
                } else {
                    u.refresh();
                }
            }
            _ => return false,
        }
        for n in 0..2 {
            u.offset[n] = u.offset[n].min(u.rows(n).len().saturating_sub(COUNT));
        }
        InvalidateRect(h, null(), 0);
        true
    });
    if handled {
        0
    } else {
        DefWindowProcW(h, m, w, l)
    }
}
fn main() {
    if std::env::args_os().nth(1).is_some_and(|a| a == "--catalog") {
        use std::io::Write;
        let _ = std::io::stdout().write_all(catalog().as_bytes());
        return;
    }
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let portable = portable_dir().join("portable.flag").exists();
        let class = wide(if portable {
            "PauseList.Rust.Portable"
        } else {
            "PauseList.Rust.Release"
        });
        let _mutex = CreateMutexW(
            null(),
            0,
            wide(if portable {
                "Local\\PauseList.Portable"
            } else {
                "Local\\PauseList.Singleton"
            })
            .as_ptr(),
        );
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let h = FindWindowW(class.as_ptr(), null());
            if h.is_null() {
                MessageBoxW(null_mut(),wide("An earlier version of PauseList is already running. Exit it from Settings > About, then launch this version again.").as_ptr(),wide("PauseList").as_ptr(),MB_OK|MB_ICONINFORMATION);
                return;
            }
            ShowWindow(h, SW_RESTORE);
            SetForegroundWindow(h);
            PostMessageW(h, WM_APP + 5, 0, 0);
            tray(h, false);
            return;
        }
        let instance = GetModuleHandleW(null());
        let mut wc = WNDCLASSW::default();
        wc.hInstance = instance;
        wc.hIcon = LoadIconW(instance, 1 as _);
        wc.lpszClassName = class.as_ptr();
        wc.lpfnWndProc = Some(procwin);
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        RegisterClassW(&wc);
        let h = CreateWindowExW(
            0,
            class.as_ptr(),
            wide("PauseList").as_ptr(),
            WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN,
            0,
            0,
            400,
            600,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if h.is_null() {
            return;
        }

        UI.with_borrow_mut(|u| {
            u.h = h;
            u.cfg = Config::init();
            if u.cfg.minimize {
                u.trigger = u.cfg.profile().trigger.clone();
                u.chosen = u.cfg.profile().targets.clone();
                u.scale = 1.0;
            } else {
                init_controls(u);
            }
            u.hotkey();
            if u.cfg.cleanup && fs::metadata(data("Activity.log")).is_ok_and(|m| m.len() > 1048576)
            {
                let _ = fs::rename(data("Activity.log"), data("Previous.log"));
            }
            if let Some(mut keys) = load::<Set>(data("pending.json")) {
                keys.retain(|k| valid(k));
                if !keys.is_empty() {
                    if u.confirm(&format!(
                        "Previous session interrupted. Restore these apps if absent?\n\n{}",
                        keys.iter().cloned().collect::<Vec<_>>().join("\n")
                    )) {
                        u.engine.pending = keys;
                        u.engine.restore(&u.cfg)
                    } else {
                        let _ = fs::remove_file(data("pending.json"));
                    }
                }
            }
            if u.cfg.autowatch {
                u.toggle_watch();
            }
            if u.cfg.minimize {
                u.hidden = true;
                if !u.cfg.hide_tray {
                    tray(h, true);
                }
                if !u.rename.is_null() {
                    u.drop_fonts();
                }
                u.release();
            } else {
                SetWindowPos(
                    h,
                    null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
                );
                u.discover();
                SetTimer(h, 2, 3500, None);
            }
        });
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn riot_services_are_not_the_game() {
        let mut u = Ui::default();
        u.add("VALORANT", r"C:\Games\RiotClientServices.exe");
        u.add("VALORANT", r"C:\Games\VALORANT-Win64-Shipping.exe");
        assert_eq!(u.items[0].0, "Riot Client Services");
        assert_eq!(u.items[1].0, "VALORANT");
    }
    #[test]
    fn paths_and_ids() {
        assert!(valid(r"C:\Tools\Demo.exe"));
        assert!(valid("Example_abc!App"));
        assert!(!valid("Demo.exe"));
        assert!(!valid(r"C:\Docs\notes.txt"));
    }
    #[test]
    fn discovery_returns_apps() {
        let list = catalog();
        assert!(list
            .lines()
            .any(|line| line.split_once('\t').is_some_and(|(_, k)| valid(k))));
    }
    #[test]
    fn missing_trigger_is_inert() {
        let mut engine = Engine::default();
        let mut c = Config::default();
        c.profile_mut().trigger = r"C:\Missing-PauseList-test\Absent.exe".into();
        engine.tick(&c, false);
        assert!(!engine.active && engine.pending.is_empty());
    }
}

impl Ui {
    unsafe fn icon(&self, d: HDC, x: i32, y: i32, k: &str) {
        let mut info = SHFILEINFOW::default();
        let p = if packaged(k) {
            format!("shell:AppsFolder\\{k}")
        } else {
            k.to_owned()
        };
        if SHGetFileInfoW(
            wide(&p).as_ptr(),
            0,
            &mut info,
            size_of::<SHFILEINFOW>() as _,
            SHGFI_ICON | SHGFI_SMALLICON,
        ) != 0
            && !info.hIcon.is_null()
        {
            DrawIconEx(
                d,
                self.px(x),
                self.px(y),
                info.hIcon,
                self.px(18),
                self.px(18),
                0,
                null_mut(),
                DI_NORMAL,
            );
            DestroyIcon(info.hIcon);
        }
    }
    unsafe fn position(&mut self) {
        if self.cfg.remember && !self.rename.is_null() {
            let mut r = RECT::default();
            GetWindowRect(self.h, &mut r);
            self.cfg.pos = Some((r.left, r.top));
            self.save();
        }
    }
    fn discover(&mut self) {
        if self.loading {
            return;
        }
        self.loading = true;
        let id = self.h as usize;
        std::thread::spawn(move || {
            // Keep shell extensions and COM caches out of the long-lived process.
            let result = std::env::current_exe()
                .ok()
                .and_then(|exe| {
                    std::process::Command::new(exe)
                        .arg("--catalog")
                        .output()
                        .ok()
                })
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .unwrap_or_default();
            *INVENTORY.lock().unwrap() = Some(result);
            unsafe {
                PostMessageW(id as _, READY, 0, 0);
            }
        });
    }
    fn release(&mut self) {
        self.items = Vec::new();
        self.dynamic.clear();
        self.live = Processes::default();
        self.loaded = false;
        self.offset = [0, 0];
    }
    unsafe fn drop_fonts(&mut self) {
        for e in self.edit.into_iter().chain([self.rename]) {
            SendMessageW(e, WM_SETFONT, 0, 0);
        }
        for f in &mut self.font {
            if !f.is_null() {
                DeleteObject(*f);
                *f = null_mut();
            }
        }
        if !self.private_font.is_null() {
            RemoveFontMemResourceEx(self.private_font);
            self.private_font = null_mut();
        }
    }
}
unsafe fn notify(h: HWND, msg: &str) {
    tray(h, true);
    let mut t = NOTIFYICONDATAW::default();
    t.cbSize = size_of::<NOTIFYICONDATAW>() as _;
    t.hWnd = h;
    t.uID = 1;
    t.uFlags = NIF_INFO;
    let title = wide("PauseList");
    t.szInfoTitle[..title.len()].copy_from_slice(&title);
    let body = wide(msg);
    let n = body.len().min(255);
    t.szInfo[..n].copy_from_slice(&body[..n]);
    Shell_NotifyIconW(NIM_MODIFY, &t);
}

unsafe fn init_controls(u: &mut Ui) {
    let h = u.h;
    let instance = GetModuleHandleW(null());
    u.scale = GetDpiForWindow(h) as f32 / 96.;
    let mut area = RECT::default();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut area as *mut _ as _, 0);
    u.scale = u
        .scale
        .min((area.bottom - area.top - 65) as f32 / 606.)
        .min((area.right - area.left - 20) as f32 / 804.);
    u.rename = CreateWindowExW(
        0,
        wide("EDIT").as_ptr(),
        null(),
        WS_CHILD | ES_AUTOHSCROLL as u32,
        u.px(240),
        u.px(494),
        u.px(525),
        u.px(26),
        h,
        3 as _,
        instance,
        null(),
    );
    {
        u.fonts();
    }
    for n in 0..2 {
        let e = CreateWindowExW(
            0,
            wide("EDIT").as_ptr(),
            null(),
            WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            u.px(40),
            u.px(136),
            u.px(432),
            u.px(22),
            h,
            n as _,
            instance,
            null(),
        );
        SendMessageW(e, WM_SETFONT, u.font[1] as _, 1);
        u.edit[n] = e;
        SendMessageW(e, 0x1501, 1, wide("Search apps").as_ptr() as _);
    }
    u.profile();
}

use super::*;
use std::sync::atomic::Ordering::Relaxed;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
const TABS: [&str; 5] = ["General", "Appearance", "Rules", "Advanced", "About"];
fn flag(v: bool) -> String {
    if v { "On" } else { "Off" }.into()
}
pub unsafe fn menu(h: HWND, items: &[&str]) -> usize {
    let p = CreatePopupMenu();
    for (i, s) in items.iter().enumerate() {
        AppendMenuW(p, MF_STRING, i + 1, wide(s).as_ptr());
    }
    let mut pt = POINT::default();
    GetCursorPos(&mut pt);
    let id = TrackPopupMenu(p, TPM_RETURNCMD | TPM_NONOTIFY, pt.x, pt.y, 0, h, null());
    DestroyMenu(p);
    id as usize
}
unsafe fn json_file(h: HWND, save: bool) -> Option<PathBuf> {
    let mut p = [0; 4096];
    let mut f = OPENFILENAMEW::default();
    f.lStructSize = size_of::<OPENFILENAMEW>() as _;
    f.hwndOwner = h;
    f.lpstrFile = p.as_mut_ptr();
    f.nMaxFile = 4096;
    let filter = wide("JSON files\0*.json\0");
    let ext = wide("json");
    f.lpstrFilter = filter.as_ptr();
    f.lpstrDefExt = ext.as_ptr();
    f.Flags = OFN_NOCHANGEDIR
        | if save {
            OFN_OVERWRITEPROMPT
        } else {
            OFN_FILEMUSTEXIST
        };
    if (if save {
        GetSaveFileNameW(&mut f)
    } else {
        GetOpenFileNameW(&mut f)
    }) == 0
    {
        None
    } else {
        Some(PathBuf::from(from(&p)))
    }
}
fn toggle(s: &mut Set, key: &str) {
    if !s.remove(key) {
        s.insert(key.into());
    }
}
impl Ui {
    pub unsafe fn info(&self, msg: &str) {
        MessageBoxW(
            self.h,
            wide(msg).as_ptr(),
            wide("PauseList").as_ptr(),
            MB_OK | MB_ICONINFORMATION,
        );
    }
    pub unsafe fn confirm(&self, msg: &str) -> bool {
        MessageBoxW(
            self.h,
            wide(msg).as_ptr(),
            wide("PauseList").as_ptr(),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
        ) == IDYES
    }
    pub unsafe fn hotkey(&mut self) {
        UnregisterHotKey(self.h, 22);
        if self.cfg.hotkey
            && RegisterHotKey(self.h, 22, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 0x50) == 0
        {
            self.cfg.hotkey = false;
            self.status = "Shortcut unavailable".into();
        }
    }
    pub unsafe fn fonts(&mut self) {
        if self.private_font.is_null() {
            let bytes = include_bytes!("../assets/CalSans.ttf");
            let mut n = 0;
            self.private_font =
                AddFontMemResourceEx(bytes.as_ptr() as _, bytes.len() as _, null_mut(), &mut n);
        }
        let t = &self.cfg.theme;
        for (attr, value) in [(20, 1u32), (35, t.bg), (36, t.text)] {
            windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(
                self.h,
                attr,
                &value as *const _ as _,
                4,
            );
        }
        for (i, size) in [t.size - 3, t.size, t.size + 10].into_iter().enumerate() {
            let old = self.font[i];
            self.font[i] = CreateFontW(
                -self.px(size),
                0,
                0,
                0,
                t.weight,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                wide(&t.font).as_ptr(),
            );
            if i == 1 {
                for e in self.edit.into_iter().chain([self.rename]) {
                    if !e.is_null() {
                        SendMessageW(e, WM_SETFONT, self.font[i] as _, 1);
                    }
                }
            }
            if !old.is_null() {
                DeleteObject(old);
            }
        }
    }
    pub unsafe fn profile(&mut self) {
        let p = self.cfg.profile().clone();
        self.trigger = p.trigger;
        self.chosen = p.targets;
        self.offset = [0, 0];
        self.only = false;
        for e in self.edit {
            SetWindowTextW(e, wide("").as_ptr());
        }
        for k in self
            .chosen
            .clone()
            .into_iter()
            .chain([self.trigger.clone()])
            .chain(p.extra)
        {
            self.add(basename(&k), &k);
        }
        self.sort();
        self.resize();
    }
    pub unsafe fn details(&mut self, k: &str) {
        let rule = &self.draft;
        let mut items = vec![
            "Show app details",
            if self.cfg.favorites.contains(k) {
                "Unpin favorite"
            } else {
                "Pin favorite"
            },
        ];
        if !self.draft.trigger.is_empty() && k != self.draft.trigger {
            items.push(if rule.extra.contains(k) {
                "Remove extra trigger"
            } else {
                "Add as extra trigger"
            });
            items.push(if rule.exclusions.contains(k) {
                "Remove exclusion"
            } else {
                "Exclude from closing"
            });
            if self.draft.targets.contains(k) {
                items.push(if rule.force.contains(k) {
                    "Use graceful close"
                } else {
                    "Enable force close..."
                });
            }
        }
        match menu(self.h,&items){
 1=>self.info(&format!("{}\n\n{}",self.name(k),k)),
 2=>{toggle(&mut self.cfg.favorites,k);self.sort();}
 3=>{self.draft.targets.remove(k);let r=&mut self.draft;r.force.remove(k);toggle(&mut r.extra,k);}
 4=>{toggle(&mut self.draft.exclusions,k);}
 5=>if self.draft.force.contains(k)||self.confirm(&format!("Force close {} without saving? All matching processes may be terminated. Unsaved changes can be lost.",self.name(k))){toggle(&mut self.draft.force,k);}
 _=>return
 }
        self.save();
    }
    unsafe fn options(&self) -> Vec<(&'static str, String)> {
        let c = &self.cfg;
        let t = &c.theme;
        let p = c.profile();
        let link = |i| {
            if self.links[i] {
                "Remove shortcut".into()
            } else {
                "Create shortcut".into()
            }
        };
        let color = |v: u32| format!("#{:02X}{:02X}{:02X}", v & 255, (v >> 8) & 255, v >> 16);
        match self.tab {
            1 => vec![
                ("Start menu & Windows Search", link(0)),
                ("Desktop", link(1)),
                ("Launch at Windows sign-in", link(2)),
                ("Start minimized", flag(c.minimize)),
                ("Close button sends to tray", flag(c.close_tray)),
                ("Remember window position", flag(c.remember)),
                ("Watch on launch", flag(c.autowatch)),
                ("Show app icons", flag(c.icons)),
                ("Show favorites first", flag(c.pins)),
                ("Session notifications", flag(c.notifications)),
                ("Watch shortcut     Ctrl + Alt + P", flag(c.hotkey)),
                (
                    "Hide tray icon   ·   Reopen by launching PauseList",
                    flag(c.hide_tray),
                ),
            ],
            2 => vec![
                ("Theme preset", t.name.clone()),
                ("Background", color(t.bg)),
                ("Text", color(t.text)),
                ("Accent", color(t.accent)),
                ("Selected rows", color(t.selected)),
                (
                    "Font, size & weight",
                    format!("{}   {} px   {}", t.font, t.size, t.weight),
                ),
                ("Import theme", "Open JSON".into()),
                ("Export theme", "Save JSON".into()),
                ("Reset appearance", "Crimson".into()),
            ],
            3 => vec![
                ("Rule", self.name(&p.trigger)),
                ("Import configuration", "Open JSON".into()),
                ("Export configuration", "Save JSON".into()),
                (
                    "Trigger match",
                    if p.and { "All  /  AND" } else { "Any  /  OR" }.into(),
                ),
                ("Extra triggers", format!("{}   /   Review", p.extra.len())),
                (
                    "Excluded apps",
                    format!("{}   /   Review", p.exclusions.len()),
                ),
                ("Force close", format!("{}   /   Review", p.force.len())),
            ],
            4 => vec![
                ("Test mode   /   Never close apps", flag(c.test)),
                ("Delay before closing", format!("{} s", c.before)),
                ("Delay before restoring", format!("{} s", c.after)),
                ("Process check interval", format!("{} ms", c.interval)),
                ("Crash recovery", flag(c.recovery)),
                ("Estimate closed working sets", flag(c.memory)),
                ("Activity logging", flag(c.logging)),
                ("Rotate log at 1 MB", flag(c.cleanup)),
                ("Portable mode", flag(PORTABLE.load(Relaxed))),
                ("Preview selected running apps", "Run preview".into()),
                ("Activity log", "Open".into()),
            ],
            _ => vec![
                (
                    "PauseList",
                    format!("Version {}   /   Rust", env!("CARGO_PKG_VERSION")),
                ),
                ("Settings folder", "Open".into()),
                ("Refresh installed apps", "Refresh".into()),
                ("Exit PauseList", "Restore and exit".into()),
                ("Get updates", "Open GitHub releases".into()),
            ],
        }
    }
    pub unsafe fn settings_draw(&self, d: HDC) {
        let t = &self.cfg.theme;
        self.brand(d);
        self.text(d, 201, 18, 190, "Settings", 1, self.muted());
        self.text(d, 432, 21, 350, "Preferences", 1, t.text);
        for (i, name) in TABS.iter().enumerate() {
            self.button(d, 22 + i as i32 * 154, 63, 145, name, self.tab == i + 1);
        }
        for (i, (name, value)) in self.options().iter().enumerate() {
            let y = 107 + i as i32 * 36;
            if self.over(22, y, 760, 36) {
                self.round(d, 22, y, 760, 35, 7, self.surface())
            } else {
                self.fill(d, 32, y + 35, 737, 1, self.surface())
            }
            self.text(d, 34, y + 5, 448, name, 1, t.text);
            if value == "On" || value == "Off" {
                let on = value == "On";
                self.round(
                    d,
                    721,
                    y + 7,
                    42,
                    22,
                    11,
                    if on {
                        t.accent
                    } else {
                        mix(t.bg, self.muted(), 40)
                    },
                );
                self.round(
                    d,
                    if on { 744 } else { 724 },
                    y + 10,
                    16,
                    16,
                    8,
                    if on { t.bg } else { self.muted() },
                );
            } else {
                self.text(d, 490, y + 5, 265, value, 1, self.muted());
                self.text(d, 760, y + 4, 18, "›", 1, t.accent);
            }
        }
        if self.tab == 2 {
            self.fill(d, 22, 465, 760, 54, t.selected);
            self.text(
                d,
                36,
                475,
                710,
                "Preview   /   Aa Bb Cc    0123456789",
                2,
                t.text,
            );
        }
        if self.tab == 5 {
            self.text(
                d,
                24,
                291,
                746,
                "Use the three dots beside an app to pin it or customize its rules.",
                1,
                t.text,
            );
            self.text(
                d,
                24,
                330,
                746,
                "MIT license    /    Cal Sans under SIL Open Font License",
                1,
                t.text,
            );
        }
        self.button(d, 22, 556, 110, "Back", true);
        self.text(d, 146, 561, 438, &self.status, 1, t.text);
        self.button(d, 596, 556, 186, "Emergency restore", false);
    }
    pub unsafe fn page(&mut self, tab: usize) {
        self.tab = tab;
        if tab == 1 {
            for i in 0..3 {
                self.links[i] = shell::link_path(i).is_some_and(|p| p.exists());
            }
        }
        self.update_layout();
    }
    pub unsafe fn settings_click(&mut self, x: i32, y: i32) {
        if (63..97).contains(&y) && x >= 22 && x < 792 {
            self.page(1 + (x - 22) as usize / 154);
            return;
        }
        if y >= 552 {
            if x < 138 {
                self.page(0)
            } else if x >= 595 {
                self.stop();
                self.status = "Monitoring stopped. Restore requested.".into();
            }
            return;
        }
        if y < 107 || x < 22 || x > 782 {
            return;
        }
        let i = ((y - 107) / 36) as usize;
        if self.watch && !matches!(self.tab, 1 | 2 | 5) && !(self.tab == 4 && i >= 9) {
            self.status = "Stop watching before changing rules".into();
            return;
        }
        self.status = "Saved".into();
        match self.tab {
            1 => match i {
                0..=2 => {
                    let com = windows::Win32::System::Com::CoInitializeEx(
                        None,
                        windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
                    );
                    let changed = shell::shortcut(i);
                    if com.is_ok() {
                        windows::Win32::System::Com::CoUninitialize();
                    }
                    if changed {
                        self.links[i] = !self.links[i];
                        self.status = "Shortcut updated".into()
                    } else {
                        self.status = "Shortcut unavailable or belongs to another app".into()
                    }
                }
                3 => self.cfg.minimize ^= true,
                4 => self.cfg.close_tray ^= true,
                5 => {
                    self.cfg.remember ^= true;
                    self.cfg.pos = None
                }
                6 => self.cfg.autowatch ^= true,
                7 => self.cfg.icons ^= true,
                8 => {
                    self.cfg.pins ^= true;
                    self.sort()
                }
                9 => self.cfg.notifications ^= true,
                10 => {
                    self.cfg.hotkey ^= true;
                    self.hotkey()
                }
                11 => {
                    self.cfg.hide_tray ^= true;
                    tray(self.h, false);
                    if self.cfg.hide_tray {
                        self.status = "Launch PauseList again to reopen. Alerts muted.".into();
                    }
                }
                _ => return,
            },
            2 => {
                let t = &mut self.cfg.theme;
                match i {
                    0 => {
                        let n = menu(self.h, &PRESETS);
                        if n > 0 {
                            let preset = Theme::preset(n - 1);
                            *t = Theme {
                                font: t.font.clone(),
                                size: t.size,
                                weight: t.weight,
                                ..preset
                            };
                        }
                    }
                    1..=4 => {
                        let mut colors = [0u32; 16];
                        let mut dlg = CHOOSECOLORW::default();
                        dlg.lStructSize = size_of::<CHOOSECOLORW>() as _;
                        dlg.hwndOwner = self.h;
                        dlg.lpCustColors = colors.as_mut_ptr();
                        dlg.Flags = CC_FULLOPEN | CC_RGBINIT;
                        let field = match i {
                            1 => &mut t.bg,
                            2 => &mut t.text,
                            3 => &mut t.accent,
                            _ => &mut t.selected,
                        };
                        dlg.rgbResult = *field;
                        if ChooseColorW(&mut dlg) != 0 {
                            *field = dlg.rgbResult;
                            t.name = "Custom".into();
                        }
                    }
                    5 => {
                        let mut f = LOGFONTW::default();
                        GetObjectW(
                            self.font[1],
                            size_of::<LOGFONTW>() as _,
                            &mut f as *mut _ as _,
                        );
                        let mut dlg = CHOOSEFONTW::default();
                        dlg.lStructSize = size_of::<CHOOSEFONTW>() as _;
                        dlg.hwndOwner = self.h;
                        dlg.lpLogFont = &mut f;
                        dlg.Flags = CF_SCREENFONTS | CF_INITTOLOGFONTSTRUCT | CF_NOVERTFONTS;
                        if ChooseFontW(&mut dlg) != 0 {
                            t.font = from(&f.lfFaceName);
                            t.size = (f.lfHeight.abs() as f32 / self.scale).round() as i32;
                            t.weight = f.lfWeight;
                            t.normalize();
                        }
                    }
                    6 => {
                        if let Some(path) = json_file(self.h, false) {
                            if let Some(mut v) = load::<Theme>(path) {
                                v.normalize();
                                *t = v
                            } else {
                                self.status = "Invalid theme".into()
                            }
                        }
                    }
                    7 => {
                        if let Some(path) = json_file(self.h, true) {
                            if !write_json(path, t) {
                                self.status = "Export failed".into()
                            }
                        }
                    }
                    8 => *t = Theme::default(),
                    _ => return,
                }
                self.fonts();
            }
            3 => {
                if self.editing {
                    self.info("Return to your rule and save or cancel it first.");
                    return;
                }
                match if i == 0 { 0 } else { i + 3 } {
                    0 => {
                        let labels: Vec<_> = self
                            .cfg
                            .profiles
                            .iter()
                            .map(|p| self.name(&p.trigger))
                            .collect();
                        let n = menu(
                            self.h,
                            &labels.iter().map(String::as_str).collect::<Vec<_>>(),
                        );
                        if n > 0 {
                            self.cfg.index = n - 1;
                        }
                    }
                    4 => {
                        if let Some(path) = json_file(self.h, false) {
                            if let Some(mut c) = load::<Config>(path) {
                                if c.normalize(true)&&self.confirm("Replace all rules and preferences? Only import trusted files. Automatic monitoring and force close will be disabled."){self.cfg=c;self.fonts();self.hotkey();}
                            } else {
                                self.status = "Invalid file".into()
                            }
                        }
                    }
                    5 => {
                        if let Some(path) = json_file(self.h, true) {
                            if !write_json(path, &self.cfg) {
                                self.status = "Export failed".into()
                            }
                        }
                    }
                    6 => self.cfg.profile_mut().and ^= true,
                    7..=9 => {
                        let p = self.cfg.profile();
                        let keys: Vec<_> = match i + 3 {
                            7 => &p.extra,
                            8 => &p.exclusions,
                            _ => &p.force,
                        }
                        .iter()
                        .cloned()
                        .collect();
                        if keys.is_empty() {
                            self.info("Use the three dots on an app row to add a rule.");
                            return;
                        }
                        let names: Vec<_> = keys
                            .iter()
                            .map(|k| format!("Remove {}", self.name(k)))
                            .collect();
                        let n = menu(
                            self.h,
                            &names.iter().map(String::as_str).collect::<Vec<_>>(),
                        );
                        if n == 0 {
                            return;
                        }
                        let p = self.cfg.profile_mut();
                        match i + 3 {
                            7 => &mut p.extra,
                            8 => &mut p.exclusions,
                            _ => &mut p.force,
                        }
                        .remove(&keys[n - 1]);
                    }
                    _ => return,
                }
                self.profile();
                self.page(3);
            }
            4 => match i {
                0 => self.cfg.test ^= true,
                1..=3 => {
                    let values = if i == 3 {
                        &[500, 1000, 1500, 3000, 5000, 10000, 30000][..]
                    } else {
                        &[0, 1, 2, 5, 10, 15, 30, 60, 120, 300][..]
                    };
                    let labels: Vec<_> = values
                        .iter()
                        .map(|v| format!("{v} {}", if i == 3 { "ms" } else { "seconds" }))
                        .collect();
                    let n = menu(
                        self.h,
                        &labels.iter().map(String::as_str).collect::<Vec<_>>(),
                    );
                    if n > 0 {
                        *match i {
                            1 => &mut self.cfg.before,
                            2 => &mut self.cfg.after,
                            _ => &mut self.cfg.interval,
                        } = values[n - 1];
                    }
                }
                4 => self.cfg.recovery ^= true,
                5 => self.cfg.memory ^= true,
                6 => self.cfg.logging ^= true,
                7 => self.cfg.cleanup ^= true,
                8 => {
                    if !self.engine.pending.is_empty() || !set_portable(&self.cfg) {
                        self.status = "Cannot switch storage location".into()
                    }
                }
                9 => {
                    self.refresh();
                    let names: Vec<_> = preview(&self.live, self.cfg.profile())
                        .iter()
                        .map(|k| self.name(k))
                        .collect();
                    self.info(&format!(
                        "Would request closure of {} apps if the trigger matched\n\n{}",
                        names.len(),
                        names.join("\n")
                    ));
                }
                10 => {
                    let path = data("Activity.log");
                    let _ = fs::OpenOptions::new().create(true).append(true).open(&path);
                    ShellExecuteW(
                        self.h,
                        null(),
                        wide(&path.to_string_lossy()).as_ptr(),
                        null(),
                        null(),
                        SW_SHOW,
                    );
                }
                _ => return,
            },
            _ => match i {
                1 => {
                    ShellExecuteW(
                        self.h,
                        null(),
                        wide(&root().to_string_lossy()).as_ptr(),
                        null(),
                        null(),
                        SW_SHOW,
                    );
                }
                2 => {
                    self.release();
                    self.discover();
                    self.status = "Refreshing apps".into();
                }
                3 => {
                    PostMessageW(self.h, WM_APP + 9, 0, 0);
                }
                4 => {
                    ShellExecuteW(
                        self.h,
                        null(),
                        wide("https://github.com/erebusperhaps/PauseList/releases/latest").as_ptr(),
                        null(),
                        null(),
                        SW_SHOW,
                    );
                }
                _ => return,
            },
        }
        self.save();
    }
}

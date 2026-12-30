use super::*;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
pub static PORTABLE: AtomicBool = AtomicBool::new(false);
pub static LOG: AtomicBool = AtomicBool::new(true);
pub fn local() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("PauseList")
}
pub fn portable_dir() -> PathBuf {
    std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("PauseListData")
}
pub fn root() -> PathBuf {
    if PORTABLE.load(Relaxed) {
        portable_dir()
    } else {
        local()
    }
}
pub fn write_json(path: PathBuf, v: &impl Serialize) -> bool {
    let Ok(bytes) = serde_json::to_vec_pretty(v) else {
        return false;
    };
    let tmp = path.with_extension("json.tmp");
    if fs::write(&tmp, bytes).is_err() {
        return false;
    }
    unsafe {
        windows_sys::Win32::Storage::FileSystem::MoveFileExW(
            wide(&tmp.to_string_lossy()).as_ptr(),
            wide(&path.to_string_lossy()).as_ptr(),
            9,
        ) != 0
    }
}
pub fn load<T: serde::de::DeserializeOwned>(path: PathBuf) -> Option<T> {
    if fs::metadata(&path).ok()?.len() > 4194304 {
        return None;
    }
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Profile {
    pub enabled: bool,
    pub name: String,
    pub trigger: String,
    pub targets: Set,
    pub extra: Set,
    pub and: bool,
    pub exclusions: Set,
    pub force: Set,
}
impl Profile {
    pub fn ready(&self) -> bool {
        self.enabled && !self.trigger.is_empty() && !self.allowed().is_empty()
    }
    pub fn matches(&self, p: &Processes) -> bool {
        if self.and {
            p.triggered(&self.trigger) && self.extra.iter().all(|k| p.triggered(k))
        } else {
            p.triggered(&self.trigger) || self.extra.iter().any(|k| p.triggered(k))
        }
    }
    pub fn triggers(&self) -> Set {
        let mut s = self.extra.clone();
        s.insert(self.trigger.clone());
        s
    }
    pub fn allowed(&self) -> Set {
        self.targets
            .difference(&self.exclusions)
            .filter(|k| valid(k) && **k != self.trigger && !self.extra.contains(*k))
            .cloned()
            .collect()
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub name: String,
    pub bg: u32,
    pub text: u32,
    pub accent: u32,
    pub selected: u32,
    pub font: String,
    pub size: i32,
    pub weight: i32,
}
impl Default for Theme {
    fn default() -> Self {
        Self::preset(0)
    }
}
pub const PRESETS: [&str; 6] = [
    "Crimson",
    "Midnight",
    "OLED Black",
    "Nord",
    "Light",
    "System",
];
impl Theme {
    pub fn preset(i: usize) -> Self {
        let [bg, text, accent, selected] = match i {
            1 => [0x211711, 0xffede5, 0xffb58d, 0x52331f],
            2 => [0, 0xffffff, 0xffffff, 0x303030],
            3 => [0x40342e, 0xf4efec, 0xd0c088, 0x604c40],
            4 => [0xfffcfa, 0x392517, 0xb24b06, 0xffe9da],
            5 => unsafe {
                [
                    GetSysColor(COLOR_WINDOW),
                    GetSysColor(COLOR_WINDOWTEXT),
                    GetSysColor(COLOR_HIGHLIGHT),
                    mix(GetSysColor(COLOR_WINDOW), GetSysColor(COLOR_HIGHLIGHT), 22),
                ]
            },
            _ => [0, 0x5050ff, 0x5050ff, 0x0e0e31],
        };
        Self {
            name: PRESETS[i].into(),
            bg,
            text,
            accent,
            selected,
            font: "Cal Sans".into(),
            size: 16,
            weight: 700,
        }
    }
    pub fn normalize(&mut self) {
        self.size = self.size.clamp(12, 19);
        self.weight = self.weight.clamp(100, 900);
        self.font = self.font.chars().take(31).collect();
        for c in [
            &mut self.text,
            &mut self.bg,
            &mut self.selected,
            &mut self.accent,
        ] {
            *c &= 0xffffff;
        }
    }
}
pub fn mix(a: u32, b: u32, p: u32) -> u32 {
    [0, 8, 16]
        .into_iter()
        .map(|i| ((((a >> i) & 255) * (100 - p) + ((b >> i) & 255) * p) / 100) << i)
        .sum()
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub rule_format: bool,
    pub theme: Theme,
    pub profiles: Vec<Profile>,
    pub index: usize,
    pub favorites: Set,
    pub icons: bool,
    pub pins: bool,
    pub notifications: bool,
    pub memory: bool,
    pub recovery: bool,
    pub logging: bool,
    pub cleanup: bool,
    pub interval: u32,
    pub before: u32,
    pub after: u32,
    pub hotkey: bool,
    pub minimize: bool,
    pub close_tray: bool,
    pub hide_tray: bool,
    pub remember: bool,
    pub pos: Option<(i32, i32)>,
    pub autowatch: bool,
    pub test: bool,
    pub manual: Set,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            rule_format: false,
            theme: Theme::default(),
            profiles: vec![Profile {
                name: "Default".into(),
                ..Default::default()
            }],
            index: 0,
            favorites: Set::new(),
            icons: false,
            pins: true,
            notifications: false,
            memory: false,
            recovery: true,
            logging: true,
            cleanup: true,
            interval: 1500,
            before: 0,
            after: 0,
            hotkey: false,
            minimize: false,
            close_tray: false,
            hide_tray: false,
            remember: false,
            pos: None,
            autowatch: false,
            test: false,
            manual: Set::new(),
        }
    }
}
impl Config {
    pub fn profile(&self) -> &Profile {
        &self.profiles[self.index]
    }
    pub fn profile_mut(&mut self) -> &mut Profile {
        &mut self.profiles[self.index]
    }
    pub fn normalize(&mut self, import: bool) -> bool {
        if self.profiles.is_empty() || self.index >= self.profiles.len() {
            return false;
        }
        if !self.rule_format {
            self.profiles[self.index].enabled = true;
            self.rule_format = true;
        }
        for p in &mut self.profiles {
            if !p.trigger.is_empty() && !valid(&p.trigger) && !name_only(&p.trigger) {
                return false;
            }
            for group in [
                &mut p.targets,
                &mut p.extra,
                &mut p.exclusions,
                &mut p.force,
            ] {
                group.retain(|k| !identity::broker(k) && (valid(k) || name_only(k)));
            }
            p.extra.remove(&p.trigger);
            p.targets.remove(&p.trigger);
            p.targets.retain(|k| !p.extra.contains(k));
            if import {
                p.force.clear();
            }
        }
        if import {
            self.hotkey = false;
            self.minimize = false;
            self.close_tray = false;
            self.hide_tray = false;
            self.autowatch = false;
            self.pos = None;
        }
        self.manual.retain(|k| valid(k));
        self.theme.normalize();
        self.interval = self.interval.clamp(500, 60000);
        self.before = self.before.min(300);
        self.after = self.after.min(300);
        true
    }
    pub fn init() -> Self {
        PORTABLE.store(portable_dir().join("portable.flag").exists(), Relaxed);
        let _ = fs::create_dir_all(root());
        let mut cfg = load::<Self>(data("settings.json"))
            .filter(|c| !c.profiles.is_empty())
            .unwrap_or_default();
        if !cfg.normalize(false) {
            cfg = Self::default()
        }
        if !data("settings.json").exists() {
            let old = fs::read_to_string(data("selection.txt")).unwrap_or_default();
            let mut lines = old.lines();
            if let Some(t) = lines.next().filter(|k| valid(k)) {
                cfg.profile_mut().trigger = t.into();
                cfg.profile_mut().targets = lines
                    .filter(|k| valid(k) && *k != t)
                    .map(String::from)
                    .collect();
            }
        }
        if cfg.theme.name == "System" {
            let t = Theme::preset(5);
            cfg.theme = Theme {
                font: cfg.theme.font,
                size: cfg.theme.size,
                weight: cfg.theme.weight,
                ..t
            };
        }
        LOG.store(cfg.logging, Relaxed);
        cfg
    }
}
pub fn set_portable(cfg: &Config) -> bool {
    let next = !PORTABLE.load(Relaxed);
    let dir = if next { portable_dir() } else { local() };
    let flag = portable_dir().join("portable.flag");
    if fs::create_dir_all(&dir).is_err()
        || dir.join("pending.json").exists()
        || !write_json(dir.join("settings.json"), cfg)
    {
        return false;
    }
    if (if next {
        fs::write(flag, b"PauseList")
    } else {
        fs::remove_file(flag)
    })
    .is_err()
    {
        return false;
    }
    PORTABLE.store(next, Relaxed);
    true
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_are_passive() {
        let mut c = Config::default();
        c.autowatch = true;
        c.minimize = true;
        c.hotkey = true;
        c.profile_mut().force.insert(r"C:\Apps\a.exe".into());
        let mut v: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert!(v.normalize(true));
        assert!(!v.autowatch && !v.minimize && !v.hotkey && v.profile().force.is_empty());
    }
    #[test]
    fn lean_defaults() {
        let c = Config::default();
        assert!(!c.icons && !c.memory && !c.notifications && !c.autowatch && !c.hotkey);
        assert!(c.profile().force.is_empty());
    }
    #[test]
    fn theme_roundtrip() {
        for i in 0..PRESETS.len() {
            let t = Theme::preset(i);
            let v: Theme = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
            assert_eq!(v.name, t.name);
            assert_eq!(v.text, t.text);
        }
    }
}

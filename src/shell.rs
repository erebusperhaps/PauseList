use std::{path::PathBuf, ptr::null_mut};
use windows::{
    core::{Interface, PCWSTR, PWSTR},
    Win32::{
        Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_Link_TargetParsingPath},
        System::Com::*,
        UI::Shell::*,
    },
};
unsafe fn take(p: windows::core::Result<PWSTR>) -> String {
    if let Ok(p) = p {
        if !p.is_null() {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0.cast()));
            return s;
        }
    }
    String::new()
}
pub fn catalog() -> String {
    unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            return String::new();
        }
        let mut items = String::new();
        if let Ok(folder) =
            SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)
        {
            if let Ok(en) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) {
                loop {
                    let mut slot = [None];
                    if en.Next(&mut slot, None).is_err() {
                        break;
                    }
                    let Some(item) = slot[0].take() else { break };
                    let name = take(item.GetDisplayName(SIGDN_NORMALDISPLAY));
                    if let Ok(j) = item.cast::<IShellItem2>() {
                        let mut p = take(j.GetString(&PKEY_Link_TargetParsingPath));
                        let id = take(j.GetString(&PKEY_AppUserModel_ID));
                        if super::packaged(&id) {
                            p = id
                        }
                        if !super::valid(&p) {
                            p = take(item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING));
                        }
                        if super::valid(&p) && !name.is_empty() {
                            items.push_str(&format!("{name}\t{p}\n"));
                        }
                    }
                }
            }
        }
        CoUninitialize();
        registry(&mut items);
        // Riot registers its launcher with Windows. Read the game installation separately.
        if let Some(dir) = std::env::var_os("ProgramData") {
            let manifest = PathBuf::from(dir)
                .join("Riot Games/Metadata/valorant.live/valorant.live.product_settings.yaml");
            if let Ok(s) = std::fs::read_to_string(manifest) {
                if let Some(line) = s
                    .lines()
                    .find_map(|l| l.trim().strip_prefix("product_install_full_path:"))
                {
                    let exe = PathBuf::from(line.trim().trim_matches('"').replace("/", "\\"))
                        .join(r"ShooterGame\Binaries\Win64\VALORANT-Win64-Shipping.exe");
                    if exe.is_file() {
                        items.insert_str(0, &format!("VALORANT\t{}\n", exe.display()));
                    }
                }
            }
        }
        items
    }
}
unsafe fn registry(items: &mut String) {
    use windows_sys::Win32::System::Registry::*;
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
            for category in ["Uninstall", "App Paths"] {
                let mut k = null_mut();
                let path = format!(r"Software\Microsoft\Windows\CurrentVersion\{category}");
                if RegOpenKeyExW(
                    root,
                    super::wide(&path).as_ptr(),
                    0,
                    KEY_READ | view,
                    &mut k,
                ) != 0
                {
                    continue;
                }
                let mut key = [0; 512];
                let mut index = 0;
                while RegEnumKeyW(k, index, key.as_mut_ptr(), 512) == 0 {
                    index += 1;
                    let get = |name: &str| {
                        let mut v = [0u16; 4096];
                        let mut n = 8192;
                        if RegGetValueW(
                            k,
                            key.as_ptr(),
                            super::wide(name).as_ptr(),
                            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
                            std::ptr::null_mut(),
                            v.as_mut_ptr().cast(),
                            &mut n,
                        ) == 0
                        {
                            super::from(&v)
                        } else {
                            String::new()
                        }
                    };
                    let uninstall = category == "Uninstall";
                    let raw = get(if uninstall { "DisplayIcon" } else { "" });
                    let p = raw
                        .rsplit_once(',')
                        .filter(|(_, s)| s.trim().parse::<i32>().is_ok())
                        .map_or(raw.as_str(), |(p, _)| p)
                        .trim_matches('"');
                    if super::valid(p) && std::path::Path::new(p).is_file() {
                        let name = if uninstall {
                            get("DisplayName")
                        } else {
                            super::fallback_name(p)
                        };
                        if !name.is_empty() {
                            items.push_str(&format!("{name}\t{p}\n"));
                        }
                    }
                }
                RegCloseKey(k);
            }
        }
    }
}
pub unsafe fn link_path(n: usize) -> Option<PathBuf> {
    let p = take(SHGetKnownFolderPath(
        [&FOLDERID_Programs, &FOLDERID_Desktop, &FOLDERID_Startup][n],
        KF_FLAG_DEFAULT,
        None,
    ));
    if p.is_empty() {
        None
    } else {
        Some(PathBuf::from(p).join("PauseList.lnk"))
    }
}
pub unsafe fn shortcut(n: usize) -> bool {
    let Some(p) = link_path(n) else { return false };
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let result = (|| -> windows::core::Result<bool> {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file: IPersistFile = link.cast()?;
        let dest = super::wide(&p.to_string_lossy());
        if p.exists() {
            file.Load(PCWSTR(dest.as_ptr()), STGM_READ)?;
            let mut target = [0; 4096];
            link.GetPath(&mut target, std::ptr::null_mut(), 0)?;
            if !super::from(&target).eq_ignore_ascii_case(&exe.to_string_lossy()) {
                return Ok(false);
            }
            return Ok(std::fs::remove_file(&p).is_ok());
        }
        link.SetPath(PCWSTR(super::wide(&exe.to_string_lossy()).as_ptr()))?;
        file.Save(PCWSTR(dest.as_ptr()), true)?;
        Ok(true)
    })();
    result.unwrap_or(false)
}

// Ask the interactive desktop to launch the app so it owns the new process.
// Only fall back to direct creation if we never dispatched a launch request.
pub fn desktop_launch(path: &str, directory: &str) -> Option<bool> {
    use windows::Win32::System::Variant::VARIANT;
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
        let result = (|| -> windows::core::Result<bool> {
            let windows: IShellWindows =
                CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
            let empty = VARIANT::default();
            let desktop = windows.FindWindowSW(
                &VARIANT::from(0i32),
                &empty,
                SWC_DESKTOP,
                &mut 0,
                SWFO_NEEDDISPATCH,
            )?;
            let browser: IShellBrowser = desktop
                .cast::<IServiceProvider>()?
                .QueryService(&SID_STopLevelBrowser)?;
            let folder: IShellFolderViewDual = browser
                .QueryActiveShellView()?
                .GetItemObject::<IDispatch>(SVGIO_BACKGROUND)?
                .cast()?;
            let shell: IShellDispatch2 = folder.Application()?.cast()?;
            Ok(shell
                .ShellExecute(
                    &path.into(),
                    &empty,
                    &VARIANT::from(directory),
                    &VARIANT::from("open"),
                    &VARIANT::from(1i32),
                )
                .is_ok())
        })();
        CoUninitialize();
        result.ok()
    }
}

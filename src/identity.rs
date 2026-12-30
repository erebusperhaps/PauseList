use super::*;
use quick_xml::{events::Event, Reader};
use std::cell::RefCell;
use std::collections::HashMap;
use windows_sys::Win32::Storage::Packaging::Appx::*;

pub fn broker(k: &str) -> bool {
    k.split_once('!')
        .is_some_and(|(_, id)| id.to_ascii_lowercase().starts_with("runtimebroker"))
}
fn executable(xml: &str, id: &str) -> Option<String> {
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event().ok()? {
            Event::Start(e) | Event::Empty(e) if e.local_name().as_ref() == b"Application" => {
                let mut found = false;
                let mut exe = None;
                for a in e.attributes().flatten() {
                    let value = a.unescape_value().ok()?;
                    match a.key.as_ref() {
                        b"Id" => found = value.eq_ignore_ascii_case(id),
                        b"Executable" => exe = Some(value.replace("/", "\\")),
                        _ => {}
                    }
                }
                if found {
                    return exe.filter(|s| s.to_lowercase().ends_with(".exe"));
                }
            }
            Event::Eof => return None,
            _ => {}
        }
    }
}
thread_local! {static CACHE: RefCell<HashMap<(String,String),Option<String>>> = RefCell::new(HashMap::new());}
pub unsafe fn primary(h: HANDLE, key: &str, path: &str) -> bool {
    if broker(key) || basename(path).eq_ignore_ascii_case("RuntimeBroker.exe") {
        return false;
    }
    let Some((_, id)) = key.split_once('!') else {
        return false;
    };
    let mut package = [0u16; 256];
    let mut n = 256;
    if GetPackageFullName(h, &mut n, package.as_mut_ptr()) != 0 {
        return true;
    }
    let cache_key = (from(&package), id.to_string());
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.len() > 256 {
            cache.clear();
        }
        let expected = cache.entry(cache_key).or_insert_with(|| {
            let mut dir = [0u16; 4096];
            let mut len = 4096;
            if GetPackagePathByFullName(package.as_ptr(), &mut len, dir.as_mut_ptr()) != 0 {
                return None;
            }
            let manifest = PathBuf::from(from(&dir)).join("AppxManifest.xml");
            let xml = fs::read_to_string(manifest).ok()?;
            executable(&xml, id)
        });
        expected
            .as_ref()
            .is_none_or(|exe| basename(path).eq_ignore_ascii_case(basename(exe)))
    })
}
#[test]
fn resolves_main_exe() {
    let xml = r#"<Applications><Application Id="App" Executable="app/ChatGPT.exe"/><Application Id="Helper" Executable="bin/helper.exe"/></Applications>"#;
    assert_eq!(executable(xml, "App").as_deref(), Some(r"app\ChatGPT.exe"));
    assert!(broker("Example!runtimebroker123"));
}

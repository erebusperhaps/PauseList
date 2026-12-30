use super::*;
#[test]
#[ignore = "Requires disposable windows and an isolated LOCALAPPDATA. See README."]
fn isolated_tray_scenario() {
    use std::{process::Command, thread::sleep, time::Duration};
    let dir = std::env::current_dir()
        .unwrap()
        .join("target/tray-test")
        .canonicalize()
        .unwrap();
    let key = |s: &str| {
        dir.join(format!("{s}22.exe"))
            .display()
            .to_string()
            .trim_start_matches(r"\\?\")
            .to_string()
    };
    let mut c = Config::default();
    let r = c.profile_mut();
    r.trigger = key("Trigger");
    r.targets = ["Hidden", "Visible", "Tray", "NoWindow", "Absent"]
        .map(key)
        .into();
    assert_eq!(
        PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap())
            .canonicalize()
            .unwrap(),
        dir
    );
    fs::create_dir_all(data("")).unwrap();
    let mut kids = ["Trigger", "Hidden", "Visible", "Tray", "NoWindow"]
        .map(|n| Command::new(key(n)).spawn().unwrap());
    sleep(Duration::from_secs(2));
    let mut engine = Engine::default();
    engine.tick(&c, false);
    sleep(Duration::from_secs(1));
    engine.start = Some(Instant::now() - Duration::from_secs(16));
    engine.tick(&c, false);
    println!("Normal close: {}", engine.note);
    assert_eq!(engine.pending, Set::from([key("Hidden"), key("Visible")]));
    assert_eq!(engine.remaining, Set::from([key("Tray"), key("NoWindow")]));
    assert!(kids[3].try_wait().unwrap().is_none() && kids[4].try_wait().unwrap().is_none());
    engine.retry_once(&c, &Set::from([key("Tray")]));
    sleep(Duration::from_millis(800));
    engine.tick(&c, false);
    println!("After one-time retry: {}", engine.note);
    assert!(c.profile().force.is_empty());
    assert_eq!(engine.remaining, Set::from([key("NoWindow")]));
    assert_eq!(
        engine.pending,
        Set::from([key("Hidden"), key("Visible"), key("Tray")])
    );
    kids[0].kill().unwrap();
    kids[0].wait().unwrap();
    engine.tick(&c, false);
    sleep(Duration::from_secs(1));
    let p = Processes::scan(Some(&c.profile().targets)).unwrap();
    for i in 1..4 {
        let k = key(["", "Hidden", "Visible", "Tray"][i]);
        assert!(p.live(&k));
        assert!(!p.ids[&k].contains(&kids[i].id()));
    }
    assert_eq!(p.ids[&key("NoWindow")], vec![kids[4].id()]);
    assert!(!p.live(&key("Absent")));
    assert!(engine.pending.is_empty());
}

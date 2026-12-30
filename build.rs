use std::{env, fs, path::PathBuf, process::Command};
// A pair of forward-leaning pause bars, cut from a rounded vermilion tile.
fn pixel(x: f64, y: f64) -> [u8; 4] {
    let a = ((x - 0.5).abs() - 0.255).max(0.);
    let b = ((y - 0.5).abs() - 0.255).max(0.);
    if a * a + b * b > 0.224 * 0.224 {
        return [0; 4];
    }
    let u = x + (y - 0.5) * 0.255;
    let in_bar = |cx: f64| {
        let a = ((u - cx).abs() - 0.043).max(0.);
        let b = ((y - 0.5).abs() - 0.208).max(0.);
        a * a + b * b < 0.029 * 0.029
    };
    if in_bar(0.378) || in_bar(0.622) {
        [19, 13, 13, 255]
    } else {
        [(94. - 40. * y) as u8, (100. - 56. * y) as u8, 255, 255]
    }
}
fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let sizes = [16usize, 20, 24, 32, 40, 48, 64, 128, 256];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut bytes = Vec::new();
    for n in sizes {
        let mut bmp = Vec::new();
        for i in [40, n as u32, 2 * n as u32, 0x200001, 0, 0, 0, 0, 0, 0] {
            bmp.extend(i.to_le_bytes());
        }
        for y in (0..n).rev() {
            for x in 0..n {
                let mut rgba = [0u32; 4];
                for i in 0..4 {
                    for j in 0..4 {
                        let f = |v: usize, k: usize| (v as f64 + (k as f64 + 0.5) / 4.) / n as f64;
                        let p = pixel(f(x, i), f(y, j));
                        for c in 0..4 {
                            rgba[c] += p[c] as u32;
                        }
                    }
                }
                let count = (rgba[3] / 255).max(1);
                bmp.extend([
                    (rgba[0] / count) as u8,
                    (rgba[1] / count) as u8,
                    (rgba[2] / count) as u8,
                    (rgba[3] / 16) as u8,
                ]);
            }
        }
        bmp.resize(bmp.len() + n * n.div_ceil(32) * 4, 0);
        ico.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((bmp.len() as u32).to_le_bytes());
        ico.extend(((6 + sizes.len() * 16 + bytes.len()) as u32).to_le_bytes());
        bytes.extend(bmp);
    }
    ico.extend(bytes);
    fs::write(out.join("pauselist.ico"), ico).unwrap();
    fs::write(out.join("app.rc"), "1 ICON pauselist.ico\n").unwrap();
    let root = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap()).join("Windows Kits/10/bin");
    let rc = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("x64/rc.exe"))
        .filter(|p| p.exists())
        .max()
        .unwrap_or("rc.exe".into());
    assert!(Command::new(rc)
        .current_dir(&out)
        .args(["/nologo", "app.rc"])
        .status()
        .unwrap()
        .success());
    println!("cargo:rustc-link-arg={}", out.join("app.res").display());
    println!("cargo:rerun-if-changed=build.rs");
}

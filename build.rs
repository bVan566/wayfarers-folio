use std::collections::HashMap;
use std::path::{Path, PathBuf};

// The emblem's pixels, shared with the tray and window icons.
include!("src/emblem.rs");

fn main() {
    // The engine's shared Slint components are imported as "@engine/...".
    let ui = PathBuf::from(std::env::var("DEP_TINKERCANVAS_ENGINE_UI").expect("engine UI path"));
    let config = slint_build::CompilerConfiguration::new().with_library_paths(HashMap::from([("engine".into(), ui)]));
    slint_build::compile_with_config("ui/folio.slint", config).expect("Slint UI failed to compile");

    // The engine's manifest declares Windows 10/11 compatibility (required for
    // layered child windows) and per-monitor DPI awareness.
    let manifest = std::env::var("DEP_TINKERCANVAS_ENGINE_MANIFEST").expect("engine manifest path");
    println!("cargo:rerun-if-changed={manifest}");
    println!("cargo:rerun-if-changed=src/emblem.rs");
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{manifest}");

    // The Folio gets its emblem as the program file's icon, for
    // Explorer, shortcuts and the taskbar. Needs the Windows SDK's resource compiler.
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    match resource_compiler() {
        Some(rc) => {
            std::fs::write(out.join("folio.ico"), ico(&[16, 20, 24, 32, 40, 48, 64, 256])).unwrap();
            std::fs::write(out.join("folio.rc"), "1 ICON \"folio.ico\"\n").unwrap();
            let ok = std::process::Command::new(rc)
                .current_dir(&out)
                .args(["/nologo", "/fo", "folio.res", "folio.rc"])
                .status()
                .is_ok_and(|s| s.success());
            if ok {
                println!("cargo:rustc-link-arg-bin=wayfarers-folio={}", out.join("folio.res").display());
            } else {
                println!("cargo:warning=resource compiler failed; the program file has no icon");
            }
        }
        None => println!("cargo:warning=Windows SDK resource compiler not found; the program file has no icon"),
    }
}

/// The newest x64 rc.exe in the Windows 10/11 SDK.
fn resource_compiler() -> Option<PathBuf> {
    let bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut versions: Vec<_> = std::fs::read_dir(bin).ok()?.flatten().map(|e| e.path()).collect();
    versions.sort();
    versions.into_iter().rev().map(|v| v.join(r"x64\rc.exe")).find(|rc| rc.exists())
}

/// An .ico with one 32-bit image per size.
fn ico(sizes: &[u32]) -> Vec<u8> {
    let images: Vec<Vec<u8>> = sizes.iter().map(|&s| bitmap(s)).collect();
    let mut file = Vec::new();
    file.extend([0u16, 1, sizes.len() as u16].iter().flat_map(|v| v.to_le_bytes()));
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (s, image) in sizes.iter().zip(&images) {
        let side = if *s >= 256 { 0 } else { *s as u8 };
        file.extend([side, side, 0, 0]);
        file.extend(1u16.to_le_bytes());
        file.extend(32u16.to_le_bytes());
        file.extend((image.len() as u32).to_le_bytes());
        file.extend(offset.to_le_bytes());
        offset += image.len() as u32;
    }
    images.iter().for_each(|i| file.extend(i));
    file
}

/// A bottom-up BGRA bitmap with straight alpha and an empty AND mask.
fn bitmap(size: u32) -> Vec<u8> {
    let pixels = emblem(size);
    let mut b = Vec::new();
    for v in [40u32, size, size * 2] {
        b.extend(v.to_le_bytes());
    }
    b.extend(1u16.to_le_bytes());
    b.extend(32u16.to_le_bytes());
    b.extend([0u8; 24]);
    for row in pixels.chunks(size as usize).rev() {
        for p in row {
            let [a, r, g, bl] = p.to_be_bytes();
            let straight = |c: u8| if a == 0 { 0 } else { (c as u32 * 255 / a as u32).min(255) as u8 };
            b.extend([straight(bl), straight(g), straight(r), a]);
        }
    }
    let mask_row = (size.div_ceil(32) * 4) as usize;
    b.extend(vec![0u8; mask_row * size as usize]);
    b
}

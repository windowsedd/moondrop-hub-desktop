#[cfg(windows)]
fn main() {
    use std::env;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/moondrop.ico");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let ico_path = manifest_dir.join("assets").join("moondrop.ico");
    if !ico_path.exists() {
        println!(
            "cargo:warning=assets/moondrop.ico missing; skipping Windows icon resource embedding"
        );
        return;
    }

    let Some(rc_exe) = find_rc_exe() else {
        println!("cargo:warning=Windows SDK rc.exe not found; skipping icon resource embedding");
        return;
    };

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let rc_path = out_dir.join("moondrop.rc");
    let res_path = out_dir.join("moondrop.res");

    // Resource ID 1 is loaded automatically by gpui_platform_windows::platform::load_icon()
    // for window titlebar, taskbar, Alt+Tab, and Windows File Explorer exe icon.
    let ico_escaped = ico_path.to_string_lossy().replace('\\', "\\\\");
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let version_commas = version.replace('.', ",");
    let rc_content = format!(
        r#"1 ICON "{ico_escaped}"

1 VERSIONINFO
FILEVERSION {version_commas},0
PRODUCTVERSION {version_commas},0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "MOONDROP Hub Desktop\0"
      VALUE "FileDescription", "MOONDROP Hub Desktop\0"
      VALUE "FileVersion", "{version}.0\0"
      VALUE "InternalName", "moondrop-hub.exe\0"
      VALUE "OriginalFilename", "moondrop-hub.exe\0"
      VALUE "ProductName", "MOONDROP Hub Desktop\0"
      VALUE "ProductVersion", "{version}\0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0409, 1200
  END
END
"#
    );

    fs::write(&rc_path, rc_content).expect("write moondrop.rc");

    let status = Command::new(&rc_exe)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_path)
        .arg(&rc_path)
        .status()
        .expect("failed to execute rc.exe");

    if !status.success() {
        panic!("rc.exe failed to compile Windows icon resource ({status})");
    }

    println!(
        "cargo:rustc-link-arg-bin=moondrop-hub={}",
        res_path.display()
    );

    fn find_rc_exe() -> Option<PathBuf> {
        if Command::new("rc.exe").arg("/?").output().is_ok() {
            return Some(PathBuf::from("rc.exe"));
        }

        let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
        let entries = fs::read_dir(kits_bin).ok()?;
        let mut versions: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|entry| entry.path()))
            .filter(|p| p.is_dir())
            .collect();
        versions.sort();
        versions.reverse();

        for ver in versions {
            let candidate = ver.join("x64").join("rc.exe");
            if candidate.exists() {
                return Some(candidate);
            }
        }
        None
    }
}

#[cfg(not(windows))]
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
}

fn main() {
    println!("cargo:rerun-if-changed=packaging/windows/strim.rc");
    println!("cargo:rerun-if-changed=assets/brand/strim-app-icon.ico");

    #[cfg(target_os = "windows")]
    compile_windows_resources();
}

#[cfg(target_os = "windows")]
fn compile_windows_resources() {
    use std::path::PathBuf;
    use std::process::Command;

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR not set"));
    let res_path = out_dir.join("strim.res");

    let rc_exe = find_windows_rc().expect(
        "Could not locate Windows SDK rc.exe to embed Strim icon into Strim.exe",
    );

    let status = Command::new(&rc_exe)
        .args(["/nologo", "/I", ".", "/fo"])
        .arg(&res_path)
        .arg("packaging/windows/strim.rc")
        .status()
        .expect("Failed to execute rc.exe");

    assert!(
        status.success(),
        "rc.exe failed with exit code {:?}",
        status.code()
    );

    println!("cargo:rustc-link-arg-bins={}", res_path.display());
}

#[cfg(target_os = "windows")]
fn find_windows_rc() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    use std::process::Command;

    if Command::new("rc.exe").arg("/?").output().is_ok() {
        return Some(PathBuf::from("rc.exe"));
    }

    let kits_bin = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let entries = std::fs::read_dir(&kits_bin).ok()?;
    let mut versions: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    versions.sort();
    versions.reverse();

    for ver_dir in versions {
        let candidate = ver_dir.join("x64").join("rc.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    None
}

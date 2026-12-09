use std::env;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    #[cfg(target_os = "linux")]
    ensure_xkbcommon_x11_link_workaround();
}

#[cfg(target_os = "linux")]
fn ensure_xkbcommon_x11_link_workaround() {
    use std::fs;
    use std::os::unix::fs::symlink;

    // gpui 0.2.2 enables xkbcommon/x11 unconditionally even when only the
    // wayland feature is requested; --as-needed drops the unreferenced DT_NEEDED
    // entry while the symlink satisfies the linker when only .so.0 is shipped.
    println!("cargo:rustc-link-arg=-Wl,--as-needed");

    let search_dirs = [
        "/usr/lib64",
        "/usr/lib/x86_64-linux-gnu",
        "/usr/lib/aarch64-linux-gnu",
        "/usr/lib",
    ];

    if search_dirs
        .iter()
        .any(|dir| Path::new(dir).join("libxkbcommon-x11.so").exists())
    {
        return;
    }

    let Some(so0_path) = search_dirs
        .iter()
        .map(|dir| Path::new(dir).join("libxkbcommon-x11.so.0"))
        .find(|candidate| candidate.exists())
    else {
        return;
    };

    let Ok(out_dir) = env::var("OUT_DIR") else {
        return;
    };
    let out_path = PathBuf::from(&out_dir);
    let link_path = out_path.join("libxkbcommon-x11.so");

    if let Err(err) = fs::remove_file(&link_path)
        && err.kind() != ErrorKind::NotFound
    {
        println!(
            "cargo:warning=failed removing stale {}: {err}",
            link_path.display()
        );
        return;
    }

    if let Err(err) = symlink(&so0_path, &link_path) {
        println!(
            "cargo:warning=failed symlinking {} -> {}: {err}",
            link_path.display(),
            so0_path.display()
        );
        return;
    }

    println!("cargo:rustc-link-search=native={}", out_path.display());
}

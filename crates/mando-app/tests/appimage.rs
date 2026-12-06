//! Behaviour tests for `scripts/build-appimage.sh`.
//!
//! `appimagetool` is replaced by a fake that copies the assembled `AppDir` into a
//! scratch directory and writes the expected output file, so these tests check
//! what the recipe assembles without needing appimagetool or FUSE. The static
//! build itself cannot run here (no rustup or musl toolchain), so the recipe is
//! exercised through its documented local smoke-test flag.

#![cfg(target_os = "linux")]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("crates/mando-app is two levels below the repository root")
        .to_path_buf()
}

struct Scratch {
    root: PathBuf,
}

impl Scratch {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "mando-appimage-{label}-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("create the scratch directory");
        Self { root }
    }

    fn join(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn write_file(path: &Path, content: &str, mode: u32) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create the parent directory");
    }
    fs::write(path, content).expect("write the scratch file");
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("set the file mode");
}

/// A fake `appimagetool`: captures the `AppDir` and writes the requested output.
fn fake_appimagetool(scratch: &Scratch) -> PathBuf {
    let tool = scratch.join("appimagetool");
    write_file(
        &tool,
        "#!/bin/sh\n\
         previous=\"\"\n\
         appdir=\"\"\n\
         output=\"\"\n\
         for argument in \"$@\"; do\n\
           appdir=$previous\n\
           output=$argument\n\
           previous=$argument\n\
         done\n\
         mkdir -p \"$MANDO_CAPTURE\"\n\
         cp -a \"$appdir/.\" \"$MANDO_CAPTURE/\"\n\
         printf 'fake appimage\\n' > \"$output\"\n\
         exit 0\n",
        0o755,
    );
    tool
}

fn run(scratch: &Scratch, args: &[&std::ffi::OsStr]) -> Output {
    Command::new("bash")
        .arg(repository().join("scripts/build-appimage.sh"))
        .args(args)
        .env_clear()
        .env(
            "PATH",
            format!(
                "{}:{}",
                scratch.root.display(),
                std::env::var("PATH").unwrap_or_default()
            ),
        )
        .env("HOME", scratch.join("home"))
        .env("TMPDIR", scratch.join("tmp"))
        .env("APPIMAGETOOL", scratch.join("appimagetool"))
        .env("MANDO_CAPTURE", scratch.join("capture"))
        .current_dir(&scratch.root)
        .output()
        .expect("the AppImage recipe must run")
}

#[test]
fn a_dynamic_binary_is_refused() {
    // Red environment: dropping the `file` check wraps a glibc-linked binary in
    // an AppImage that only runs on the machine that built it, which is exactly
    // what ADR 0004 exists to prevent. The test's own executable is a dynamic
    // ELF, so no external binary is needed.
    let scratch = Scratch::new("dynamic");
    fs::create_dir_all(scratch.join("tmp")).expect("create the temporary directory");
    fake_appimagetool(&scratch);
    let dynamic = std::env::current_exe().expect("the test binary has a path");
    let binary = dynamic.display().to_string();
    let output = run(
        &scratch,
        &[
            std::ffi::OsStr::new("--binary"),
            std::ffi::OsStr::new(&binary),
            std::ffi::OsStr::new("--output"),
            std::ffi::OsStr::new(&scratch.join("mando.AppImage").display().to_string()),
        ],
    );
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "a dynamic binary must be refused");
    assert!(errors.contains("not statically linked"), "{errors}");
}

#[test]
fn the_appdir_carries_the_binary_runner_desktop_entry_and_icon() {
    // Red environment: an AppDir without AppRun, with the desktop entry missing
    // its version or icon, or with the binary outside `usr/bin`. The AppRun must
    // keep offering `mando doctor --fix-udev`: without it the AppImage cannot
    // fix `/dev/uinput` and never creates a controller.
    let scratch = Scratch::new("assemble");
    fs::create_dir_all(scratch.join("tmp")).expect("create the temporary directory");
    fake_appimagetool(&scratch);
    let binary = scratch.join("mando");
    write_file(&binary, "#!/bin/sh\nexit 0\n", 0o755);
    let icon = scratch.join("icon.png");
    write_file(
        &icon,
        "not really a png, the recipe only copies it\n",
        0o644,
    );
    let output_path = scratch.join("mando.AppImage");
    let output_arg = output_path.display().to_string();
    let binary_arg = binary.display().to_string();
    let icon_arg = icon.display().to_string();

    let output = run(
        &scratch,
        &[
            std::ffi::OsStr::new("--allow-dynamic"),
            std::ffi::OsStr::new("--binary"),
            std::ffi::OsStr::new(&binary_arg),
            std::ffi::OsStr::new("--icon"),
            std::ffi::OsStr::new(&icon_arg),
            std::ffi::OsStr::new("--version"),
            std::ffi::OsStr::new("v9.9.9"),
            std::ffi::OsStr::new("--output"),
            std::ffi::OsStr::new(&output_arg),
        ],
    );
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "the recipe must assemble the AppDir: {errors}"
    );
    assert_eq!(
        fs::read(&output_path).expect("the fake tool wrote the output"),
        b"fake appimage\n"
    );

    let capture = scratch.join("capture");
    let app_run = fs::read_to_string(capture.join("AppRun")).expect("AppRun is in the AppDir");
    assert!(app_run.contains("doctor --fix-udev"), "{app_run}");
    assert!(app_run.contains("exec \"$BINARY\" serve"), "{app_run}");
    assert!(app_run.contains("/dev/uinput"), "{app_run}");

    let installed = fs::read(capture.join("usr/bin/mando")).expect("the binary is in usr/bin");
    assert_eq!(
        installed,
        fs::read(&binary).expect("the source binary is readable")
    );
    assert_ne!(
        fs::metadata(capture.join("AppRun"))
            .expect("AppRun has metadata")
            .permissions()
            .mode()
            & 0o111,
        0,
        "AppRun must be executable"
    );

    let desktop = fs::read_to_string(capture.join("mando.desktop"))
        .expect("the desktop entry is in the AppDir");
    assert!(desktop.contains("Exec=mando serve"), "{desktop}");
    assert!(desktop.contains("Icon=mando"), "{desktop}");
    assert!(desktop.contains("X-AppImage-Version=v9.9.9"), "{desktop}");
    assert_eq!(
        fs::read(capture.join("mando.png")).expect("the icon is in the AppDir"),
        fs::read(&icon).expect("the source icon is readable")
    );
}

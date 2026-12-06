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

/// Copies the checked-in `AppRun` into a scratch `AppDir` with a recording binary.
fn appdir_with_recorder(scratch: &Scratch) -> PathBuf {
    let appdir = scratch.join("appdir");
    fs::create_dir_all(appdir.join("usr/bin")).expect("create the AppDir");
    let source = repository().join("scripts/appimage/AppRun");
    let runner = appdir.join("AppRun");
    fs::copy(&source, &runner).expect("copy the checked-in AppRun");
    fs::set_permissions(&runner, fs::Permissions::from_mode(0o755))
        .expect("make AppRun executable");
    write_file(
        &appdir.join("usr/bin/mando"),
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$MANDO_EXECUTED\"\nexit 0\n",
        0o755,
    );
    appdir
}

fn run_apprun(scratch: &Scratch, appdir: &Path, args: &[&str]) -> std::process::Output {
    Command::new("sh")
        .arg(appdir.join("AppRun"))
        .args(args)
        .env("MANDO_EXECUTED", scratch.join("probe.log"))
        .output()
        .expect("AppRun must run")
}

fn probe_log(scratch: &Scratch) -> String {
    fs::read_to_string(scratch.join("probe.log")).unwrap_or_default()
}

#[test]
fn the_runner_forwards_a_subcommand_verbatim() {
    // Red environment: `exec "$BINARY" serve "$@"` turns `doctor --fix-udev`
    // into `serve doctor --fix-udev`, which clap rejects with code 2 — and that
    // is the exact command AppRun tells a terminal-less first run to use.
    let scratch = Scratch::new("forward-subcommand");
    let appdir = appdir_with_recorder(&scratch);
    let output = run_apprun(&scratch, &appdir, &["doctor", "--fix-udev"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(probe_log(&scratch).trim(), "doctor --fix-udev");
}

#[test]
fn the_runner_still_inserts_serve_for_server_options() {
    // Red environment: passing every argument through untouched breaks
    // `mando.AppImage --port 7400`, which is how the server is started without a
    // subcommand. `serve --port 7400` must stay a no-op insertion.
    let scratch = Scratch::new("forward-options");
    let appdir = appdir_with_recorder(&scratch);
    let output = run_apprun(&scratch, &appdir, &["--port", "7400"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(probe_log(&scratch).trim(), "serve --port 7400");

    fs::write(scratch.join("probe.log"), "").expect("clear the recorder log");
    let explicit = run_apprun(&scratch, &appdir, &["serve", "--port", "7400"]);
    assert!(explicit.status.success(), "{explicit:?}");
    assert_eq!(probe_log(&scratch).trim(), "serve --port 7400");
}

#[test]
fn the_help_prints_only_the_comment_header() {
    // Red environment: a `sed` line range that runs past the header dumps the
    // script body (`set -euo pipefail`, the option loop) as documentation.
    let output = Command::new("bash")
        .arg(repository().join("scripts/build-appimage.sh"))
        .arg("--help")
        .output()
        .expect("the recipe must run");
    let report = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(output.status.success(), "{report}");
    assert!(report.contains("Usage:"), "{report}");
    assert!(report.contains("a release must never pass it"), "{report}");
    assert!(!report.contains("set -euo pipefail"), "{report}");
    assert!(!report.contains("ALLOW_DYNAMIC="), "{report}");
}

//! Behaviour tests for `install.sh`, run against a scratch tree.
//!
//! Every test injects its executor: the `PATH` given to the script starts with
//! a directory of fake `pkexec`, `sudo`, `udevadm`, `modprobe`, `systemctl`,
//! `curl` and `wget` that only append to a log. No test can escalate, reload
//! udev, download anything or write outside the scratch directory, and the
//! scripts under `packaging/` are the reference for the files the installer
//! ships.

#![cfg(target_os = "linux")]

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

/// The repository root, two levels above this crate's manifest.
fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("crates/mando-app is two levels below the repository root")
        .to_path_buf()
}

fn installer() -> PathBuf {
    repository().join("install.sh")
}

/// Finds `bash` through the real `PATH` of the test process.
fn bash() -> PathBuf {
    if let Some(path) = std::env::var_os("PATH") {
        for directory in std::env::split_paths(&path) {
            let candidate = directory.join("bash");
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    PathBuf::from("/bin/bash")
}

/// A scratch directory outside the worktree, removed when the test ends.
struct Scratch {
    root: PathBuf,
}

impl Scratch {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "mando-installer-{label}-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("create the scratch directory");
        Self { root }
    }

    fn join(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }

    fn prepare(&self) {
        for directory in ["bin", "home", "config", "tmp"] {
            fs::create_dir_all(self.join(directory)).expect("create a scratch directory");
        }
    }

    /// One fake command that records its invocation and succeeds.
    fn fake(&self, name: &str) {
        let body = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$0 $*\" >> {log}\nexit 0\n",
            log = self.join("executed.log").display()
        );
        self.fake_with(name, &body);
    }

    /// One fake command with a body chosen by the test.
    fn fake_with(&self, name: &str, body: &str) {
        write_file(&self.join("bin").join(name), body, 0o755);
    }

    fn executable_log(&self) -> PathBuf {
        self.join("executed.log")
    }

    fn log(&self) -> String {
        fs::read_to_string(self.executable_log()).unwrap_or_default()
    }

    /// The script's environment: fake executor first, scratch home and tmp.
    fn between(&self) -> Command {
        let mut command = command(&self.join("bin"));
        command.env("XDG_CONFIG_HOME", self.join("config"));
        command.env("HOME", self.join("home"));
        command
    }

    /// Same, with the probe's own log path exposed to the fake `mando`.
    fn with_probe_log(&self) -> Command {
        let mut command = self.between();
        command.env("MANDO_EXECUTED", self.executable_log());
        command
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn command(fake_dir: &Path) -> Command {
    let path = format!(
        "{}:{}",
        fake_dir.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let mut command = Command::new(bash());
    command
        .env_clear()
        .env("PATH", path)
        .env("LC_ALL", "C.UTF-8");
    command
}

fn write_file(path: &Path, content: &str, mode: u32) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create the parent directory");
    }
    fs::write(path, content).expect("write the scratch file");
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("set the file mode");
}

fn sha256_of(path: &Path) -> String {
    let output = Command::new("sha256sum")
        .arg(path)
        .output()
        .expect("sha256sum must be available");
    assert!(output.status.success(), "sha256sum failed: {output:?}");
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .next()
        .expect("sha256sum prints a digest")
        .to_owned()
}

/// Runs the installer with the scratch environment already set up.
fn run_installer(scratch: &Scratch, args: &[&str]) -> Output {
    run_installer_env(scratch, args, &[])
}

/// [`run_installer`] with extra environment variables.
fn run_installer_env(scratch: &Scratch, args: &[&str], envs: &[(&str, &str)]) -> Output {
    run_at(&installer(), scratch, args, envs)
}

/// Runs any copy of the installer (the published one, for instance).
fn run_at(script: &Path, scratch: &Scratch, args: &[&str], envs: &[(&str, &str)]) -> Output {
    let mut command = scratch.between();
    command
        .arg(script)
        .args(args)
        .env("TMPDIR", scratch.join("tmp"))
        .current_dir(&scratch.root);
    for (name, value) in envs {
        command.env(name, value);
    }
    command.output().expect("the installer must run")
}

/// Symlinks for the external commands a test path still needs.
///
/// Used to hand the installer a `PATH` without a real curl or wget, so the
/// fallback downloader can be exercised without excluding anything else.
fn tools(scratch: &Scratch, names: &[&str]) -> PathBuf {
    let directory = scratch.join("tools");
    fs::create_dir_all(&directory).expect("create the tool directory");
    for name in names {
        let found = std::env::var_os("PATH").and_then(|path| {
            std::env::split_paths(&path)
                .map(|entry| entry.join(name))
                .find(|candidate| is_executable(candidate))
        });
        let found =
            found.unwrap_or_else(|| panic!("{name} must be an executable file on this machine"));
        std::os::unix::fs::symlink(&found, directory.join(name))
            .unwrap_or_else(|error| panic!("symlink {name}: {error}"));
    }
    directory
}

/// A regular file the kernel will agree to execute.
///
/// `is_file` alone is not enough: it accepts a file without the executable bit,
/// and a test path that links one of those hands the script a command that
/// `command -v` does not find. The sandbox then fails as if the script had taken
/// another branch, which says nothing about the script. A machine whose `PATH`
/// produces one of those fails here instead, naming the tool.
fn is_executable(path: &Path) -> bool {
    fs::metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// Writes a fake `mando` and a matching `SHA256SUMS`.
fn fake_binary(scratch: &Scratch, body: &str) -> (PathBuf, PathBuf) {
    let binary = scratch.join("mando-fake");
    write_file(&binary, body, 0o755);
    let sums = scratch.join("SHA256SUMS");
    write_file(
        &sums,
        &format!("{}  mando-x86_64\n", sha256_of(&binary)),
        0o644,
    );
    (binary, sums)
}

/// A `SHA256SUMS` that covers the files a run can verify, keyed by asset name.
fn sums_covering(scratch: &Scratch, entries: &[(&Path, &str)]) -> PathBuf {
    let sums = scratch.join("SHA256SUMS");
    let mut text = String::new();
    for (path, name) in entries {
        text.push_str(&sha256_of(path));
        text.push_str("  ");
        text.push_str(name);
        text.push('\n');
    }
    write_file(&sums, &text, 0o644);
    sums
}

/// `install.sh` copied somewhere else, which is what the published single file
/// looks like: no `packaging/` beside it, so its panel has to come from the
/// release it installs from.
fn published_installer(scratch: &Scratch, relative: &str) -> PathBuf {
    let target = scratch.join(relative);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).expect("create the published installer's directory");
    }
    fs::copy(installer(), &target).expect("copy install.sh");
    target
}

/// A stand-in release: `curl` serves these files by name, and 404s the rest.
fn stub_release(scratch: &Scratch) -> PathBuf {
    let release = scratch.join("release");
    fs::create_dir_all(&release).expect("create the stub release directory");
    release
}

/// The panel asset, built by the script the release runs.
fn panel_artifact(scratch: &Scratch, release: &Path) -> PathBuf {
    let output = release.join("mando-panel.tar.gz");
    let result = Command::new(bash())
        .arg(repository().join("scripts/build-panel-package.sh"))
        .arg("--output")
        .arg(&output)
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("LC_ALL", "C.UTF-8")
        .current_dir(scratch.root.display().to_string())
        .output()
        .expect("scripts/build-panel-package.sh must run");
    assert!(
        result.status.success(),
        "the panel package must build: {} {}",
        stdout(&result),
        stderr(&result)
    );
    assert!(output.is_file(), "the build must leave the asset behind");
    output
}

/// A fake `curl` that serves the stub release by URL and records every request.
///
/// It answers `404` for a name the release does not carry, so an installer that
/// asks for the wrong asset is observed asking for it, not silently served.
fn serving_curl(scratch: &Scratch, release: &Path) {
    let body = SERVING_CURL
        .replace("@LOG@", &scratch.join("curl.log").display().to_string())
        .replace("@RELEASE@", &release.display().to_string());
    scratch.fake_with("curl", &body);
}

const SERVING_CURL: &str = r#"#!/bin/sh
printf '%s\n' "$*" >> @LOG@
url=""
out=""
while [ "$#" -gt 0 ]; do
    case "$1" in
        --output)
            [ "$#" -ge 2 ] || exit 22
            out="$2"
            shift 2
            ;;
        http://* | https://*)
            url="$1"
            shift
            ;;
        *) shift ;;
    esac
done
[ -n "$url" ] || exit 22
[ -n "$out" ] || exit 22
name="${url##*/}"
[ -f "@RELEASE@/$name" ] || exit 22
cp -- "@RELEASE@/$name" "$out"
"#;

/// The arguments of a staged installation into `prefix`.
fn staged_args(prefix: &Path, binary: &Path, sums: &Path) -> Vec<String> {
    vec![
        "--prefix".to_owned(),
        prefix.display().to_string(),
        "--version".to_owned(),
        "v9.9.9".to_owned(),
        "--binary".to_owned(),
        binary.display().to_string(),
        "--sums".to_owned(),
        sums.display().to_string(),
    ]
}

/// The arguments of a default (system) installation.
fn default_args(binary: &Path, sums: &Path) -> Vec<String> {
    vec![
        "--version".to_owned(),
        "v9.9.9".to_owned(),
        "--binary".to_owned(),
        binary.display().to_string(),
        "--sums".to_owned(),
        sums.display().to_string(),
    ]
}

fn as_args(arguments: &[String]) -> Vec<&str> {
    arguments.iter().map(String::as_str).collect()
}

/// Every file under `root`, with its bytes and permissions, keyed by path.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, (Vec<u8>, u32)> {
    let mut files = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let mode = entry
                .metadata()
                .expect("the snapshot entry has metadata")
                .permissions()
                .mode();
            let bytes = fs::read(&path).expect("the snapshot entry is readable");
            files.insert(path, (bytes, mode));
        }
    }
    files
}

/// Copies a directory tree, so a test can add to the copy without touching the
/// checkout it came from.
fn copy_tree(source: &Path, destination: &Path) {
    fs::create_dir_all(destination).expect("create the copy");
    for entry in fs::read_dir(source).expect("read the source directory") {
        let entry = entry.expect("a directory entry");
        let path = entry.path();
        let target = destination.join(entry.file_name());
        if path.is_dir() {
            copy_tree(&path, &target);
        } else {
            fs::copy(&path, &target).expect("copy the file");
        }
    }
}

fn assert_installed_tree(prefix: &Path, source: &Path) {
    let installed = prefix.join("bin/mando");
    assert_eq!(
        fs::read(&installed).expect("the binary is installed"),
        fs::read(source).expect("the source binary is readable")
    );
    assert_ne!(
        fs::metadata(&installed)
            .expect("the installed binary has metadata")
            .permissions()
            .mode()
            & 0o777,
        0o644
    );
    assert_eq!(
        fs::read(prefix.join("etc/udev/rules.d/60-mando-uinput.rules"))
            .expect("the rule is installed"),
        fs::read(repository().join("packaging/60-mando-uinput.rules"))
            .expect("the shipped rule is readable")
    );
    assert_eq!(
        fs::read(prefix.join("etc/modules-load.d/mando-uinput.conf"))
            .expect("the module file is installed"),
        fs::read(repository().join("packaging/mando-uinput.conf"))
            .expect("the shipped module file is readable")
    );

    let autostart = fs::read_to_string(prefix.join("etc/xdg/autostart/mando.desktop"))
        .expect("the autostart entry is installed");
    assert!(
        autostart.contains(&format!("Exec=\"{}/bin/mando\" serve", prefix.display())),
        "{autostart}"
    );
    assert!(
        autostart.contains("X-GNOME-Autostart-enabled=true"),
        "{autostart}"
    );

    // One mechanism starts Mando at login, and it is the XDG entry. Red
    // environment: writing the `systemd --user` unit again — the behaviour this
    // change removed — puts a second mechanism on the machine and fails here.
    assert!(
        !prefix.join("etc/systemd/user/mando.service").exists(),
        "a second autostart mechanism must not be installed: {}",
        prefix.join("etc/systemd/user/mando.service").display()
    );
}

#[test]
fn the_dry_run_prints_every_step_and_executes_nothing() {
    // Red environment: make any action run before its `DRY_RUN` guard (for
    // example dropping the guard from `run_root`) and the fake executor's log
    // stops being empty; make the plan skip a step and the matching path is no
    // longer in stdout. No real `pkexec`, `udevadm` or `/etc` write can happen
    // even if the guard is lost, because every command on `PATH` is the fake
    // that only logs.
    let scratch = Scratch::new("dry-run");
    scratch.prepare();
    for name in [
        "pkexec",
        "sudo",
        "udevadm",
        "modprobe",
        "systemctl",
        "curl",
        "wget",
        "ufw",
    ] {
        scratch.fake(name);
    }

    let output = run_installer(&scratch, &["--dry-run", "--version", "v9.9.9"]);
    let report = stdout(&output);
    assert!(output.status.success(), "{report}\n{}", stderr(&output));

    for expected in [
        "releases/download/v9.9.9/mando-x86_64",
        "releases/download/v9.9.9/SHA256SUMS",
        "SHA-256",
        "/usr/local/bin/mando",
        "/etc/udev/rules.d/60-mando-uinput.rules",
        "/etc/modules-load.d/mando-uinput.conf",
        "modprobe uinput",
        "udevadm control --reload-rules",
        "udevadm trigger --name-match=uinput",
        "doctor --probe-pad",
        "pkexec install -D -m 0755",
    ] {
        assert!(report.contains(expected), "missing «{expected}»:\n{report}");
    }
    let entry = scratch.join("config/autostart/mando.desktop");
    assert!(
        report.contains(&entry.display().to_string()),
        "missing «{}»:\n{report}",
        entry.display()
    );
    assert!(
        !report.contains("systemd/user"),
        "the plan must not install a second autostart mechanism:\n{report}"
    );

    assert!(
        !scratch.executable_log().exists(),
        "the dry run executed something: {}",
        scratch.log()
    );
    for directory in ["home", "config", "tmp"] {
        assert_eq!(
            snapshot(&scratch.join(directory)).len(),
            0,
            "the dry run wrote under {}",
            scratch.join(directory).display()
        );
    }
}

#[test]
fn a_tampered_binary_is_refused_before_anything_is_installed() {
    // Red environment: make `verify_checksum` return success on a mismatch (or
    // skip it) and the tampered binary lands in the prefix. This tests the
    // function, not the network: the binary and SHA256SUMS are local files.
    let scratch = Scratch::new("tampered");
    scratch.prepare();
    let (binary, sums) = fake_binary(&scratch, "#!/bin/sh\nprintf 'original'\n");
    let tampered = scratch.join("mando-tampered");
    write_file(&tampered, "#!/bin/sh\nprintf 'manipulado'\n", 0o755);
    let prefix = scratch.join("prefix");
    let args = staged_args(&prefix, &tampered, &sums);
    assert!(binary.exists());

    let output = run_installer(&scratch, &as_args(&args));
    let errors = stderr(&output);
    assert!(
        !output.status.success(),
        "a tampered binary must be refused"
    );
    assert!(errors.contains("SHA-256"), "{errors}");
    assert!(errors.contains("no coincide"), "{errors}");
    assert!(
        !prefix.join("bin/mando").exists(),
        "nothing may be installed before the checksum passes"
    );
}

#[test]
fn a_prefix_install_writes_the_expected_tree_and_runs_the_gate() {
    // Red environment: wrong destination paths, contents that drift from
    // `packaging/`, a missing unit/autostart entry, or a gate that is never
    // run. The fake `mando` records the probe invocation, so a build that
    // silently skips the gate fails here.
    let scratch = Scratch::new("prefix");
    scratch.prepare();
    let (binary, sums) = fake_binary(
        &scratch,
        "#!/bin/sh\nprintf 'mando %s\\n' \"$*\" >> \"$MANDO_EXECUTED\"\nexit 0\n",
    );
    let prefix = scratch.join("prefix");
    let args = staged_args(&prefix, &binary, &sums);

    let output = {
        let mut command = scratch.with_probe_log();
        command
            .arg(installer())
            .args(as_args(&args))
            .env("TMPDIR", scratch.join("tmp"))
            .current_dir(&scratch.root)
            .output()
            .expect("the installer must run")
    };
    assert!(
        output.status.success(),
        "{}\n{}",
        stdout(&output),
        stderr(&output)
    );
    assert!(stdout(&output).contains("Prueba funcional superada."));

    assert_installed_tree(&prefix, &binary);
    assert_eq!(
        scratch.log().trim(),
        "mando doctor --probe-pad",
        "the staged install must only run the probe, never a privileged command"
    );
    let report = stdout(&output);
    assert!(
        report.contains("no se ha registrado ninguna entrada de autostart"),
        "a staged install must not claim the server starts at login:\n{report}"
    );
    assert!(
        !report.contains("El servidor arranca al entrar"),
        "a staged install must describe only what it installed:\n{report}"
    );
    assert_eq!(
        snapshot(&scratch.join("home")).len(),
        0,
        "a staged install must not touch the real home"
    );
}

#[test]
fn exactly_one_autostart_mechanism_is_installed() {
    // Red environment: restoring the `systemd --user` unit beside the XDG entry
    // (the behaviour this task removes) puts two mechanisms on the machine, and
    // at login both start Mando; a summary that still mentions the unit lies
    // about what was installed even when only one file exists.
    let scratch = Scratch::new("one-autostart");
    scratch.prepare();
    let (binary, sums) = fake_binary(&scratch, "#!/bin/sh\nexit 0\n");
    let prefix = scratch.join("prefix");
    let args = staged_args(&prefix, &binary, &sums);

    let output = run_installer(&scratch, &as_args(&args));
    let report = stdout(&output);
    assert!(output.status.success(), "{report}\n{}", stderr(&output));

    let entry = prefix.join("etc/xdg/autostart/mando.desktop");
    assert!(entry.is_file(), "the XDG entry must be installed: {report}");
    assert!(
        !prefix.join("etc/systemd/user/mando.service").exists(),
        "the systemd --user unit must be gone: {} still exists",
        prefix.join("etc/systemd/user/mando.service").display()
    );
    assert!(
        !report.contains("systemd/user") && !report.contains("mando.service"),
        "the summary must not describe a unit it does not install:\n{report}"
    );
}

#[test]
fn a_failing_probe_fails_the_installation_and_keeps_the_diagnosis() {
    // Red environment: make the installer ignore the probe's exit status. The
    // fake binary prints a Spanish diagnosis and exits 1, exactly like the real
    // `mando doctor --probe-pad` on a machine where no pad can be created.
    let scratch = Scratch::new("failing-probe");
    scratch.prepare();
    let (binary, sums) = fake_binary(
        &scratch,
        "#!/bin/sh\nprintf 'el mando de prueba no apareció con la identidad esperada\\n' >&2\nexit 1\n",
    );
    let prefix = scratch.join("prefix");
    let args = staged_args(&prefix, &binary, &sums);

    let output = run_installer(&scratch, &as_args(&args));
    let errors = stderr(&output);
    assert!(
        !output.status.success(),
        "a failed probe must fail the install"
    );
    assert!(
        errors.contains("el mando de prueba no apareció con la identidad esperada"),
        "the binary diagnosis must reach the user:\n{errors}"
    );
    assert!(errors.contains("NO ha pasado"), "{errors}");
    assert!(
        !prefix.join("etc/xdg/autostart/mando.desktop").exists(),
        "a failed gate must not leave an autostart entry armed to start a server with no pads"
    );
    assert!(
        errors.contains("autostart"),
        "the failure must say the autostart was not registered:\n{errors}"
    );
}

#[test]
fn two_prefix_installs_are_idempotent_and_keep_user_configuration() {
    // Red environment: a non-atomic or content-changing write (for example a
    // timestamp in the unit) makes the two snapshots differ; touching
    // `~/.config/mando` deletes or rewrites the sentinel file.
    let scratch = Scratch::new("idempotent");
    scratch.prepare();
    let config = scratch.join("home/.config/mando");
    fs::create_dir_all(&config).expect("create the user configuration directory");
    let sentinel = config.join("config.toml");
    write_file(&sentinel, "# configuración del usuario: no tocar\n", 0o600);
    let (binary, sums) = fake_binary(&scratch, "#!/bin/sh\nexit 0\n");
    let prefix = scratch.join("prefix");
    let args = staged_args(&prefix, &binary, &sums);
    let args = as_args(&args);

    let first = run_installer(&scratch, &args);
    assert!(
        first.status.success(),
        "{}\n{}",
        stdout(&first),
        stderr(&first)
    );
    let after_first = snapshot(&prefix);
    assert!(
        !after_first.is_empty(),
        "the first run must install something"
    );

    let second = run_installer(&scratch, &args);
    assert!(
        second.status.success(),
        "{}\n{}",
        stdout(&second),
        stderr(&second)
    );
    assert_eq!(
        after_first,
        snapshot(&prefix),
        "a second identical run must produce the same tree"
    );
    let report = stdout(&second);
    assert!(
        report.contains("sin cambios"),
        "the second run must not rewrite the units:\n{report}"
    );
    assert_eq!(
        fs::read_to_string(&sentinel).expect("the sentinel is readable"),
        "# configuración del usuario: no tocar\n",
        "the installer must never touch ~/.config/mando"
    );
}

#[test]
fn an_architecture_other_than_x86_64_linux_is_refused() {
    // Red environment: dropping the `uname -m` comparison lets an aarch64
    // machine try to install an x86_64 binary and fail much later with an
    // unhelpful `Exec format error`.
    let scratch = Scratch::new("architecture");
    scratch.prepare();
    let fake_uname = scratch.join("uname-bin");
    fs::create_dir_all(&fake_uname).expect("create the fake uname directory");
    write_file(
        &fake_uname.join("uname"),
        "#!/bin/sh\ncase \"$1\" in\n  -s) printf 'Linux\\n' ;;\n  -m) printf 'aarch64\\n' ;;\n  *) printf 'desconocido\\n' ;;\nesac\n",
        0o755,
    );

    let mut command = command(&fake_uname);
    // The fake uname must win over the rest of PATH, so the fake command
    // directory goes first and is the one the helper already prepended.
    command
        .env(
            "PATH",
            format!(
                "{}:{}:{}",
                fake_uname.display(),
                scratch.join("bin").display(),
                std::env::var("PATH").unwrap_or_default()
            ),
        )
        .arg(installer())
        .args(["--dry-run", "--version", "v9.9.9"])
        .env("HOME", scratch.join("home"))
        .env("XDG_CONFIG_HOME", scratch.join("config"))
        .env("TMPDIR", scratch.join("tmp"))
        .current_dir(&scratch.root);
    let output = command.output().expect("the installer must run");
    let errors = stderr(&output);
    assert!(
        !output.status.success(),
        "a foreign architecture must be refused"
    );
    assert!(errors.contains("Linux x86_64"), "{errors}");
    assert!(errors.contains("aarch64"), "{errors}");
}

#[test]
fn the_installer_refuses_to_run_as_root() {
    // Red environment: removing `refuse_root` lets uid 0 continue, write the
    // user unit and autostart into root's home and run the gate as root, which
    // is precisely the machine the desktop user does not get.
    let scratch = Scratch::new("root");
    scratch.prepare();
    for name in [
        "pkexec",
        "sudo",
        "udevadm",
        "modprobe",
        "systemctl",
        "curl",
        "wget",
    ] {
        scratch.fake(name);
    }
    scratch.fake_with("id", "#!/bin/sh\nprintf '0\\n'\nexit 0\n");
    let (binary, sums) = fake_binary(&scratch, "#!/bin/sh\nexit 0\n");
    let args = default_args(&binary, &sums);

    let output = run_installer(&scratch, &as_args(&args));
    let errors = stderr(&output);
    assert!(
        !output.status.success(),
        "root must be refused before anything is written"
    );
    assert!(
        errors.contains("no ejecutes el instalador como root"),
        "{errors}"
    );
    assert!(errors.contains("tu usuario normal"), "{errors}");
    assert_eq!(
        snapshot(&scratch.join("home")).len(),
        0,
        "root's home must stay untouched"
    );
    assert!(
        !scratch.executable_log().exists(),
        "nothing may run before the refusal: {}",
        scratch.log()
    );
}

#[test]
fn the_summary_says_how_to_undo_the_installation() {
    // Red environment: drop the hint and the only way to undo a one-line install is
    // a README nobody reopens. The uninstall lives in the binary, not in this
    // script, so the summary is what has to say so — and it has to say the staged
    // form when the installation is staged, or the instructions undo the machine's
    // own paths instead of the prefix the user asked for.
    let scratch = Scratch::new("uninstall-hint");
    scratch.prepare();
    let (binary, sums) = fake_binary(&scratch, "#!/bin/sh\nexit 0\n");
    let prefix = scratch.join("prefix");
    let args = staged_args(&prefix, &binary, &sums);

    let output = run_installer(&scratch, &as_args(&args));
    let report = stdout(&output);
    assert!(output.status.success(), "{report}\n{}", stderr(&output));
    assert!(
        report.contains(&format!("mando uninstall --prefix {}", prefix.display())),
        "a staged install must say how to undo itself, pointing at its prefix:\n{report}"
    );

    // The system install prints the other half, which no test can run: it writes
    // under /usr/local and /etc. The line is pinned instead.
    let script = fs::read_to_string(installer()).expect("install.sh is readable");
    assert!(
        script.contains("Para deshacerlo: mando uninstall (borra el binario"),
        "the system summary must name `mando uninstall` and what it removes"
    );
    assert!(
        script.contains("mando uninstall --purge") || script.contains("--purge"),
        "the user has to be able to find out that --purge exists"
    );
}

#[test]
fn the_usage_matches_how_the_release_asset_is_invoked() {
    // Red environment: going back to `./mando-installer.sh` tells the user to
    // execute a downloaded release asset that has no executable bit.
    let scratch = Scratch::new("usage");
    scratch.prepare();
    let output = run_installer(&scratch, &["--help"]);
    let report = stdout(&output);
    assert!(output.status.success(), "{report}");
    assert!(
        report.contains("Uso: bash mando-installer.sh"),
        "the usage must show the invocation that works:\n{report}"
    );
    assert!(
        !report.contains("./mando-installer.sh"),
        "the usage must not rely on the executable bit:\n{report}"
    );
    assert!(report.contains("no lleva permiso de ejecución"), "{report}");
}

#[test]
fn the_release_repository_can_be_overridden_and_malformed_values_are_refused() {
    // Red environment: hardcoding `RELEASE_BASE` makes the override ineffective;
    // accepting any text lets an arbitrary value reach the URL, and a fork that
    // never updates the constant publishes an installer that 404s.
    let scratch = Scratch::new("repository");
    scratch.prepare();

    let overridden = run_installer_env(
        &scratch,
        &["--dry-run", "--version", "v9.9.9"],
        &[("MANDO_RELEASE_REPOSITORY", "acme/mando-fork")],
    );
    let report = stdout(&overridden);
    assert!(overridden.status.success(), "{}", stderr(&overridden));
    assert!(
        report.contains("github.com/acme/mando-fork/releases/download/v9.9.9/mando-x86_64"),
        "the override must reach every URL:\n{report}"
    );

    let default = run_installer(&scratch, &["--dry-run", "--version", "v9.9.9"]);
    assert!(
        stdout(&default).contains("github.com/verdulife/mando/releases/download"),
        "the default must be the upstream repository:\n{}",
        stdout(&default)
    );

    let malformed = run_installer_env(
        &scratch,
        &["--dry-run", "--version", "v9.9.9"],
        &[("MANDO_RELEASE_REPOSITORY", "acme/mando/extra")],
    );
    let errors = stderr(&malformed);
    assert!(!malformed.status.success(), "{errors}");
    assert!(errors.contains("propietario/repositorio"), "{errors}");
}

#[test]
fn the_installer_points_at_the_repository_that_publishes_it() {
    // Skipped unless CI provides GITHUB_REPOSITORY. Red environment: a fork or a
    // rename that forgets to update UPSTREAM_REPOSITORY publishes an installer
    // whose download URLs 404 even though every other check is green.
    let Ok(repository) = std::env::var("GITHUB_REPOSITORY") else {
        return;
    };
    let script = fs::read_to_string(installer()).expect("install.sh is readable");
    let expected = format!("readonly UPSTREAM_REPOSITORY=\"{repository}\"");
    assert!(
        script.contains(&expected),
        "install.sh must download from {repository}; expected a line `{expected}`"
    );
}

#[test]
fn the_downloads_are_bounded_in_time() {
    // Red environment: dropping `--max-time` (or the wget timeouts) brings back
    // an installer that waits forever on a stalled connection.
    let scratch = Scratch::new("download-timeout");
    scratch.prepare();
    scratch.fake("curl");
    scratch.fake("wget");
    let prefix = scratch.join("prefix");
    let prefix_arg = prefix.display().to_string();
    let args = ["--prefix", &prefix_arg, "--version", "v9.9.9"];

    // curl is the default downloader; the fake logs and creates no file, so the
    // run stops at the checksum step, which is enough to inspect the flags.
    let with_curl = run_installer(&scratch, &args);
    assert!(!with_curl.status.success(), "the fake creates no file");
    let curl_log = scratch.log();
    assert!(curl_log.contains("--max-time 300"), "{curl_log}");
    assert!(curl_log.contains("--retry 3"), "{curl_log}");

    // wget is the fallback: hand the script a PATH with only the tools it needs
    // and no curl, so the branch is really exercised.
    let scratch = Scratch::new("download-timeout-wget");
    scratch.prepare();
    let wget_dir = scratch.join("wget-bin");
    fs::create_dir_all(&wget_dir).expect("create the wget directory");
    write_file(
        &wget_dir.join("wget"),
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$0 $*\" >> {log}\nexit 0\n",
            log = scratch.executable_log().display()
        ),
        0o755,
    );
    let tools = tools(&scratch, &["uname", "id", "mktemp", "rm", "sh"]);
    let mut command = Command::new(bash());
    command
        .arg(installer())
        .args(args)
        .env_clear()
        .env(
            "PATH",
            format!("{}:{}", wget_dir.display(), tools.display()),
        )
        .env("HOME", scratch.join("home"))
        .env("XDG_CONFIG_HOME", scratch.join("config"))
        .env("TMPDIR", scratch.join("tmp"))
        .env("LC_ALL", "C.UTF-8")
        .current_dir(&scratch.root);
    let with_wget = command.output().expect("the installer must run");
    assert!(!with_wget.status.success(), "the fake creates no file");
    let wget_log = scratch.log();
    assert!(wget_log.contains("--timeout=30"), "{wget_log}");
    assert!(wget_log.contains("--tries=3"), "{wget_log}");
}

/// A `ufw` that filters, and remembers whether the port was allowed.
///
/// The state lives in a file so that two consecutive runs of the block see the rule
/// the first one added: that is what makes "the rule is added once" observable
/// without touching the machine's own firewall.
const UFW_STUB: &str = "#!/bin/sh\n\
printf '%s\\n' \"$*\" >> \"$MANDO_UFW_LOG\"\n\
case \"$1\" in\n\
  status)\n\
    if [ -f \"$MANDO_UFW_STATE\" ]; then\n\
      printf 'Status: active\\n\\nTo   Action   From\\n--   ------   ----\\n7355/tcp   ALLOW   Anywhere\\n'\n\
    else\n\
      printf 'Status: active\\n\\nTo   Action   From\\n--   ------   ----\\n22/tcp   ALLOW   Anywhere\\n'\n\
    fi\n\
    ;;\n\
  allow)\n\
    : > \"$MANDO_UFW_STATE\"\n\
    printf 'Rules updated\\n'\n\
    ;;\n\
esac\n\
exit 0\n";

/// A `ufw` that is installed and switched off.
const UFW_INACTIVE_STUB: &str = "#!/bin/sh\n\
printf '%s\\n' \"$*\" >> \"$MANDO_UFW_LOG\"\n\
[ \"$1\" = status ] && printf 'Status: inactive\\n'\n\
exit 0\n";

/// A `ufw` that filters, does not allow the port and refuses to add the rule.
const UFW_REFUSING_STUB: &str = "#!/bin/sh\n\
printf '%s\\n' \"$*\" >> \"$MANDO_UFW_LOG\"\n\
case \"$1\" in\n\
  status)\n\
    printf 'Status: active\\n\\nTo   Action   From\\n--   ------   ----\\n22/tcp   ALLOW   Anywhere\\n'\n\
    ;;\n\
  allow)\n\
    printf 'ERROR: problem running iptables\\n' >&2\n\
    exit 1\n\
    ;;\n\
esac\n\
exit 0\n";

/// A `ufw` that is installed and never answers.
///
/// This is what a firewall whose own program could not run looks like: nothing
/// on standard output and a failure status. It is not the same thing as an
/// inactive firewall, and the block must not report it as one.
const UFW_SILENT_STUB: &str = "#!/bin/sh\n\
printf '%s\\n' \"$*\" >> \"$MANDO_UFW_LOG\"\n\
case \"$1\" in\n\
status)\n\
exit 1\n\
;;\n\
esac\n\
exit 0\n";

/// The script that loads `install.sh` and runs only its firewall block.
///
/// Loading it with `.` defines the functions and runs nothing (`main` is guarded),
/// which is how this test reaches `open_firewall` without installing anything. The
/// block itself is then run exactly as `apply_root` would run it — `sh -c` with
/// `set -e` — and only that block: no `install`, no `udevadm`, no `/etc`.
///
/// What the step prints goes to `$MANDO_BLOCK_LOG` and what it reports back goes to
/// standard output, so a test can read both without the plan's own echo in the way.
const DRIVER: &str = r#"#!/usr/bin/env bash
set -euo pipefail
ROOT_SCRIPT=""
. "$1"
STAGED=0
DRY_RUN=0
ESCALATION=""
open_firewall >"$MANDO_BLOCK_LOG"
sh -c "set -e
$ROOT_SCRIPT"
printf 'resultado: %s\n' "$(tr '\n' '|' < "$FIREWALL_RESULT" 2>/dev/null || true)"
"#;

/// Runs the driver against one `PATH`, and returns what it printed.
fn run_firewall_driver(scratch: &Scratch, path: &Path) -> Output {
    let driver = scratch.join("firewall-driver.sh");
    write_file(&driver, DRIVER, 0o755);
    let mut command = Command::new(bash());
    command
        .arg(&driver)
        .arg(installer())
        .env_clear()
        .env("PATH", path)
        .env("HOME", scratch.join("home"))
        .env("XDG_CONFIG_HOME", scratch.join("config"))
        .env("TMPDIR", scratch.join("tmp"))
        .env("LC_ALL", "C.UTF-8")
        .env("MANDO_UFW_LOG", scratch.join("ufw.log"))
        .env("MANDO_UFW_STATE", scratch.join("ufw-state"))
        .env("MANDO_BLOCK_LOG", scratch.join("block.log"))
        .current_dir(&scratch.root);
    command.output().expect("the firewall block must run")
}

/// What the step itself printed, as one line per message.
fn block_output(scratch: &Scratch) -> String {
    fs::read_to_string(scratch.join("block.log")).unwrap_or_default()
}

/// What the stub `ufw` was asked, one line per call, or why it wrote nothing.
fn firewall_log(scratch: &Scratch) -> String {
    match fs::read_to_string(scratch.join("ufw.log")) {
        Ok(log) => log.trim().to_owned(),
        Err(error) => format!("<the stub wrote nothing: {error}>"),
    }
}

/// How many times the stub was asked for its `allow` subcommand.
fn allow_calls(scratch: &Scratch) -> usize {
    firewall_log(scratch)
        .lines()
        .filter(|line| *line == "allow 7355/tcp")
        .count()
}

#[test]
fn the_dry_run_plan_names_the_port_and_the_commands_that_open_it() {
    // Red environment: drop the firewall step from `main`, or the port from the
    // generated block, and the plan the user approves stops naming what would be
    // changed. The dry run executes nothing, so a fake `ufw` on `PATH` is enough to
    // make the plan exist on a machine with no firewall at all.
    let scratch = Scratch::new("firewall-plan");
    scratch.prepare();
    for name in [
        "pkexec",
        "sudo",
        "udevadm",
        "modprobe",
        "systemctl",
        "curl",
        "wget",
        "ufw",
        "firewall-cmd",
    ] {
        scratch.fake(name);
    }

    let output = run_installer(&scratch, &["--dry-run", "--version", "v9.9.9"]);
    let report = stdout(&output);
    assert!(output.status.success(), "{report}\n{}", stderr(&output));
    for expected in [
        "permitir el puerto 7355 en el cortafuegos",
        "ufw allow 7355/tcp",
        "firewall-cmd --permanent --add-port=7355/tcp",
        "firewall-cmd --reload",
        "sin cortafuegos activo: el puerto 7355 no necesita permiso",
    ] {
        assert!(report.contains(expected), "missing «{expected}»:\n{report}");
    }
    assert!(
        !scratch.executable_log().exists(),
        "the dry run executed something: {}",
        scratch.log()
    );
}

#[test]
fn the_firewall_rule_is_added_once_and_only_when_a_firewall_is_active() {
    // Red environment: add the rule without asking first and a second run appends a
    // second one; add it unconditionally and a machine with no active firewall gets
    // a rule nobody asked for; skip the active case and the phone never reaches the
    // socket. The stub keeps its state between runs, so the second run sees the rule
    // the first one added — idempotency is observed, not assumed.
    let scratch = Scratch::new("firewall-rule");
    scratch.prepare();
    let stub = scratch.join("stub");
    fs::create_dir_all(&stub).expect("the stub directory");
    write_file(&stub.join("ufw"), UFW_STUB, 0o755);
    let support = tools(&scratch, &["sh", "tr", "grep", "mktemp", "cat", "rm"]);
    let path = format!("{}:{}", stub.display(), support.display());

    let first = run_firewall_driver(&scratch, Path::new(&path));
    let report = stdout(&first);
    assert!(first.status.success(), "{report}\n{}", stderr(&first));
    assert_eq!(allow_calls(&scratch), 1, "the rule is added exactly once");
    assert!(
        report.contains("ufw permite ahora el puerto 7355/tcp"),
        "the summary must say what was opened and on which port:\n{report}"
    );

    let second = run_firewall_driver(&scratch, Path::new(&path));
    let report = stdout(&second);
    assert!(second.status.success(), "{report}\n{}", stderr(&second));
    assert_eq!(
        allow_calls(&scratch),
        1,
        "a second run must not add a second rule: {}",
        scratch.log()
    );
    assert!(
        report.contains("ufw ya permitía el puerto 7355/tcp"),
        "the second run must say the rule was already there:\n{report}"
    );

    // An installed but switched-off firewall is not a firewall: nothing is allowed.
    let off = Scratch::new("firewall-off");
    off.prepare();
    let stub = off.join("stub");
    fs::create_dir_all(&stub).expect("the stub directory");
    write_file(&stub.join("ufw"), UFW_INACTIVE_STUB, 0o755);
    let support = tools(&off, &["sh", "tr", "grep", "mktemp", "cat", "rm"]);
    let path = format!("{}:{}", stub.display(), support.display());
    let inactive = run_firewall_driver(&off, Path::new(&path));
    let report = stdout(&inactive);
    assert!(inactive.status.success(), "{report}\n{}", stderr(&inactive));
    assert!(
        report.contains("sin cortafuegos activo: el puerto 7355 no necesita permiso"),
        "{report}"
    );
    assert_eq!(
        fs::read_to_string(off.join("ufw.log"))
            .unwrap_or_default()
            .trim(),
        "status",
        "a switched-off firewall must be asked once and never allowed anything"
    );
}

#[test]
fn a_rule_the_firewall_refuses_is_reported_and_does_not_fail_the_install() {
    // Red environment: let `set -e` abort the elevated block and a firewall that
    // cannot be written fails the whole installation, although the panel the user
    // just installed works on localhost; swallow the failure instead and the summary
    // claims a port that is still closed.
    let scratch = Scratch::new("firewall-refused");
    scratch.prepare();
    let stub = scratch.join("stub");
    fs::create_dir_all(&stub).expect("the stub directory");
    write_file(&stub.join("ufw"), UFW_REFUSING_STUB, 0o755);
    let support = tools(&scratch, &["sh", "tr", "grep", "mktemp", "cat", "rm"]);
    let path = format!("{}:{}", stub.display(), support.display());

    let output = run_firewall_driver(&scratch, Path::new(&path));
    let report = stdout(&output);
    assert!(output.status.success(), "{report}\n{}", stderr(&output));
    assert!(
        report.contains("no se pudo añadir la regla en ufw: ejecuta «sudo ufw allow 7355/tcp»"),
        "the summary must say the rule could not be added and how to add it:\n{report}"
    );
    assert!(
        !report.contains("ufw permite ahora"),
        "a refused rule must never be reported as added:\n{report}"
    );
    // The exchange, not only the count: the refusal branch is reached by asking
    // `ufw` for its status and then for the rule. Asserting the whole exchange
    // says which of the three answers the sandbox produced when it goes wrong,
    // instead of `left: 0, right: 1` — a stub that could not answer at all
    // takes the «no se pudo comprobar» branch, and that is a different failure
    // from a wrong report.
    assert_eq!(
        firewall_log(&scratch),
        "status\nallow 7355/tcp",
        "the block must ask ufw for its status once and for the rule once:\n{report}"
    );
}

#[test]
fn a_firewall_that_does_not_answer_is_not_reported_as_absent() {
    // Red environment: treat a failed first question as «there is no active
    // firewall», which is what the block did before — it ran `ufw status` with
    // standard error silenced, so a `ufw` that could not run and a `ufw` that
    // said «Status: inactive» were the same thing. The installer then promises a
    // port nobody looked at: the phone cannot connect and nothing suggests a
    // command. `mando doctor` already separates this state as «no se pudo
    // comprobar».
    let scratch = Scratch::new("firewall-silent");
    scratch.prepare();
    let stub = scratch.join("stub");
    fs::create_dir_all(&stub).expect("the stub directory");
    write_file(&stub.join("ufw"), UFW_SILENT_STUB, 0o755);
    let support = tools(&scratch, &["sh", "tr", "grep", "mktemp", "cat", "rm"]);
    let path = format!("{}:{}", stub.display(), support.display());

    let output = run_firewall_driver(&scratch, Path::new(&path));
    let report = stdout(&output);
    assert!(output.status.success(), "{report}\n{}", stderr(&output));
    assert!(
        report.contains("no se pudo comprobar si ufw tiene un cortafuegos activo"),
        "a firewall that does not answer is reported as unchecked, not as absent:\n{report}"
    );
    assert!(
        !report.contains("sin cortafuegos activo"),
        "nothing may claim there is no active firewall without having seen one:\n{report}"
    );
    assert!(
        !report.contains("ufw permite ahora"),
        "a rule may not be reported as added when the firewall never answered:\n{report}"
    );
    assert_eq!(
        firewall_log(&scratch),
        "status",
        "a firewall that does not answer is asked once and allowed nothing",
    );
}

#[test]
fn a_machine_with_no_firewall_installed_is_never_asked_for_a_password() {
    // Red environment: run the block anyway, or ask for privileges to find out —
    // the installer would show a password prompt on a machine where there is
    // nothing to open, which is the opposite of installing without configuration.
    let scratch = Scratch::new("firewall-absent");
    scratch.prepare();
    let tools = tools(&scratch, &["sh", "tr", "grep", "mktemp", "cat", "rm"]);
    let output = run_firewall_driver(&scratch, &tools);
    let report = stdout(&output);
    assert!(output.status.success(), "{report}\n{}", stderr(&output));
    assert!(
        block_output(&scratch)
            .contains("no hay ufw ni firewalld instalados: el puerto 7355 no necesita permiso"),
        "the step must say, in one line, that there is nothing to open: {}",
        block_output(&scratch)
    );
    assert!(
        !scratch.join("ufw.log").exists(),
        "nothing may be executed when no firewall is installed"
    );
}

#[test]
fn the_installer_opens_the_port_the_server_serves_on() {
    // Red environment: change `DEFAULT_PORT` in `mando-server` (or the constant in
    // the script) and the installer allows a port nobody listens on while the app
    // listens on one nobody allowed — the exact defect this task closes, with the
    // numbers swapped.
    let script = fs::read_to_string(installer()).expect("install.sh is readable");
    let expected = format!("readonly SERVE_PORT=\"{}\"", mando_server::DEFAULT_PORT);
    assert!(
        script.contains(&expected),
        "install.sh must open the port the server serves on; expected a line `{expected}`"
    );
}

/// A shell that answers `omarchy` and `omarchy-shell` questions, and records them.
///
/// `enable_status` is what `omarchy plugin enable` answers: `0` is a shell that
/// took the plugin, and any other value is one that refused it. The plugin
/// *directory* is what says Omarchy is installed, so a test that wants "the
/// command without the desktop" leaves it out and still stubs this.
fn omarchy(scratch: &Scratch, enable_status: i32) {
    let log = scratch.join("omarchy.log");
    write_file(
        &scratch.join("bin/omarchy-shell"),
        &format!(
            "#!/bin/sh\nprintf 'omarchy-shell %s\\n' \"$*\" >> {log}\nexit 0\n",
            log = log.display()
        ),
        0o755,
    );
    write_file(
        &scratch.join("bin/omarchy"),
        &format!(
            "#!/bin/sh\nprintf 'omarchy %s\\n' \"$*\" >> {log}\n\
             case \"$*\" in\n  *enable*) exit {enable_status} ;;\nesac\nexit 0\n",
            log = log.display()
        ),
        0o755,
    );
}

/// Omarchy's plugin directory, which is half of what "Omarchy is installed" means.
fn omarchy_plugins(scratch: &Scratch) -> PathBuf {
    let directory = scratch.join("config/omarchy/plugins");
    fs::create_dir_all(&directory).expect("create Omarchy's plugin directory");
    directory
}

#[test]
fn the_panel_is_linked_and_enabled_when_omarchy_is_there() {
    // Red environment: stop linking the plugin and a fresh install on Omarchy is
    // the bar with no helmet and a manual step nobody performs; link it without
    // enabling it and the shell never loads a plugin that is on disk; leave the
    // tray on and the same bar carries two Mando icons, each answering one button.
    let scratch = Scratch::new("panel");
    scratch.prepare();
    let plugins = omarchy_plugins(&scratch);
    omarchy(&scratch, 0);
    let (binary, sums) = fake_binary(&scratch, "#!/bin/sh\nexit 0\n");
    let prefix = scratch.join("prefix");
    let args = staged_args(&prefix, &binary, &sums);

    let output = run_installer(&scratch, &as_args(&args));
    let report = stdout(&output);
    assert!(output.status.success(), "{report}\n{}", stderr(&output));

    // The link is what keeps the panel in step with this checkout, and a staged
    // install writes it under its own prefix instead of the caller's home.
    let link = prefix.join("etc/omarchy/plugins/mando-panel");
    assert_eq!(
        fs::read_link(&link).expect("the panel must be a symlink"),
        repository().join("packaging/omarchy-plugin/mando-panel"),
        "the link must point at the plugin this checkout carries"
    );
    assert_eq!(
        snapshot(&scratch.join("home")).len(),
        0,
        "a staged install must not write into the real home"
    );
    assert!(
        plugins.is_dir(),
        "the test's own Omarchy directory survives"
    );

    let log = fs::read_to_string(scratch.join("omarchy.log")).expect("the shell must be asked");
    assert!(
        log.contains("omarchy plugin enable mando.panel --before omarchy.clock"),
        "the plugin must be enabled through the shell's own command:\n{log}"
    );
    assert!(
        log.contains("omarchy-shell shell rescanPlugins"),
        "the shell must be told to look at the new link:\n{log}"
    );

    // One icon, by construction: the entry that starts the server at login is the
    // one that turns the tray off.
    let entry = fs::read_to_string(prefix.join("etc/xdg/autostart/mando.desktop"))
        .expect("the autostart entry is installed");
    assert!(
        entry.contains("serve --no-tray"),
        "the entry that starts a Mando who has a panel must not draw a second icon:\n{entry}"
    );
    assert!(
        report.contains("sustituye al icono de la bandeja"),
        "the summary must say the bar carries one icon and which one:\n{report}"
    );
}

#[test]
fn a_machine_without_omarchy_gets_no_panel_and_keeps_its_tray() {
    // Red environment: deciding on the `omarchy` command alone — or not asking at
    // all — installs a plugin into a shell that is not there and, worse, turns the
    // tray off for a machine that then has no icon anywhere.
    let scratch = Scratch::new("panel-absent");
    scratch.prepare();
    // The command is there and the desktop is not: half of the signal is not enough.
    omarchy(&scratch, 0);
    let (binary, sums) = fake_binary(&scratch, "#!/bin/sh\nexit 0\n");
    let prefix = scratch.join("prefix");
    let args = staged_args(&prefix, &binary, &sums);

    let output = run_installer(&scratch, &as_args(&args));
    let report = stdout(&output);
    assert!(output.status.success(), "{report}\n{}", stderr(&output));

    assert!(
        !prefix.join("etc/omarchy").exists(),
        "nothing of the panel may be installed on a machine with no Omarchy"
    );
    assert!(
        !scratch.join("omarchy.log").exists(),
        "a shell that is not installed must not be asked anything"
    );
    let entry = fs::read_to_string(prefix.join("etc/xdg/autostart/mando.desktop"))
        .expect("the autostart entry is installed");
    assert!(
        !entry.contains("--no-tray"),
        "without a panel the tray is the only icon Mando has:\n{entry}"
    );
    assert!(
        report.contains("no hay Omarchy en este equipo"),
        "one line, and the install continues:\n{report}"
    );
}

#[test]
fn a_rejected_enable_does_not_fail_the_installation_and_keeps_the_tray() {
    // Red environment: let the refusal propagate (`set -e` on the shell's own
    // command) and a shell that would not take the plugin fails an installation
    // that already put the binary, the rule and the pad in place; write `--no-tray`
    // anyway and that machine is left with no icon at all, because the tray is off
    // and the plugin never loaded.
    let scratch = Scratch::new("panel-refused");
    scratch.prepare();
    omarchy_plugins(&scratch);
    omarchy(&scratch, 1);
    let (binary, sums) = fake_binary(&scratch, "#!/bin/sh\nexit 0\n");
    let prefix = scratch.join("prefix");
    let args = staged_args(&prefix, &binary, &sums);

    let output = run_installer(&scratch, &as_args(&args));
    let report = format!("{}{}", stdout(&output), stderr(&output));
    assert!(
        output.status.success(),
        "a refused enable is not a failed installation:\n{report}"
    );
    assert!(
        stdout(&output).contains("Prueba funcional superada."),
        "{report}"
    );
    assert!(
        prefix.join("etc/omarchy/plugins/mando-panel").exists(),
        "the link itself was made and stays:\n{report}"
    );
    let entry = fs::read_to_string(prefix.join("etc/xdg/autostart/mando.desktop"))
        .expect("the autostart entry is installed");
    assert!(
        !entry.contains("--no-tray"),
        "a plugin the shell did not load is not a reason to leave the bar empty:\n{entry}"
    );
    assert!(
        report.contains("no ha aceptado"),
        "the refusal must be said out loud, with what it costs:\n{report}"
    );
}

#[test]
fn the_dry_run_of_a_machine_with_omarchy_plans_one_icon() {
    // Red environment: keep the panel in the plugin's own README instead of the
    // plan and the user who runs `--dry-run` on Omarchy sees an installer that
    // knows nothing about the bar; announce the plan without the `--no-tray` line
    // and the plan describes the two-icon machine this task removes.
    let scratch = Scratch::new("panel-plan");
    scratch.prepare();
    omarchy_plugins(&scratch);
    omarchy(&scratch, 0);
    for name in [
        "pkexec", "sudo", "udevadm", "modprobe", "curl", "wget", "ufw",
    ] {
        scratch.fake(name);
    }

    let output = run_installer(&scratch, &["--dry-run", "--version", "v9.9.9"]);
    let report = stdout(&output);
    assert!(output.status.success(), "{report}\n{}", stderr(&output));

    let link = scratch.join("config/omarchy/plugins/mando-panel");
    assert!(
        report.contains(&link.display().to_string()),
        "the plan must name the link a real run would write:\n{report}"
    );
    assert!(
        report.contains("omarchy plugin enable mando.panel"),
        "the plan must name the command that puts it in the bar:\n{report}"
    );
    assert!(
        report.contains("arranca con «--no-tray»"),
        "the plan must say the login entry starts a Mando with one icon:\n{report}"
    );
    assert!(
        !scratch.join("omarchy.log").exists(),
        "the dry run asked the shell something: {}",
        fs::read_to_string(scratch.join("omarchy.log")).unwrap_or_default()
    );
    assert!(
        !link.exists() && !scratch.join("config/autostart").exists(),
        "the dry run wrote something"
    );
}

#[test]
fn the_published_installer_fetches_and_verifies_the_panel_artifact() {
    // Red environment: the published `mando-installer.sh` is one file and carries
    // no plugin, so without this asset the only panel a downloaded installer can
    // offer is the sentence saying it has none. Fetch it from somewhere other than
    // the release it installs from, skip the checksum, or leave the extracted copy
    // in the installer's temporary directory (which its trap deletes on exit) and
    // the bar is left pointing at a plugin that does not exist a second later.
    let scratch = Scratch::new("panel-artifact");
    scratch.prepare();
    omarchy_plugins(&scratch);
    omarchy(&scratch, 0);
    let release = stub_release(&scratch);
    let artifact = panel_artifact(&scratch, &release);
    serving_curl(&scratch, &release);
    let (binary, _) = fake_binary(&scratch, "#!/bin/sh\nexit 0\n");
    let sums = sums_covering(
        &scratch,
        &[(&binary, "mando-x86_64"), (&artifact, "mando-panel.tar.gz")],
    );
    let published = published_installer(&scratch, "published/mando-installer.sh");
    let prefix = scratch.join("prefix");
    let args = staged_args(&prefix, &binary, &sums);

    let output = run_at(&published, &scratch, &as_args(&args), &[]);
    let report = stdout(&output);
    assert!(output.status.success(), "{report}\n{}", stderr(&output));

    // The artifact comes from the release being installed, and it is the only
    // thing fetched: the binary and the sums are the local ones the test passed.
    let requests: Vec<String> = fs::read_to_string(scratch.join("curl.log"))
        .expect("curl must be asked")
        .lines()
        .map(str::to_owned)
        .collect();
    assert_eq!(
        requests.len(),
        1,
        "the panel is the only asset a published installer downloads here: {requests:?}"
    );
    assert!(
        requests[0].ends_with("releases/download/v9.9.9/mando-panel.tar.gz"),
        "the panel must come from the release being installed: {}",
        requests[0]
    );
    assert!(
        report.contains("SHA-256 correcto: mando-panel.tar.gz"),
        "the artifact must be verified against SHA256SUMS:\n{report}"
    );

    // The link points at the plugin, not at an empty directory, and the plugin is
    // still there when the installer has finished: its temporary directory is
    // gone by then.
    let link = prefix.join("etc/omarchy/plugins/mando-panel");
    let target = fs::read_link(&link).expect("the panel must be a symlink");
    assert!(
        target.join("manifest.json").is_file() && target.join("Panel.qml").is_file(),
        "the link must point at the extracted plugin, not at {}",
        target.display()
    );
    assert!(
        !target.starts_with(scratch.join("tmp")),
        "the plugin may not live in the installer's temporary directory, which it deletes on exit: {}",
        target.display()
    );
    assert_eq!(
        fs::read(link.join("manifest.json")).expect("the plugin is readable through the link"),
        fs::read(repository().join("packaging/omarchy-plugin/mando-panel/manifest.json"))
            .expect("the checkout's plugin is readable"),
        "the extracted copy must be the checkout's plugin"
    );
    assert!(
        link.join("i18n/es.json").is_file() && link.join("mando_status.py").is_file(),
        "the artifact must carry the whole plugin, not only its manifest"
    );

    // And the shell is asked to load it, which is what makes it a panel instead of
    // a directory nobody looks at.
    let shell = fs::read_to_string(scratch.join("omarchy.log")).expect("the shell must be asked");
    assert!(
        shell.contains("omarchy plugin enable mando.panel"),
        "{shell}"
    );
    let entry = fs::read_to_string(prefix.join("etc/xdg/autostart/mando.desktop"))
        .expect("the autostart entry is installed");
    assert!(
        entry.contains("serve --no-tray"),
        "an accepted panel is the bar's only icon:\n{entry}"
    );
}

#[test]
fn a_machine_without_omarchy_never_downloads_the_panel() {
    // Red environment: resolve the panel payload before asking whether Omarchy is
    // there, and every installation on a machine with no shell pays for a download
    // nobody will use — on the one step the user cannot cancel.
    let scratch = Scratch::new("panel-no-download");
    scratch.prepare();
    let release = stub_release(&scratch);
    let artifact = panel_artifact(&scratch, &release);
    serving_curl(&scratch, &release);
    let (binary, _) = fake_binary(&scratch, "#!/bin/sh\nexit 0\n");
    let sums = sums_covering(
        &scratch,
        &[(&binary, "mando-x86_64"), (&artifact, "mando-panel.tar.gz")],
    );
    let published = published_installer(&scratch, "published/mando-installer.sh");
    let prefix = scratch.join("prefix");
    let args = staged_args(&prefix, &binary, &sums);

    let output = run_at(&published, &scratch, &as_args(&args), &[]);
    let report = stdout(&output);
    assert!(output.status.success(), "{report}\n{}", stderr(&output));

    assert!(
        !scratch.join("curl.log").exists(),
        "nothing may be downloaded on a machine with no Omarchy: {}",
        fs::read_to_string(scratch.join("curl.log")).unwrap_or_default()
    );
    assert!(
        report.contains("no hay Omarchy en este equipo"),
        "one line says why there is no panel:\n{report}"
    );
    assert!(
        !prefix.join("etc/omarchy").exists() && !prefix.join("share").exists(),
        "nothing of the panel may be written on a machine with no Omarchy"
    );
    let entry = fs::read_to_string(prefix.join("etc/xdg/autostart/mando.desktop"))
        .expect("the autostart entry is installed");
    assert!(
        !entry.contains("--no-tray"),
        "the tray stays the only icon:\n{entry}"
    );
}

#[test]
fn a_panel_artifact_that_does_not_add_up_is_not_installed() {
    // Red environment: treat the artifact like the binary and a corrupted panel
    // file fails an installation that already put the binary and the udev rule in
    // place; install it anyway and the bar runs code nobody verified. The shell
    // must not even be told about a plugin that failed its checksum.
    let scratch = Scratch::new("panel-checksum");
    scratch.prepare();
    omarchy_plugins(&scratch);
    omarchy(&scratch, 0);
    let release = stub_release(&scratch);
    let artifact = panel_artifact(&scratch, &release);
    serving_curl(&scratch, &release);
    let (binary, _) = fake_binary(&scratch, "#!/bin/sh\nexit 0\n");
    // The right shape, the wrong sum: 64 zeroes are a SHA-256 digest and not this
    // file's.
    let sums = scratch.join("SHA256SUMS");
    write_file(
        &sums,
        &format!(
            "{}  mando-x86_64\n{}  mando-panel.tar.gz\n",
            sha256_of(&binary),
            "0".repeat(64)
        ),
        0o644,
    );
    assert_ne!(sha256_of(&artifact), "0".repeat(64));
    let published = published_installer(&scratch, "published/mando-installer.sh");
    let prefix = scratch.join("prefix");
    let args = staged_args(&prefix, &binary, &sums);

    let output = run_at(&published, &scratch, &as_args(&args), &[]);
    let report = format!("{}{}", stdout(&output), stderr(&output));
    assert!(
        output.status.success(),
        "a panel that fails its checksum is not a failed installation:\n{report}"
    );
    assert!(
        report.contains("no coincide") && report.contains("sin verificar"),
        "the summary must say what was refused and why:\n{report}"
    );
    assert!(
        !prefix.join("etc/omarchy").exists() && !prefix.join("share").exists(),
        "nothing unverified may be installed:\n{report}"
    );
    assert!(
        !scratch.join("omarchy.log").exists(),
        "the shell must not be told about a plugin that failed its checksum"
    );
    let entry = fs::read_to_string(prefix.join("etc/xdg/autostart/mando.desktop"))
        .expect("the autostart entry is installed");
    assert!(
        !entry.contains("--no-tray"),
        "with no panel the tray is the only icon:\n{entry}"
    );
    assert!(
        stdout(&output).contains("Prueba funcional superada."),
        "the installation itself is complete:\n{report}"
    );
}

#[test]
fn a_release_without_the_panel_artifact_keeps_the_installation_working() {
    // Red environment: `die` on a panel download moves a missing asset into "the
    // release v0.2.0 does not exist", which is false, and leaves the user with no
    // Mando at all because one optional file is not there.
    let scratch = Scratch::new("panel-404");
    scratch.prepare();
    omarchy_plugins(&scratch);
    omarchy(&scratch, 0);
    // A release that carries no panel: the stub `curl` answers 22 for it.
    let release = stub_release(&scratch);
    serving_curl(&scratch, &release);
    let (binary, _) = fake_binary(&scratch, "#!/bin/sh\nexit 0\n");
    let sums = sums_covering(
        &scratch,
        &[(&binary, "mando-x86_64"), (&binary, "mando-panel.tar.gz")],
    );
    let published = published_installer(&scratch, "published/mando-installer.sh");
    let prefix = scratch.join("prefix");
    let args = staged_args(&prefix, &binary, &sums);

    let output = run_at(&published, &scratch, &as_args(&args), &[]);
    let report = format!("{}{}", stdout(&output), stderr(&output));
    assert!(
        output.status.success(),
        "a missing artifact is not a failed installation:\n{report}"
    );
    assert!(
        report.contains("no se pudo descargar") || report.contains("no trae"),
        "one sentence says the panel is skipped:\n{report}"
    );
    assert!(
        !prefix.join("etc/omarchy").exists() && !prefix.join("share").exists(),
        "nothing of the panel may be installed:\n{report}"
    );
    let entry = fs::read_to_string(prefix.join("etc/xdg/autostart/mando.desktop"))
        .expect("the autostart entry is installed");
    assert!(
        !entry.contains("--no-tray"),
        "the tray stays the only icon:\n{entry}"
    );
}

#[test]
fn the_dry_run_plans_the_panel_download_of_a_published_installer() {
    // Red environment: a plan that stops at the point where the plugin is not
    // beside the script describes an installation nobody can preview, and the user
    // who runs `--dry-run` on Omarchy reads that the panel will not be installed.
    let scratch = Scratch::new("panel-plan-artifact");
    scratch.prepare();
    omarchy_plugins(&scratch);
    omarchy(&scratch, 0);
    let release = stub_release(&scratch);
    panel_artifact(&scratch, &release);
    serving_curl(&scratch, &release);
    let published = published_installer(&scratch, "published/mando-installer.sh");

    let output = run_at(
        &published,
        &scratch,
        &["--dry-run", "--version", "v9.9.9"],
        &[("XDG_DATA_HOME", &scratch.join("data").display().to_string())],
    );
    let report = stdout(&output);
    assert!(output.status.success(), "{report}\n{}", stderr(&output));
    assert!(
        report.contains("releases/download/v9.9.9/mando-panel.tar.gz"),
        "the plan must name the artifact it would download:\n{report}"
    );
    assert!(
        report.contains(&scratch.join("data/mando/mando-panel").display().to_string()),
        "the plan must name where the plugin would be unpacked:\n{report}"
    );
    assert!(
        report.contains("omarchy plugin enable mando.panel"),
        "the plan must name the command that puts it in the bar:\n{report}"
    );
    assert!(
        !scratch.join("curl.log").exists(),
        "the dry run downloaded something: {}",
        fs::read_to_string(scratch.join("curl.log")).unwrap_or_default()
    );
    assert!(
        !scratch.join("omarchy.log").exists()
            && !scratch.join("data").exists()
            && !scratch.join("config/omarchy/plugins/mando-panel").exists(),
        "the dry run wrote something"
    );
}

#[test]
fn the_panel_source_variable_still_decides_which_plugin_is_linked() {
    // Preserved behaviour: `MANDO_PANEL_SOURCE` is the documented override for a
    // plugin that lives somewhere else. Now that a missing plugin means "download
    // it from the release", an override that is ignored would silently install the
    // published copy instead of the tree the user pointed at.
    let scratch = Scratch::new("panel-source");
    scratch.prepare();
    omarchy_plugins(&scratch);
    omarchy(&scratch, 0);
    let release = stub_release(&scratch);
    let artifact = panel_artifact(&scratch, &release);
    serving_curl(&scratch, &release);
    let (binary, _) = fake_binary(&scratch, "#!/bin/sh\nexit 0\n");
    let sums = sums_covering(
        &scratch,
        &[(&binary, "mando-x86_64"), (&artifact, "mando-panel.tar.gz")],
    );
    // A copy of the plugin the user keeps somewhere else, with a file no tarball
    // could contain: the link says which one was installed.
    let source = scratch.join("mi-panel/mando-panel");
    copy_tree(
        &repository().join("packaging/omarchy-plugin/mando-panel"),
        &source,
    );
    write_file(&source.join("marcador.txt"), "esta copia\n", 0o644);
    let source_arg = source.display().to_string();
    let published = published_installer(&scratch, "published/mando-installer.sh");
    let prefix = scratch.join("prefix");
    let args = staged_args(&prefix, &binary, &sums);

    let output = run_at(
        &published,
        &scratch,
        &as_args(&args),
        &[("MANDO_PANEL_SOURCE", &source_arg)],
    );
    let report = stdout(&output);
    assert!(output.status.success(), "{report}\n{}", stderr(&output));
    assert_eq!(
        fs::read_link(prefix.join("etc/omarchy/plugins/mando-panel"))
            .expect("the panel must be a symlink"),
        source,
        "the override must win over the release's own copy"
    );
    assert!(
        !scratch.join("curl.log").exists(),
        "an override that exists must not download anything: {}",
        fs::read_to_string(scratch.join("curl.log")).unwrap_or_default()
    );
}

#[test]
fn a_panel_source_that_does_not_exist_installs_nothing_and_downloads_nothing() {
    // Red environment: fall back to the release when the variable names a missing
    // folder. The user asked for one specific copy; installing another one from the
    // network is not a fix, it is a surprise.
    let scratch = Scratch::new("panel-source-missing");
    scratch.prepare();
    omarchy_plugins(&scratch);
    omarchy(&scratch, 0);
    let release = stub_release(&scratch);
    let artifact = panel_artifact(&scratch, &release);
    serving_curl(&scratch, &release);
    let (binary, _) = fake_binary(&scratch, "#!/bin/sh\nexit 0\n");
    let sums = sums_covering(
        &scratch,
        &[(&binary, "mando-x86_64"), (&artifact, "mando-panel.tar.gz")],
    );
    let published = published_installer(&scratch, "published/mando-installer.sh");
    let prefix = scratch.join("prefix");
    let args = staged_args(&prefix, &binary, &sums);
    let missing = scratch.join("no-existe").display().to_string();

    let output = run_at(
        &published,
        &scratch,
        &as_args(&args),
        &[("MANDO_PANEL_SOURCE", &missing)],
    );
    let report = stdout(&output);
    assert!(
        output.status.success(),
        "a missing override is not a failed installation:\n{report}{}",
        stderr(&output)
    );
    assert!(
        report.contains("MANDO_PANEL_SOURCE"),
        "the sentence must name the variable to fix:\n{report}"
    );
    assert!(
        !scratch.join("curl.log").exists(),
        "nothing may be downloaded when the override is what did not exist"
    );
    assert!(
        !prefix.join("etc/omarchy").exists() && !prefix.join("share").exists(),
        "nothing of the panel may be installed"
    );
}

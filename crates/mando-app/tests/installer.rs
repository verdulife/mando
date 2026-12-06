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
    let mut command = scratch.between();
    command
        .arg(installer())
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
                .find(|candidate| candidate.is_file())
        });
        let found = found.unwrap_or_else(|| panic!("{name} must exist on this machine"));
        std::os::unix::fs::symlink(&found, directory.join(name))
            .unwrap_or_else(|error| panic!("symlink {name}: {error}"));
    }
    directory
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

    let unit = fs::read_to_string(prefix.join("etc/systemd/user/mando.service"))
        .expect("the user unit is installed");
    assert!(
        unit.contains(&format!(
            "ExecStart=\"{}/bin/mando\" serve",
            prefix.display()
        )),
        "{unit}"
    );
    assert!(unit.contains("WantedBy=default.target"), "{unit}");
    assert!(unit.contains("Restart=on-failure"), "{unit}");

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
    for path in [
        scratch.join("config/systemd/user/mando.service"),
        scratch.join("config/autostart/mando.desktop"),
    ] {
        assert!(
            report.contains(&path.display().to_string()),
            "missing «{}»:\n{report}",
            path.display()
        );
    }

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

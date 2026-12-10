//! Behaviour tests for `mando uninstall`.
//!
//! Every test drives the real binary and a staged installation under a scratch
//! directory: `--prefix` is the mode that never touches `/etc` or `/usr/local`, so
//! no test can remove a real file from this machine. The user paths — the config
//! directory, the layouts directory, the autostart entry — are redirected with
//! `HOME`, `XDG_CONFIG_HOME` and `XDG_DATA_HOME`, and every process a test starts is
//! killed by the handle that owns it.

#![cfg(target_os = "linux")]

use std::fs;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// How long a freshly started server may take to answer `/health`.
const STARTUP: Duration = Duration::from_secs(20);

fn binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_mando"))
}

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

/// A scratch tree outside the worktree, removed when the test ends.
struct Scratch {
    root: PathBuf,
}

impl Scratch {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "mando-uninstall-{label}-{}-{unique}",
            std::process::id()
        ));
        for directory in ["home", "config", "data", "runtime", "tmp", "bin"] {
            fs::create_dir_all(root.join(directory)).expect("create the scratch directory");
        }
        Self { root }
    }

    fn join(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }

    /// The environment of a session with no bus and no desktop.
    ///
    /// `bin/` comes first on `PATH`, so a fake `pkexec` or `sudo` written there is
    /// the one the command finds: no test can escalate for real.
    fn command(&self) -> Command {
        self.command_for(&binary())
    }

    /// The same environment, running `program`.
    fn command_for(&self, program: &Path) -> Command {
        let mut command = Command::new(program);
        command
            .env_clear()
            .env(
                "PATH",
                format!(
                    "{}:{}",
                    self.join("bin").display(),
                    std::env::var("PATH").unwrap_or_default()
                ),
            )
            .env("LC_ALL", "C.UTF-8")
            .env("HOME", self.join("home"))
            .env("XDG_CONFIG_HOME", self.join("config"))
            .env("XDG_DATA_HOME", self.join("data"))
            .env("XDG_RUNTIME_DIR", self.join("runtime"))
            .env("TMPDIR", self.join("tmp"))
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .current_dir(&self.root);
        command
    }

    fn run_uninstall(&self, args: &[&str]) -> Output {
        self.command()
            .arg("uninstall")
            .args(args)
            .output()
            .expect("the uninstall must run")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // A read-only directory would keep the cleanup from reaching the rest.
        let _ = fs::set_permissions(&self.root, fs::Permissions::from_mode(0o755));
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn write_file(path: &Path, contents: &str, mode: u32) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create the parent directory");
    }
    fs::write(path, contents).expect("write the scratch file");
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("set the file mode");
}

/// The four paths `install.sh --prefix` writes, in the same order it writes them:
/// the reference every test compares against.
fn installed_paths(prefix: &Path) -> Vec<PathBuf> {
    vec![
        prefix.join("bin/mando"),
        prefix.join("etc/udev/rules.d/60-mando-uinput.rules"),
        prefix.join("etc/modules-load.d/mando-uinput.conf"),
        prefix.join("etc/xdg/autostart/mando.desktop"),
    ]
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

/// Installs into `prefix` with the real `install.sh`, staged, so the tree the
/// uninstall has to undo is the one the installer really writes.
fn staged_install(scratch: &Scratch, prefix: &Path) {
    let binary = scratch.join("mando-fake");
    write_file(&binary, "#!/bin/sh\nexit 0\n", 0o755);
    let sums = scratch.join("SHA256SUMS");
    write_file(
        &sums,
        &format!("{}  mando-x86_64\n", sha256_of(&binary)),
        0o644,
    );
    let output = Command::new(bash())
        .arg(installer())
        .arg("--prefix")
        .arg(prefix)
        .args(["--version", "v9.9.9", "--binary"])
        .arg(&binary)
        .arg("--sums")
        .arg(&sums)
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("LC_ALL", "C.UTF-8")
        .env("HOME", scratch.join("home"))
        .env("XDG_CONFIG_HOME", scratch.join("config"))
        .env("TMPDIR", scratch.join("tmp"))
        .current_dir(&scratch.root)
        .output()
        .expect("the installer must run");
    assert!(
        output.status.success(),
        "{}\n{}",
        stdout(&output),
        String::from_utf8_lossy(&output.stderr)
    );
    for path in installed_paths(prefix) {
        assert!(
            path.is_file(),
            "the installer must write {}",
            path.display()
        );
    }
}

#[test]
fn removes_exactly_the_installers_paths_and_keeps_the_configuration() {
    // Red environment: uninstall anything that is not in the list `install.sh`
    // writes (a directory, a remembered path, a glob) and the sentinels of this
    // test disappear; leave one of the four behind and the install is half undone.
    let scratch = Scratch::new("paths");
    let prefix = scratch.join("prefix");
    staged_install(&scratch, &prefix);

    // Files the installer did NOT write, one next to each of its own, plus the
    // user's configuration.
    let sentinels = [
        prefix.join("bin/otro-programa"),
        prefix.join("etc/udev/rules.d/99-otro.rules"),
        prefix.join("etc/modules-load.d/uinput.conf"),
        prefix.join("etc/xdg/autostart/otro.desktop"),
        scratch.join("config/mando/config.toml"),
        scratch.join("data/mando/layouts/mio.json"),
    ];
    for sentinel in &sentinels {
        write_file(sentinel, "no tocar\n", 0o644);
    }

    // The dry run first: it must leave everything exactly as it is.
    let dry = scratch.run_uninstall(&["--prefix", &prefix.display().to_string(), "--dry-run"]);
    let report = stdout(&dry);
    assert!(dry.status.success(), "{report}\n{}", stderr(&dry));
    for path in installed_paths(&prefix) {
        assert!(
            report.contains(&path.display().to_string()),
            "the plan must name {}:\n{report}",
            path.display()
        );
        assert!(path.is_file(), "a dry run removes nothing");
    }

    let output = scratch.run_uninstall(&["--prefix", &prefix.display().to_string()]);
    let report = stdout(&output);
    assert!(output.status.success(), "{report}\n{}", stderr(&output));

    for path in installed_paths(&prefix) {
        assert!(!path.exists(), "{} must be gone:\n{report}", path.display());
        assert!(
            report.contains(&format!("borrado: {}", path.display())),
            "the summary must list what was removed ({}):\n{report}",
            path.display()
        );
    }
    for sentinel in &sentinels {
        assert_eq!(
            fs::read_to_string(sentinel).expect("the sentinel survives"),
            "no tocar\n",
            "{} must not be touched",
            sentinel.display()
        );
    }
    let kept = scratch.join("config/mando");
    assert!(
        report.contains(&format!("conservado: {}", kept.display())),
        "the summary must list what was left:\n{report}"
    );
    assert!(report.contains("--purge"), "{report}");
}

#[test]
fn a_second_uninstall_is_not_an_error_and_says_there_was_nothing_left() {
    // Red environment: fail when a target is missing, or when nothing at all is
    // installed, and undoing twice — or undoing a machine the installer never
    // touched — reports a failure for the state the user asked for.
    let scratch = Scratch::new("idempotent");
    let prefix = scratch.join("prefix");

    // Nothing installed at all: clean exit and a sentence that says so.
    let nothing = scratch.run_uninstall(&["--prefix", &prefix.display().to_string()]);
    let report = stdout(&nothing);
    assert!(nothing.status.success(), "{report}\n{}", stderr(&nothing));
    assert!(
        report.contains("Mando no está instalado en este equipo"),
        "{report}"
    );

    staged_install(&scratch, &prefix);
    let first = scratch.run_uninstall(&["--prefix", &prefix.display().to_string()]);
    assert!(first.status.success(), "{}", stderr(&first));

    let second = scratch.run_uninstall(&["--prefix", &prefix.display().to_string()]);
    let report = stdout(&second);
    assert!(
        second.status.success(),
        "a second uninstall must not fail:\n{report}\n{}",
        stderr(&second)
    );
    assert!(
        report.contains("Mando no está instalado en este equipo"),
        "the second run must say there was nothing left:\n{report}"
    );
}

#[test]
fn the_configuration_is_kept_unless_purged_and_the_purge_says_what_it_loses() {
    // Red environment: delete `~/.config/mando` by default (the user loses names,
    // remembered layouts and language on a command that promised to keep them), or
    // honour `--purge` silently, so a flag nobody read destroys the layouts the user
    // drew.
    let scratch = Scratch::new("purge");
    let prefix = scratch.join("prefix");
    staged_install(&scratch, &prefix);
    let config = scratch.join("config/mando/config.toml");
    let backup = scratch.join("config/mando/config.toml.v1.bak");
    let layout = scratch.join("data/mando/layouts/mio.json");
    write_file(&config, "version = 2\ndefault_layout = \"racing\"\n", 0o600);
    write_file(&backup, "default_layout = \"racing\"\n", 0o600);
    write_file(&layout, "{\"id\":\"mio\"}\n", 0o644);

    let kept = scratch.run_uninstall(&["--prefix", &prefix.display().to_string()]);
    assert!(kept.status.success(), "{}", stderr(&kept));
    assert!(config.is_file(), "the settings survive a plain uninstall");
    assert!(backup.is_file(), "the backup survives a plain uninstall");
    assert!(
        layout.is_file(),
        "the uploaded layouts survive a plain uninstall"
    );

    let lost = scratch.run_uninstall(&[
        "--prefix",
        &prefix.display().to_string(),
        "--purge",
        "--dry-run",
    ]);
    let report = stdout(&lost);
    assert!(lost.status.success(), "{report}\n{}", stderr(&lost));
    assert!(
        report.contains("Esto no se puede deshacer"),
        "the dry run must say what a purge loses:\n{report}"
    );
    assert!(config.is_file(), "a dry run removes nothing");

    let purged = scratch.run_uninstall(&["--prefix", &prefix.display().to_string(), "--purge"]);
    let report = stdout(&purged);
    assert!(purged.status.success(), "{report}\n{}", stderr(&purged));
    assert!(
        report.contains("Esto no se puede deshacer"),
        "the purge must say what it loses before losing it:\n{report}"
    );
    for path in [&config, &backup, &layout] {
        assert!(
            !path.exists(),
            "{} must be gone after --purge:\n{report}",
            path.display()
        );
    }
}

/// A server started by a test, killed by this handle whatever the test does.
struct Server {
    child: Child,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn free_port() -> u16 {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a free port");
    let port = listener.local_addr().expect("the bound address").port();
    drop(listener);
    port
}

/// One loopback request, no client crate.
fn get(port: u16, path: &str) -> Option<String> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_millis(500)).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("set a read timeout");
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: localhost:{port}\r\nConnection: close\r\n\r\n"
    )
    .ok()?;
    let mut raw = String::new();
    stream.read_to_string(&mut raw).ok()?;
    let (_, body) = raw.split_once("\r\n\r\n")?;
    Some(body.to_owned())
}

#[test]
fn a_running_server_is_stopped_before_its_binary_is_removed() {
    // Red environment: unlink the binary and leave the server running. It keeps
    // serving from the deleted inode with its tray icon and its `mando.local`
    // record, and nothing tells the user that the thing they meant to remove is
    // still there. `SIGKILL` instead of `SIGTERM` also reddens this: the graceful
    // path is what withdraws the published name.
    let scratch = Scratch::new("running");
    let prefix = scratch.join("prefix");
    staged_install(&scratch, &prefix);
    // The real binary, at the path the installer would have written it to.
    fs::copy(binary(), prefix.join("bin/mando")).expect("copy the real binary");
    fs::set_permissions(prefix.join("bin/mando"), fs::Permissions::from_mode(0o755))
        .expect("make the copy executable");

    let port = free_port();
    let child = scratch
        .command_for(&prefix.join("bin/mando"))
        .arg("serve")
        .args(["--port", &port.to_string()])
        .env("MANDO_LOG", "info")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the server must start");
    let mut server = Server { child };

    let deadline = Instant::now() + STARTUP;
    loop {
        if get(port, "/health").is_some_and(|body| body.contains("\"protocol\"")) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the server never answered /health"
        );
        std::thread::sleep(Duration::from_millis(100));
    }

    let output = scratch.run_uninstall(&["--prefix", &prefix.display().to_string()]);
    let report = stdout(&output);
    assert!(output.status.success(), "{report}\n{}", stderr(&output));
    assert!(
        report.contains("se le pide que se detenga"),
        "the summary must say the server was asked to stop:\n{report}"
    );
    assert!(
        report.contains(&format!("PID {}", server.child.id())),
        "the summary must name the process:\n{report}"
    );
    assert!(
        !prefix.join("bin/mando").exists(),
        "the binary is removed once the server is gone"
    );

    // The process really exits, and its port stops answering.
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(status) = server.child.try_wait().expect("poll the server") {
            break status;
        }
        assert!(
            Instant::now() < deadline,
            "the server ignored SIGTERM and is still running"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(
        status.success(),
        "SIGTERM must run the graceful shutdown, not kill the process: {status:?}"
    );
    assert!(
        get(port, "/health").is_none(),
        "the port must stop answering after the uninstall"
    );
}

#[test]
fn an_uninstall_asks_for_privileges_once_and_only_for_the_path_that_needs_it() {
    // Red environment: escalate for every path (the user is asked for a password to
    // delete files they own), escalate once per path (three prompts for one
    // command), or give up on the file that refused (the machine keeps a udev rule
    // for a program that is no longer installed).
    let scratch = Scratch::new("privileges");
    let prefix = scratch.join("prefix");
    for path in installed_paths(&prefix) {
        write_file(&path, "instalado\n", 0o644);
    }

    // One directory the test user cannot write to, so exactly one target refuses
    // the direct removal. The fake wrapper restores the mode and removes it, which
    // is what a real `rm` under `sudo` would do.
    let locked = prefix.join("etc/modules-load.d");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).expect("lock the directory");
    let refused = locked.join("mando-uinput.conf");

    let log = scratch.join("pkexec.log");
    write_file(
        &scratch.join("bin/pkexec"),
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> {log}\n\
             shift 3\n\
             for target in \"$@\"; do chmod u+w \"$(dirname \"$target\")\"; rm -f -- \"$target\"; done\n\
             exit 0\n",
            log = log.display()
        ),
        0o755,
    );

    let output = scratch.run_uninstall(&["--prefix", &prefix.display().to_string()]);
    let report = stdout(&output);
    assert!(output.status.success(), "{report}\n{}", stderr(&output));

    let calls: Vec<String> = fs::read_to_string(&log)
        .expect("the wrapper was called")
        .lines()
        .map(ToOwned::to_owned)
        .collect();
    assert_eq!(calls.len(), 1, "one single escalation: {calls:?}");
    assert!(
        calls[0].starts_with(&format!("rm -f -- {}", refused.display())),
        "only the path that refused goes through the wrapper: {calls:?}"
    );
    for path in installed_paths(&prefix) {
        assert!(!path.exists(), "{} must be gone:\n{report}", path.display());
    }
    // The locked directory is restored so the scratch tree can be removed.
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).expect("unlock the directory");
}

/// The plugin the installer links into the bar, in the staged tree.
fn panel_link(prefix: &Path) -> PathBuf {
    prefix.join("etc/omarchy/plugins/mando-panel")
}

/// A fake `omarchy` that records its arguments and answers `disable` with `status`.
fn shell(scratch: &Scratch, disable_status: i32) -> PathBuf {
    let log = scratch.join("omarchy.log");
    write_file(
        &scratch.join("bin/omarchy"),
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> {log}\n\
             case \"$*\" in\n  *disable*) exit {disable_status} ;;\nesac\nexit 0\n",
            log = log.display()
        ),
        0o755,
    );
    log
}

#[test]
fn the_panel_link_goes_and_the_shell_is_told_to_stop_drawing_it() {
    // Red environment: leave the link behind and the bar keeps a plugin whose
    // Mando is gone — the helmet is still there, and every click on it is a
    // sentence about a server that will not come back. Disable it through the
    // shell and then forget the link and the shell loads a path that does not
    // exist at the next rescan. Delete the directory instead of the link and the
    // checkout the link pointed at is gone with it.
    let scratch = Scratch::new("panel");
    let prefix = scratch.join("prefix");
    staged_install(&scratch, &prefix);
    let link = panel_link(&prefix);
    fs::create_dir_all(link.parent().expect("the plugin directory"))
        .expect("create the plugin directory");
    std::os::unix::fs::symlink(
        repository().join("packaging/omarchy-plugin/mando-panel"),
        &link,
    )
    .expect("link the plugin, as the installer does");
    let neighbour = link
        .parent()
        .expect("the plugin directory")
        .join("otro-panel");
    write_file(&neighbour, "no tocar\n", 0o644);
    let log = shell(&scratch, 0);

    let plan = scratch.run_uninstall(&["--prefix", &prefix.display().to_string(), "--dry-run"]);
    let report = stdout(&plan);
    assert!(plan.status.success(), "{report}\n{}", stderr(&plan));
    assert!(
        report.contains(&link.display().to_string()) && report.contains("omarchy plugin disable"),
        "the plan must name the link and the command that takes it out of the bar:\n{report}"
    );
    assert!(link.exists(), "a dry run removes nothing");

    let output = scratch.run_uninstall(&["--prefix", &prefix.display().to_string()]);
    let report = stdout(&output);
    assert!(output.status.success(), "{report}\n{}", stderr(&output));
    assert!(
        !link.exists(),
        "the link must be gone after the uninstall:\n{report}"
    );
    assert!(
        report.contains(&format!("borrado: {}", link.display())),
        "the summary must list the link among what it removed:\n{report}"
    );
    assert_eq!(
        fs::read_to_string(&log).expect("the shell must be asked"),
        "plugin disable mando.panel\n",
        "the shell's own command is the only honest way to take the plugin out of the bar"
    );
    assert_eq!(
        fs::read_to_string(&neighbour).expect("a plugin next to it is none of our business"),
        "no tocar\n",
        "only Mando's own link may be removed"
    );
    for path in installed_paths(&prefix) {
        assert!(!path.exists(), "{} must be gone", path.display());
    }

    let second = scratch.run_uninstall(&["--prefix", &prefix.display().to_string()]);
    let report = stdout(&second);
    assert!(second.status.success(), "{report}\n{}", stderr(&second));
    assert!(
        report.contains(&format!("no estaba: {}", link.display())),
        "a second run says the link was already gone:\n{report}"
    );
}

#[test]
fn a_shell_that_refuses_the_disable_does_not_keep_the_uninstall_from_finishing() {
    // Red environment: propagate the shell's failure and an uninstall that has
    // already deleted the binary reports a failure because a shell would not
    // update its own configuration; swallow it silently and the user is left
    // looking for a helmet that is still in the bar, with no sentence about it.
    let scratch = Scratch::new("panel-refused");
    let prefix = scratch.join("prefix");
    let link = panel_link(&prefix);
    fs::create_dir_all(link.parent().expect("the plugin directory"))
        .expect("create the plugin directory");
    std::os::unix::fs::symlink(
        repository().join("packaging/omarchy-plugin/mando-panel"),
        &link,
    )
    .expect("link the plugin, as the installer does");
    shell(&scratch, 1);

    let output = scratch.run_uninstall(&["--prefix", &prefix.display().to_string()]);
    let report = stdout(&output);
    assert!(
        output.status.success(),
        "the link is gone, which is what this command promised:\n{report}\n{}",
        stderr(&output)
    );
    assert!(!link.exists(), "{report}");
    assert!(
        report.contains("no ha aceptado"),
        "the refusal must be said out loud, with what is left behind:\n{report}"
    );
}

#[test]
fn an_uninstall_without_omarchy_removes_the_link_and_asks_nothing() {
    // Red environment: run the shell's command without asking whether it exists
    // and an uninstall on a machine that never had Omarchy dies on «command not
    // found» with the plugin still linked.
    let scratch = Scratch::new("panel-no-shell");
    let prefix = scratch.join("prefix");
    let link = panel_link(&prefix);
    fs::create_dir_all(link.parent().expect("the plugin directory"))
        .expect("create the plugin directory");
    std::os::unix::fs::symlink(
        repository().join("packaging/omarchy-plugin/mando-panel"),
        &link,
    )
    .expect("link the plugin, as the installer does");

    // A `PATH` with no `omarchy` anywhere: the fake directory is empty and the
    // machine's own PATH, which has one, is not used.
    let output = scratch
        .command()
        .env("PATH", scratch.join("bin"))
        .arg("uninstall")
        .args(["--prefix", &prefix.display().to_string()])
        .output()
        .expect("the uninstall must run");
    let report = stdout(&output);
    assert!(output.status.success(), "{report}\n{}", stderr(&output));
    assert!(
        !link.exists(),
        "the link is removed without a shell:\n{report}"
    );
    assert!(
        report.contains("no hay «omarchy»"),
        "the summary must say the shell was not there and what that means:\n{report}"
    );
}

/// The plugin the installer unpacks when it comes from the release, in a staged
/// tree. It is a directory, which is why it needs a rule of its own.
fn panel_copy(prefix: &Path) -> PathBuf {
    prefix.join("share/mando/mando-panel")
}

/// The copy as `install.sh` leaves it: a plugin folder with something inside a
/// subdirectory, so "removed with its contents" is observable.
fn unpack_panel_copy(prefix: &Path) {
    let copy = panel_copy(prefix);
    write_file(
        &copy.join("manifest.json"),
        "{\"schemaVersion\": 1, \"id\": \"mando.panel\"}\n",
        0o644,
    );
    write_file(&copy.join("Panel.qml"), "import QtQuick\n", 0o644);
    write_file(&copy.join("i18n/es.json"), "{}\n", 0o644);
}

#[test]
fn the_unpacked_panel_copy_goes_with_its_contents_and_the_summary_names_it() {
    // Red environment: leave it behind and a machine that installed from the
    // release keeps a plugin folder nobody owns after the uninstall says it undid
    // everything; remove it as a file and the directory survives with its
    // contents; remove `share/mando` instead and the sibling of a foreign program
    // goes with it. The copy is a tree, so it is the one target that has to be
    // removed recursively — and the only one.
    let scratch = Scratch::new("panel-copy");
    let prefix = scratch.join("prefix");
    staged_install(&scratch, &prefix);
    unpack_panel_copy(&prefix);
    let copy = panel_copy(&prefix);
    let sibling = copy
        .parent()
        .expect("the directory the installer unpacks into")
        .join("otra-cosa");
    write_file(&sibling, "no tocar\n", 0o644);

    let plan = scratch.run_uninstall(&["--prefix", &prefix.display().to_string(), "--dry-run"]);
    let report = stdout(&plan);
    assert!(plan.status.success(), "{report}\n{}", stderr(&plan));
    assert!(
        report.contains(&copy.display().to_string()),
        "the plan must name the copy it would remove:\n{report}"
    );
    assert!(
        report.contains("con todo su contenido"),
        "the plan must say the copy goes with its contents:\n{report}"
    );
    assert!(
        copy.join("manifest.json").is_file(),
        "a dry run removes nothing:\n{report}"
    );

    let output = scratch.run_uninstall(&["--prefix", &prefix.display().to_string()]);
    let report = stdout(&output);
    assert!(output.status.success(), "{report}\n{}", stderr(&output));
    assert!(
        !copy.exists(),
        "the copy must be gone, contents and all:\n{report}"
    );
    assert!(
        report.contains(&format!("borrado: {}", copy.display())),
        "the summary must list the copy among what it removed:\n{report}"
    );
    assert_eq!(
        fs::read_to_string(&sibling).expect("a sibling is none of our business"),
        "no tocar\n",
        "only the copy may be removed, never the directory it lives in"
    );

    let second = scratch.run_uninstall(&["--prefix", &prefix.display().to_string()]);
    let report = stdout(&second);
    assert!(second.status.success(), "{report}\n{}", stderr(&second));
    assert!(
        report.contains(&format!("no estaba: {}", copy.display())),
        "a second run says the copy was already gone:\n{report}"
    );
}

#[test]
fn the_layout_catalogue_next_to_the_copy_is_the_users_and_survives() {
    // Red environment: remove `…/mando` instead of `…/mando/mando-panel` and every
    // layout the user created goes with the plugin they never asked to lose. The
    // two are siblings under the same directory, which is exactly why the fence
    // is about a path, not about a tree that happens to contain something.
    let scratch = Scratch::new("panel-copy-layouts");
    // `--prefix` and `XDG_DATA_HOME` chosen so the copy and the catalogue land in
    // the same `share/mando`, as they do on a real machine under
    // `~/.local/share/mando`.
    let prefix = scratch.join("raiz");
    staged_install(&scratch, &prefix);
    let data = prefix.join("share");
    unpack_panel_copy(&prefix);
    let copy = panel_copy(&prefix);
    let layouts = data.join("mando/layouts");
    write_file(&layouts.join("mio.json"), "{\"mio\": true}\n", 0o644);
    // A layout the user shared, and the icon the tray published: neither is the
    // installer's.
    let icon = data.join("icons/hicolor/scalable/apps/mando-symbolic.svg");
    write_file(&icon, "<svg/>\n", 0o644);

    let output = scratch
        .command()
        .env("XDG_DATA_HOME", &data)
        .arg("uninstall")
        .args(["--prefix", &prefix.display().to_string()])
        .output()
        .expect("the uninstall must run");
    let report = stdout(&output);
    assert!(output.status.success(), "{report}\n{}", stderr(&output));
    assert!(!copy.exists(), "the copy must be gone:\n{report}");
    assert_eq!(
        fs::read_to_string(layouts.join("mio.json")).expect("the layout survives"),
        "{\"mio\": true}\n",
        "the layouts the user created are theirs, not the installer's"
    );
    assert!(
        data.join("mando").is_dir(),
        "the directory the copy lived in may not be removed as a whole:\n{report}"
    );
    assert_eq!(
        fs::read_to_string(&icon).expect("the tray's icon survives"),
        "<svg/>\n",
        "nothing of the user's data directory goes with the panel"
    );
    assert!(
        report.contains(&format!("conservado: {}", layouts.display())),
        "the summary must say the catalogue was kept:\n{report}"
    );

    let second = scratch
        .command()
        .env("XDG_DATA_HOME", &data)
        .arg("uninstall")
        .args(["--prefix", &prefix.display().to_string()])
        .output()
        .expect("the second uninstall must run");
    assert!(second.status.success(), "{}", stdout(&second));

    // And the system path is the one the docs name: with no `XDG_DATA_HOME` it is
    // `~/.local/share/mando/mando-panel`, which the dry run has to print.
    let system = scratch
        .command()
        .env_remove("XDG_DATA_HOME")
        .arg("uninstall")
        .arg("--dry-run")
        .output()
        .expect("the dry run must run");
    let report = stdout(&system);
    assert!(system.status.success(), "{report}\n{}", stderr(&system));
    assert!(
        report.contains(
            &scratch
                .join("home/.local/share/mando/mando-panel")
                .display()
                .to_string()
        ),
        "the system copy lives under the data home, and the plan must name it:\n{report}"
    );
    // With the variable set, that is the directory the copy is looked for in.
    let data_home = scratch
        .command()
        .arg("uninstall")
        .arg("--dry-run")
        .output()
        .expect("the dry run must run");
    assert!(
        stdout(&data_home).contains(&scratch.join("data/mando/mando-panel").display().to_string()),
        "`XDG_DATA_HOME` decides where the copy is:\n{}",
        stdout(&data_home)
    );
}

#[test]
fn a_symlink_where_the_copy_goes_is_refused_and_not_followed() {
    // Red environment: follow the link and a recursive delete removes the tree it
    // points at — the one thing a maintenance command must never do — and blaming
    // the link on something else leaves the user with a plugin folder that comes
    // back after every install. It is refused, said out loud, and the run is not
    // complete while it is there.
    let scratch = Scratch::new("panel-copy-link");
    let prefix = scratch.join("prefix");
    staged_install(&scratch, &prefix);
    let precious = scratch.join("precioso");
    write_file(&precious.join("tesoro.txt"), "no se toca\n", 0o644);
    let copy = panel_copy(&prefix);
    fs::create_dir_all(copy.parent().expect("the directory to unpack into"))
        .expect("create the installer's directory");
    std::os::unix::fs::symlink(&precious, &copy).expect("a link in the copy's place");

    let output = scratch.run_uninstall(&["--prefix", &prefix.display().to_string()]);
    let report = format!("{}{}", stdout(&output), stderr(&output));
    assert!(
        !output.status.success(),
        "a link where the copy goes is refused, so the run is not complete:\n{report}"
    );
    assert!(
        report.contains(&format!("no se ha borrado: {}", copy.display())),
        "the refusal must name what it did not remove:\n{report}"
    );
    assert_eq!(
        fs::read_to_string(precious.join("tesoro.txt")).expect("the link's target is untouched"),
        "no se toca\n",
        "a recursive delete must never leave our tree through a link"
    );
    assert!(
        copy.symlink_metadata().is_ok(),
        "the link is left where it is:\n{report}"
    );
    for path in installed_paths(&prefix) {
        assert!(
            !path.exists(),
            "the rest of the uninstall still finishes: {} must be gone",
            path.display()
        );
    }
}

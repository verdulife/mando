//! Whether a firewall on this machine lets a phone reach the port Mando serves.
//!
//! The defect this answers was lived: the panel said the server was online, the
//! phone loaded the page and could not open the socket, and the cause was `ufw`
//! dropping 7355 because nothing had ever allowed it. ADR 0004 promises the
//! installer opens the port; `mando doctor` and the settings modal are the two
//! places that report what the machine actually does with it.
//!
//! Everything here is read-only and runs without a shell and without privileges.
//! `ufw` is asked for its status when that is readable and otherwise for the two
//! files it keeps its state in; `firewalld` is asked over its own client. Nothing
//! here writes, reloads or escalates: opening the port belongs to the installer
//! and to `mando doctor --fix-firewall`.
//!
//! The fourth answer, [`PortAccess::Unknown`], exists because an unprivileged read
//! cannot always see the rules — a stock `ufw` keeps `/etc/ufw/user.rules` at mode
//! 0640 — and neither "allowed" nor "not allowed" would be true there. Saying so
//! is not the same as claiming the port is open.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The file `ufw` records whether it is enabled in.
pub const UFW_CONF: &str = "/etc/ufw/ufw.conf";

/// The file `ufw` compiles the IPv4 rules of this machine into.
///
/// `user6.rules` is deliberately not read: the panel hands out an IPv4 address and
/// that is the path a phone takes.
pub const UFW_RULES: &str = "/etc/ufw/user.rules";

/// Where every distribution puts the administration programs, searched after
/// `PATH` because a desktop session or an `AppImage` does not always carry them.
pub const SYSTEM_DIRECTORIES: [&str; 4] = ["/usr/bin", "/bin", "/usr/sbin", "/sbin"];

/// The words `ufw` prints in the action column of its rule table.
const ACTIONS: [&str; 4] = ["ALLOW", "LIMIT", "DENY", "REJECT"];

/// The packet filters Mando knows how to ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Firewall {
    /// The default front end on Ubuntu and Debian.
    Ufw,
    /// The default on Fedora, RHEL, Arch and openSUSE.
    Firewalld,
}

impl Firewall {
    /// The name the user knows this firewall by.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Ufw => "ufw",
            Self::Firewalld => "firewalld",
        }
    }

    /// The exact command that allows `port`, as the user would type it.
    ///
    /// `sudo` and not `pkexec`: this string is meant to be copied into a terminal by
    /// a person. `firewalld` needs both halves — the permanent rule and the reload
    /// that makes it current — so the pair goes on one line and copies as one.
    #[must_use]
    pub fn allow_command(self, port: u16) -> String {
        match self {
            Self::Ufw => format!("sudo ufw allow {port}/tcp"),
            Self::Firewalld => format!(
                "sudo firewall-cmd --permanent --add-port={port}/tcp && sudo firewall-cmd --reload"
            ),
        }
    }
}

/// What a firewall does with the port Mando serves on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PortAccess {
    /// No packet filter is active, or neither of the two supported ones is
    /// installed. The port is not filtered, so it is not claimed to be "allowed".
    NoFirewall,
    /// A firewall is active and it lets the port in.
    Allowed {
        /// The firewall that answered.
        firewall: Firewall,
    },
    /// A firewall is active and the phone cannot reach the port.
    Blocked {
        /// The firewall that answered.
        firewall: Firewall,
    },
    /// A firewall is active and its rules could not be read without privileges.
    Unknown {
        /// The firewall whose rules could not be read.
        firewall: Firewall,
        /// Why the rules could not be read, in the user's language.
        reason: String,
    },
}

impl PortAccess {
    /// The state as one word, which is what the panel switches on.
    #[must_use]
    pub const fn state(&self) -> &'static str {
        match self {
            Self::NoFirewall => "none",
            Self::Allowed { .. } => "allowed",
            Self::Blocked { .. } => "blocked",
            Self::Unknown { .. } => "unknown",
        }
    }

    /// The firewall that answered, if any did.
    #[must_use]
    pub const fn firewall(&self) -> Option<Firewall> {
        match self {
            Self::NoFirewall => None,
            Self::Allowed { firewall }
            | Self::Blocked { firewall }
            | Self::Unknown { firewall, .. } => Some(*firewall),
        }
    }

    /// The command that allows `port`, when running one would help.
    ///
    /// `unknown` still offers it: an `ufw allow` for a rule that already exists is a
    /// no-op, so the worst case of offering it is a line that says the rule was
    /// already there.
    #[must_use]
    pub fn command(&self, port: u16) -> Option<String> {
        match self {
            Self::NoFirewall | Self::Allowed { .. } => None,
            Self::Blocked { firewall } | Self::Unknown { firewall, .. } => {
                Some(firewall.allow_command(port))
            }
        }
    }

    /// Whether a phone is being kept out right now.
    #[must_use]
    pub const fn is_blocking(&self) -> bool {
        matches!(self, Self::Blocked { .. })
    }
}

/// The whole answer of one read-only command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// Whether it exited zero.
    pub success: bool,
    /// What it wrote on standard output.
    pub stdout: String,
    /// What it wrote on standard error, kept for the failure detail.
    pub stderr: String,
}

impl Answer {
    /// A command that exited zero.
    #[must_use]
    pub fn succeeded(stdout: impl Into<String>) -> Self {
        Self {
            success: true,
            stdout: stdout.into(),
            stderr: String::new(),
        }
    }

    /// A command that did not, or that could not be started at all.
    #[must_use]
    pub fn failed(stderr: impl Into<String>) -> Self {
        Self {
            success: false,
            stdout: String::new(),
            stderr: stderr.into(),
        }
    }
}

/// What [`probe`] needs from the machine.
///
/// Injected so that no suite ever spawns the real `ufw`, and so a test can state a
/// machine that has no firewall at all without having to configure one.
pub trait Machine: std::fmt::Debug + Send + Sync {
    /// Whether `program` is installed.
    fn has(&self, program: &str) -> bool;
    /// Runs a read-only command, without a shell.
    fn run(&self, program: &str, args: &[&str]) -> Answer;
    /// Reads a file, [`None`] when it cannot be read.
    fn read(&self, path: &str) -> Option<String>;
}

/// The real machine: it spawns the programs and reads the files.
#[derive(Debug, Clone, Copy, Default)]
pub struct System;

impl Machine for System {
    fn has(&self, program: &str) -> bool {
        resolve(program).is_some()
    }

    fn run(&self, program: &str, args: &[&str]) -> Answer {
        let Some(path) = resolve(program) else {
            return Answer::failed(format!("no se encontró «{program}» en el sistema"));
        };
        match Command::new(path).args(args).output() {
            Ok(output) => Answer {
                success: output.status.success(),
                stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            },
            Err(error) => Answer::failed(format!("no se pudo ejecutar «{program}»: {error}")),
        }
    }

    fn read(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }
}

/// The absolute path of `program`, through `PATH` and then the system directories.
fn resolve(program: &str) -> Option<PathBuf> {
    let from_path = std::env::var_os("PATH").map(|value| std::env::split_paths(&value).collect());
    let from_path: Vec<PathBuf> = from_path.unwrap_or_default();
    from_path
        .iter()
        .map(|directory| directory.join(program))
        .chain(
            SYSTEM_DIRECTORIES
                .iter()
                .map(|directory| Path::new(directory).join(program)),
        )
        .find(|candidate| candidate.is_file())
}

/// Asks the machine what it does with `port`.
#[must_use]
pub fn probe(machine: &dyn Machine, port: u16) -> PortAccess {
    // An active filter wins over an installed one: a machine with `ufw` disabled and
    // `firewalld` running is filtered by `firewalld`. `ufw` wins a tie because two
    // packet filters cannot both own the input chain.
    let ufw = machine.has("ufw").then(|| ufw_access(machine, port));
    let firewalld = machine
        .has("firewall-cmd")
        .then(|| firewalld_access(machine, port));
    match (ufw.flatten(), firewalld.flatten()) {
        (Some(access), _) | (None, Some(access)) => access,
        (None, None) => PortAccess::NoFirewall,
    }
}

/// What `ufw` does with `port`, or [`None`] when it is not the active filter.
fn ufw_access(machine: &dyn Machine, port: u16) -> Option<PortAccess> {
    let status = machine.run("ufw", &["status"]);
    if status.success {
        if !status_is_active(&status.stdout) {
            return None;
        }
        return Some(access_for(
            Firewall::Ufw,
            status_allows(&status.stdout, port),
        ));
    }

    // Without root `ufw status` refuses to read anything ("ERROR: You need to be
    // root to run this script"), so the configuration answers instead: the first
    // file says whether the filter is enabled, the second carries the rules. The
    // installer and `--fix-firewall` run as root and are not affected by this path.
    let Some(conf) = machine.read(UFW_CONF) else {
        return Some(PortAccess::Unknown {
            firewall: Firewall::Ufw,
            reason: format!("no se pudo leer {UFW_CONF}"),
        });
    };
    if !conf_is_enabled(&conf) {
        return None;
    }
    let Some(rules) = machine.read(UFW_RULES) else {
        return Some(PortAccess::Unknown {
            firewall: Firewall::Ufw,
            reason: format!("{UFW_RULES} no es legible sin privilegios"),
        });
    };
    Some(access_for(Firewall::Ufw, rules_allow(&rules, port)))
}

/// What `firewalld` does with `port`, or [`None`] when it is not running.
fn firewalld_access(machine: &dyn Machine, port: u16) -> Option<PortAccess> {
    let state = machine.run("firewall-cmd", &["--state"]);
    // A stopped daemon answers "not running" and exits non-zero; either way there is
    // no filter of its own to answer for.
    if !state.success || !state.stdout.trim().eq_ignore_ascii_case("running") {
        return None;
    }
    let query = format!("--query-port={port}/tcp");
    let answer = machine.run("firewall-cmd", &[query.as_str()]);
    let said = answer.stdout.trim();
    if said.eq_ignore_ascii_case("yes") {
        return Some(access_for(Firewall::Firewalld, true));
    }
    if said.eq_ignore_ascii_case("no") {
        return Some(access_for(Firewall::Firewalld, false));
    }
    // `firewall-cmd` refuses a read over D-Bus without authorisation on some
    // machines: an empty answer is not a "no".
    Some(PortAccess::Unknown {
        firewall: Firewall::Firewalld,
        reason: String::from("firewall-cmd no contestó si el puerto está permitido"),
    })
}

/// The state one firewall's answer implies.
const fn access_for(firewall: Firewall, allowed: bool) -> PortAccess {
    if allowed {
        PortAccess::Allowed { firewall }
    } else {
        PortAccess::Blocked { firewall }
    }
}

/// Whether the output of `ufw status` says the filter is running.
fn status_is_active(stdout: &str) -> bool {
    stdout
        .lines()
        .any(|line| line.trim().eq_ignore_ascii_case("Status: active"))
}

/// Whether one row of the `ufw status` table allows `port` in.
///
/// The table reads `7355/tcp   ALLOW   Anywhere`: the destination comes first and
/// the action is a word of [`ACTIONS`], which is what tells the columns apart.
fn status_allows(stdout: &str, port: u16) -> bool {
    stdout.lines().any(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some(index) = words.iter().position(|word| ACTIONS.contains(word)) else {
            return false;
        };
        if index == 0 {
            return false;
        }
        let action = words[index];
        if action != "ALLOW" && action != "LIMIT" {
            return false;
        }
        // `ALLOW FWD` forwards traffic through the box; it does not let a phone
        // reach a port on it.
        if words.get(index + 1) == Some(&"FWD") {
            return false;
        }
        destination_covers(&words[..index].join(" "), port)
    })
}

/// Whether the destination column of one rule covers `port` over TCP.
fn destination_covers(destination: &str, port: u16) -> bool {
    // "(v6)" and any other parenthesised note belong to the address family.
    let first = destination.split_whitespace().next().unwrap_or_default();
    let (ports, protocol) = match first.split_once('/') {
        Some((ports, protocol)) => (ports, Some(protocol)),
        None => (first, None),
    };
    // A destination without a protocol covers both; anything that is not TCP does
    // not cover the webapp's port.
    if protocol.is_some_and(|protocol| protocol != "tcp") {
        return false;
    }
    port_in(ports, port)
}

/// Whether `spec` — a port or a `from:to` range — covers `port`.
fn port_in(spec: &str, port: u16) -> bool {
    if let Some((from, to)) = spec.split_once(':') {
        return match (from.parse::<u16>(), to.parse::<u16>()) {
            (Ok(from), Ok(to)) => (from..=to).contains(&port),
            _ => false,
        };
    }
    spec.parse::<u16>() == Ok(port)
}

/// Whether `/etc/ufw/ufw.conf` says the filter starts with the machine.
fn conf_is_enabled(conf: &str) -> bool {
    conf.lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .any(|(key, value)| {
            key.trim().eq_ignore_ascii_case("ENABLED") && value.trim().eq_ignore_ascii_case("yes")
        })
}

/// Whether one `### tuple ###` line of `/etc/ufw/user.rules` allows `port` in.
///
/// The line reads `### tuple ### allow tcp 7355 0.0.0.0/0 any 0.0.0.0/0 in`:
/// action, protocol, destination port, then the addresses and the direction.
fn rules_allow(rules: &str, port: u16) -> bool {
    rules.lines().any(|line| {
        let Some(rest) = line.trim().strip_prefix("### tuple ###") else {
            return false;
        };
        let words: Vec<&str> = rest.split_whitespace().collect();
        let [action, protocol, destination, ..] = words.as_slice() else {
            return false;
        };
        (*action == "allow" || *action == "limit")
            && (*protocol == "tcp" || *protocol == "any")
            && port_in(destination, port)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// A machine whose programs and files a test writes out in full.
    ///
    /// Answers are keyed by the exact command line — `ufw status`,
    /// `firewall-cmd --query-port=7355/tcp` — so one program can answer two
    /// different questions, which is the whole point of asking `firewalld` twice.
    #[derive(Debug, Default, Clone)]
    struct Fake {
        installed: Vec<String>,
        answers: BTreeMap<String, Answer>,
        files: BTreeMap<&'static str, String>,
    }

    impl Fake {
        fn with(mut self, call: &str, answer: Answer) -> Self {
            let program = call.split_whitespace().next().unwrap_or_default();
            if !self.installed.iter().any(|known| known == program) {
                self.installed.push(program.to_owned());
            }
            self.answers.insert(call.to_owned(), answer);
            self
        }

        fn file(mut self, path: &'static str, content: &str) -> Self {
            self.files.insert(path, content.to_owned());
            self
        }
    }

    impl Machine for Fake {
        fn has(&self, program: &str) -> bool {
            self.installed.iter().any(|known| known == program)
        }

        fn run(&self, program: &str, args: &[&str]) -> Answer {
            let call = format!("{program} {}", args.join(" "))
                .trim_end()
                .to_owned();
            self.answers
                .get(&call)
                .cloned()
                .unwrap_or_else(|| Answer::failed(format!("no se encontró «{call}»")))
        }

        fn read(&self, path: &str) -> Option<String> {
            self.files.get(path).cloned()
        }
    }

    const ACTIVE: &str = "Status: active\n\nTo                         Action      From\n\
                          --                         ------      ----\n\
                          22/tcp                     ALLOW       Anywhere\n";

    #[test]
    fn an_active_ufw_that_allows_the_port_is_allowed() {
        // Red if the rule table is not read: the machine that was fixed would keep
        // reporting the port as closed, and the user would run the command again.
        let machine = Fake::default().with(
            "ufw status",
            Answer::succeeded(format!(
                "{ACTIVE}7355/tcp                   ALLOW       Anywhere\n"
            )),
        );
        assert_eq!(
            probe(&machine, 7355),
            PortAccess::Allowed {
                firewall: Firewall::Ufw
            }
        );
    }

    #[test]
    fn an_active_ufw_without_the_rule_is_blocked_and_offers_the_command() {
        // Red if a closed port is reported as open: the defect this whole task
        // closes is exactly a phone that cannot reach the socket.
        let machine = Fake::default().with("ufw status", Answer::succeeded(ACTIVE));
        let access = probe(&machine, 7355);
        assert_eq!(
            access,
            PortAccess::Blocked {
                firewall: Firewall::Ufw
            }
        );
        assert_eq!(
            access.command(7355).as_deref(),
            Some("sudo ufw allow 7355/tcp")
        );
        assert!(access.is_blocking());
    }

    #[test]
    fn a_disabled_ufw_is_no_firewall_not_an_open_port() {
        // Red if "ufw is installed" is mistaken for "ufw filters": the panel would
        // then claim the port is allowed although nothing is checking it.
        let machine = Fake::default().with("ufw status", Answer::succeeded("Status: inactive\n"));
        assert_eq!(probe(&machine, 7355), PortAccess::NoFirewall);
    }

    #[test]
    fn without_ufw_status_the_configuration_files_answer() {
        // Red environment: a stock Ubuntu, where `ufw status` refuses to run for a
        // normal user (mode 0640 on the rules file). Without this path the panel
        // would say "no firewall" on the machine that has one.
        let machine = Fake::default()
            .with(
                "ufw status",
                Answer::failed("ERROR: You need to be root to run this script\n"),
            )
            .file(UFW_CONF, "# /etc/ufw/ufw.conf\nENABLED=yes\nLOGLEVEL=low\n")
            .file(
                UFW_RULES,
                "*filter\n### RULES ###\n### tuple ### allow tcp 7355 0.0.0.0/0 any 0.0.0.0/0 in\n",
            );
        assert_eq!(
            probe(&machine, 7355),
            PortAccess::Allowed {
                firewall: Firewall::Ufw
            }
        );
    }

    #[test]
    fn an_ufw_enabled_with_unreadable_rules_is_unknown() {
        // Red if an unreadable rules file is reported as blocked: the panel would
        // push a command the user does not need, and as allowed it would promise a
        // port nobody checked.
        let machine = Fake::default()
            .with(
                "ufw status",
                Answer::failed("ERROR: You need to be root to run this script\n"),
            )
            .file(UFW_CONF, "ENABLED=yes\n");
        let access = probe(&machine, 7355);
        assert_eq!(access.state(), "unknown");
        assert_eq!(access.firewall(), Some(Firewall::Ufw));
        assert!(
            access.command(7355).is_some(),
            "an unknown state still offers the command"
        );
        assert!(!access.is_blocking());
    }

    #[test]
    fn a_udp_rule_and_another_port_do_not_allow_the_port() {
        // Red if the match ignores the protocol or the port: `7355/udp` would read
        // as an allowed TCP port and the phone would still be dropped.
        let table = "Status: active\n\
                     22/tcp     ALLOW   Anywhere\n\
                     5353/udp   ALLOW   Anywhere\n\
                     7355/udp   ALLOW   Anywhere\n\
                     7356/tcp   ALLOW   Anywhere\n";
        assert!(!status_allows(table, 7355));
        // A port that arrives without a protocol covers both, and a range covers
        // what it spans.
        assert!(status_allows(
            "Status: active\n7355       ALLOW   Anywhere\n",
            7355
        ));
        assert!(status_allows(
            "Status: active\n7350:7360/tcp   ALLOW   Anywhere\n",
            7355
        ));
    }

    #[test]
    fn firewalld_answers_yes_no_or_nothing_without_escalating() {
        // Red if an empty answer is read as "no" (a polkit refusal would push a
        // command nobody needs) or if `--state` is not asked first (a stopped
        // daemon would be reported as an active firewall).
        let running = Fake::default()
            .with("firewall-cmd --state", Answer::succeeded("running\n"))
            .with(
                "firewall-cmd --query-port=7355/tcp",
                Answer::succeeded("yes\n"),
            );
        assert_eq!(
            probe(&running, 7355),
            PortAccess::Allowed {
                firewall: Firewall::Firewalld
            }
        );
        let blocked = running.clone().with(
            "firewall-cmd --query-port=7355/tcp",
            Answer::succeeded("no\n"),
        );
        assert_eq!(
            probe(&blocked, 7355),
            PortAccess::Blocked {
                firewall: Firewall::Firewalld
            }
        );
        let stopped = Fake::default().with("firewall-cmd --state", Answer::failed("not running\n"));
        assert_eq!(probe(&stopped, 7355), PortAccess::NoFirewall);
        let refused = Fake::default()
            .with("firewall-cmd --state", Answer::succeeded("running\n"))
            .with("firewall-cmd --query-port=7355/tcp", Answer::succeeded(""));
        assert_eq!(probe(&refused, 7355).state(), "unknown");
    }

    #[test]
    fn a_machine_with_neither_firewall_reports_no_firewall() {
        // Red if the probe invents a state for a machine that filters nothing: the
        // check must not fail, and must not claim the port is open because of a rule.
        let access = probe(&Fake::default(), 7355);
        assert_eq!(access, PortAccess::NoFirewall);
        assert_eq!(access.state(), "none");
        assert_eq!(access.command(7355), None);
        assert!(!access.is_blocking());
    }

    #[test]
    fn the_allow_command_is_the_one_the_user_copies() {
        // Red if the panel and the doctor print different commands for the same
        // firewall: one of the two would be wrong on the user's machine.
        assert_eq!(Firewall::Ufw.allow_command(7355), "sudo ufw allow 7355/tcp");
        assert_eq!(
            Firewall::Firewalld.allow_command(7355),
            "sudo firewall-cmd --permanent --add-port=7355/tcp && sudo firewall-cmd --reload"
        );
    }
}

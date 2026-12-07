//! The udev rule that makes `/dev/uinput` usable, and `mando doctor --fix-udev`.
//!
//! The two files under `packaging/` are the single source of truth: the
//! installer ships them verbatim and this binary embeds the same bytes, so the
//! shipped rule and the installed one can never drift apart.

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command as Process, Stdio};
use std::time::Duration;

/// The rule the installer ships and `--fix-udev` installs.
pub const RULES_CONTENT: &str = include_str!("../../../packaging/60-mando-uinput.rules");

/// The `modules-load.d` file that makes the kernel load `uinput` at boot.
pub const MODULE_CONTENT: &str = include_str!("../../../packaging/mando-uinput.conf");

/// Where the rule lives once installed.
pub const RULES_PATH: &str = "/etc/udev/rules.d/60-mando-uinput.rules";

/// Where the module file lives once installed.
pub const MODULE_PATH: &str = "/etc/modules-load.d/mando-uinput.conf";

/// The device node that must be writable for any virtual pad to exist.
///
/// One literal for the whole program: the panel's diagnosis reads the same constant
/// through `mando_server::diagnostics`, so a `doctor` that says the node is present
/// and a check that says it is missing can never describe two different files.
pub const DEVICE: &str = mando_server::diagnostics::UINPUT_DEVICE;

/// How many times the device is probed after applying, at most.
pub const PROBE_ATTEMPTS: u32 = 10;

/// How long the retry waits between attempts: nine waits, about two seconds.
pub const PROBE_INTERVAL: Duration = Duration::from_millis(200);

/// Where every distribution puts privileged wrappers, searched after `PATH`.
pub const WRAPPER_DIRECTORIES: [&str; 4] = ["/usr/bin", "/bin", "/usr/sbin", "/sbin"];

/// The privilege escalation wrapper the plan will use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Escalation {
    /// Preferred: polkit asks the desktop session for authorisation.
    Pkexec,
    /// Fallback for systems without polkit.
    Sudo,
}

impl Escalation {
    /// The program that asks for the password.
    pub const fn program(self) -> &'static str {
        match self {
            Self::Pkexec => "pkexec",
            Self::Sudo => "sudo",
        }
    }
}

/// A prepared command line. Nothing here touches the system until executed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
    /// The escalated program, `pkexec` or `sudo`.
    pub program: &'static str,
    /// The program it runs, followed by its arguments.
    pub args: Vec<String>,
    /// Bytes for its standard input, when the step installs a file.
    pub stdin: Option<&'static str>,
}

impl Invocation {
    /// The command as the user would type it.
    pub fn display(&self) -> String {
        format!("{} {}", self.program, self.args.join(" "))
    }
}

/// One step of the fix, with every command it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// What the step does, in the user's language.
    pub description: String,
    /// Commands it runs, in order.
    pub commands: Vec<Invocation>,
}

/// What `--fix-udev` would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    /// Nothing is missing: the device is writable and both files already match.
    NothingToDo,
    /// Install what is missing and reload udev.
    Apply {
        /// The wrapper every command goes through.
        escalation: Escalation,
        /// Whether the device already works before anything is installed.
        device_writable: bool,
        /// Exactly what runs, in order.
        steps: Vec<Step>,
    },
}

/// What the system looks like before deciding anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct State {
    /// Whether the current user can open [`DEVICE`] for writing.
    pub device_writable: bool,
    /// The files the fix would install and which of them already match.
    pub files: Files,
    /// The privilege wrappers reachable through `PATH`.
    pub wrappers: Wrappers,
}

/// The two files the fix installs, and whether they are already in place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Files {
    /// Whether the installed rules file already has the shipped content.
    pub rules: bool,
    /// Whether the installed module file already has the shipped content.
    pub module: bool,
}

/// The privilege wrappers found on this machine, which decides the preferred one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wrappers {
    /// `pkexec`, preferred because it asks the desktop session.
    pub pkexec: bool,
    /// `sudo`, the fallback for systems without polkit.
    pub sudo: bool,
}

/// Why the fix cannot be planned or applied.
#[derive(Debug)]
pub enum FixError {
    /// Neither `pkexec` nor `sudo` is installed, so nothing can be escalated.
    NoEscalation,
    /// One command of one step failed.
    Step {
        /// The step that failed, in the user's language.
        step: String,
        /// What the system reported.
        source: std::io::Error,
    },
}

impl std::fmt::Display for FixError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoEscalation => write!(
                formatter,
                "no hay «pkexec» ni «sudo»: sin uno de los dos no se puede instalar la regla udev; \
                 instala polkit («pkexec») o ejecuta el instalador como root"
            ),
            Self::Step { step, source } => write!(formatter, "falló el paso «{step}»: {source}"),
        }
    }
}

impl std::error::Error for FixError {}

/// Builds the plan for a given state. This is the only decision point.
pub fn plan(state: State) -> Result<Plan, FixError> {
    // A device that happens to be writable is not a machine that will work
    // after a reboot: the files are installed even then, so persistence never
    // depends on whatever made the node writable today.
    let missing_files = !state.files.rules || !state.files.module;
    if !missing_files && state.device_writable {
        return Ok(Plan::NothingToDo);
    }

    let escalation = if state.wrappers.pkexec {
        Escalation::Pkexec
    } else if state.wrappers.sudo {
        Escalation::Sudo
    } else {
        return Err(FixError::NoEscalation);
    };

    let mut steps = Vec::with_capacity(3);
    if !state.files.rules {
        steps.push(install(escalation, RULES_PATH, RULES_CONTENT));
    }
    if !state.files.module {
        steps.push(install(escalation, MODULE_PATH, MODULE_CONTENT));
    }
    // Reaching this point means something was installed or the device does not
    // work yet, and both cases need udev to re-read what is on disk.
    steps.push(Step {
        description: "recargar las reglas de udev y volver a activar uinput".to_owned(),
        commands: vec![
            escalated(escalation, "udevadm", &["control", "--reload-rules"]),
            escalated(escalation, "udevadm", &["trigger", "--name-match=uinput"]),
        ],
    });
    Ok(Plan::Apply {
        escalation,
        device_writable: state.device_writable,
        steps,
    })
}

/// One command, always behind the chosen privilege wrapper.
fn escalated(escalation: Escalation, program: &str, args: &[&str]) -> Invocation {
    let mut full = Vec::with_capacity(args.len() + 1);
    full.push(program.to_owned());
    full.extend(args.iter().map(|arg| (*arg).to_owned()));
    Invocation {
        program: escalation.program(),
        args: full,
        stdin: None,
    }
}

/// Installs one file with its shipped contents, through `tee` on standard input.
fn install(escalation: Escalation, target: &str, content: &'static str) -> Step {
    Step {
        description: format!("instalar {target}"),
        commands: vec![Invocation {
            program: escalation.program(),
            args: vec!["tee".to_owned(), target.to_owned()],
            stdin: Some(content),
        }],
    }
}

/// Renders a plan for the terminal, in the user's language.
pub fn render(plan: &Plan) -> String {
    match plan {
        Plan::NothingToDo => {
            format!(
                "Nada que hacer: {DEVICE} ya es escribible por el usuario actual y la \
                 configuración ya está instalada.\n"
            )
        }
        Plan::Apply {
            escalation,
            device_writable,
            steps,
        } => {
            let situation = if *device_writable {
                format!("{DEVICE} es escribible ahora, pero falta la configuración instalada")
            } else {
                format!("{DEVICE} no es escribible")
            };
            let mut text = format!(
                "Plan para arreglar la configuración del mando ({situation}), con «{}»:\n",
                escalation.program()
            );
            for (index, step) in steps.iter().enumerate() {
                let _ = writeln!(text, "  {}. {}", index + 1, step.description);
                for command in &step.commands {
                    let _ = writeln!(text, "     $ {}", command.display());
                    if command.stdin.is_some() {
                        let _ = writeln!(text, "       (el contenido va por la entrada estándar)");
                    }
                }
            }
            text
        }
    }
}

/// Runs one prepared command.
pub trait Executor {
    /// Runs `command`, feeding `stdin` when it carries file contents.
    fn run(&self, command: &Invocation) -> std::io::Result<()>;
}

/// The real executor: it spawns the process.
pub struct SystemExecutor;

impl Executor for SystemExecutor {
    fn run(&self, command: &Invocation) -> std::io::Result<()> {
        let mut child = Process::new(command.program)
            .args(&command.args)
            .stdin(if command.stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        // Feeding the contents and closing the pipe: `tee` needs the end of
        // input to finish, so the handle is dropped as soon as this block ends.
        let fed = match (command.stdin, child.stdin.take()) {
            (Some(content), Some(mut stdin)) => stdin.write_all(content.as_bytes()),
            _ => Ok(()),
        };
        let finished = child.wait_with_output()?;
        if finished.status.success() {
            // A command that succeeded after the pipe broke still did its job.
            return fed;
        }
        let stderr = String::from_utf8_lossy(&finished.stderr);
        let detail = stderr.trim();
        Err(std::io::Error::other(if detail.is_empty() {
            format!("«{}» terminó con {}", command.display(), finished.status)
        } else {
            format!(
                "«{}» terminó con {}: {detail}",
                command.display(),
                finished.status
            )
        }))
    }
}

/// Applies a plan. A dry run reports and never reaches the executor.
pub fn apply<E: Executor>(plan: &Plan, dry_run: bool, executor: &E) -> Result<(), FixError> {
    let Plan::Apply { steps, .. } = plan else {
        return Ok(());
    };
    if dry_run {
        return Ok(());
    }
    apply_steps(steps, executor)
}

/// Runs the steps of any plan, in order.
///
/// Shared with the firewall fix ([`crate::firewall`]): one escalation wrapper, one
/// executor and one failure shape for every privileged step this binary runs.
pub fn apply_steps<E: Executor>(steps: &[Step], executor: &E) -> Result<(), FixError> {
    for step in steps {
        for command in &step.commands {
            executor.run(command).map_err(|source| FixError::Step {
                step: step.description.clone(),
                source,
            })?;
        }
    }
    Ok(())
}

/// Opens [`DEVICE`] for writing, which is exactly the permission Mando needs.
///
/// The probe lives in `mando_server::diagnostics` because the panel's diagnosis asks
/// the same question: the permission this fix waits for is the one the check reports.
pub fn probe_device() -> std::io::Result<()> {
    mando_server::diagnostics::device_writable()
}

/// How the retry ended: how many probes ran and, if none worked, why not.
#[derive(Debug)]
pub struct ProbeReport {
    /// Probes performed, between one and [`PROBE_ATTEMPTS`].
    pub attempts: u32,
    /// The last error, when no probe ever succeeded.
    pub last_error: Option<std::io::Error>,
}

impl ProbeReport {
    /// Whether the device became writable before the attempts ran out.
    pub const fn succeeded(&self) -> bool {
        self.last_error.is_none()
    }
}

/// Waits between probes. Tests inject a waiter that only records.
pub trait Waiter {
    /// Waits for `duration`.
    fn wait(&self, duration: Duration);
}

/// The real waiter: it sleeps.
pub struct SystemWaiter;

impl Waiter for SystemWaiter {
    fn wait(&self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

/// Probes the device until it is writable or the attempts run out.
///
/// `udevadm trigger` only queues events, so the ACL can land milliseconds later.
/// One immediate probe reports a correct install as broken, which would make the
/// installer reject a machine that works.
pub fn wait_until_writable<P, W>(probe: &P, waiter: &W) -> ProbeReport
where
    P: Fn() -> std::io::Result<()>,
    W: Waiter,
{
    let mut last_error = None;
    for attempt in 1..=PROBE_ATTEMPTS {
        match probe() {
            Ok(()) => {
                return ProbeReport {
                    attempts: attempt,
                    last_error: None,
                };
            }
            Err(error) => {
                last_error = Some(error);
                if attempt < PROBE_ATTEMPTS {
                    waiter.wait(PROBE_INTERVAL);
                }
            }
        }
    }
    ProbeReport {
        attempts: PROBE_ATTEMPTS,
        last_error,
    }
}

/// The sentence `fix` prints once the retry settles, in the user's language.
pub fn describe(report: &ProbeReport) -> String {
    match &report.last_error {
        None => format!(
            "{DEVICE} ya es escribible por el usuario actual (sondeo {} de {PROBE_ATTEMPTS}).",
            report.attempts
        ),
        Some(error) => format!(
            "se aplicó el arreglo pero {DEVICE} sigue sin ser escribible tras {} sondeos ({error}). \
             Si esta máquina no tiene sesión gráfica (SSH, un servidor, o sólo la controlas desde el \
             móvil), la ACL de logind no llega nunca: añade tu usuario al grupo «input» con «sudo \
             usermod -aG input $USER» y vuelve a entrar. Si sí tienes sesión gráfica, cierra la \
             sesión y vuelve a entrar, o reinicia, para que logind la aplique.",
            report.attempts
        ),
    }
}

/// Whether an installed file already carries the content the plan would write.
pub fn file_matches(path: &str, expected: &str) -> bool {
    std::fs::read_to_string(path).is_ok_and(|existing| existing.trim_end() == expected.trim_end())
}

/// Whether a wrapper is reachable through `PATH` or the usual absolute places.
///
/// `PATH` alone is not enough: a systemd unit, a minimal environment or an
/// `AppImage` launched from a file manager can carry neither `/usr/sbin` nor
/// `/sbin`, and claiming there is no `pkexec` and no `sudo` there would be false.
pub fn find_wrapper(program: &str, path: Option<&OsStr>, directories: &[&str]) -> bool {
    let from_path = path.is_some_and(|value| {
        std::env::split_paths(value).any(|directory| is_executable(&directory.join(program)))
    });
    from_path
        || directories
            .iter()
            .any(|directory| is_executable(&Path::new(directory).join(program)))
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;

    std::fs::metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

/// Inspects the real system so [`plan`] can decide.
pub fn probe() -> State {
    let path = std::env::var_os("PATH");
    let path = path.as_deref();
    State {
        device_writable: probe_device().is_ok(),
        files: Files {
            rules: file_matches(RULES_PATH, RULES_CONTENT),
            module: file_matches(MODULE_PATH, MODULE_CONTENT),
        },
        wrappers: Wrappers {
            pkexec: find_wrapper("pkexec", path, &WRAPPER_DIRECTORIES),
            sudo: find_wrapper("sudo", path, &WRAPPER_DIRECTORIES),
        },
    }
}

/// `mando doctor --fix-udev`, real system and real privilege escalation.
pub fn fix(dry_run: bool) -> anyhow::Result<()> {
    let current = probe();
    let planned = plan(current)?;
    print!("{}", render(&planned));
    if planned == Plan::NothingToDo {
        return Ok(());
    }
    if dry_run {
        println!("\nSimulación: no se ha escrito nada ni se ha pedido ninguna contraseña.");
        return Ok(());
    }

    apply(&planned, false, &SystemExecutor)?;
    println!();
    let report = wait_until_writable(&probe_device, &SystemWaiter);
    let advice = describe(&report);
    if report.succeeded() {
        println!("{advice}");
        Ok(())
    } else {
        anyhow::bail!("{advice}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A locked device, nothing installed and both wrappers available.
    fn locked() -> State {
        State {
            device_writable: false,
            files: Files {
                rules: false,
                module: false,
            },
            wrappers: Wrappers {
                pkexec: true,
                sudo: true,
            },
        }
    }

    /// A plan that installs something, already destructured for inspection.
    struct Applied {
        escalation: Escalation,
        device_writable: bool,
        steps: Vec<Step>,
    }

    impl Applied {
        fn plan(self) -> Plan {
            Plan::Apply {
                escalation: self.escalation,
                device_writable: self.device_writable,
                steps: self.steps,
            }
        }
    }

    fn applying(state: State) -> Applied {
        match plan(state).expect("the plan must be buildable") {
            Plan::Apply {
                escalation,
                device_writable,
                steps,
            } => Applied {
                escalation,
                device_writable,
                steps,
            },
            Plan::NothingToDo => panic!("expected a plan to apply, got nothing to do"),
        }
    }

    fn one_step(steps: &[Step], index: usize) -> &Step {
        steps
            .get(index)
            .expect("the plan has fewer steps than expected")
    }

    fn invocations(steps: &[Step], index: usize) -> Vec<String> {
        one_step(steps, index)
            .commands
            .iter()
            .map(Invocation::display)
            .collect()
    }

    fn reload_commands() -> Vec<String> {
        vec![
            "pkexec udevadm control --reload-rules".to_owned(),
            "pkexec udevadm trigger --name-match=uinput".to_owned(),
        ]
    }

    #[test]
    fn the_rules_file_grants_access_through_uaccess_and_never_a_group() {
        // Red if the shipped rule stops granting the logind ACL, stops creating
        // the node, or starts handing access out through a group: on a fresh
        // install `/dev/uinput` would then stay `root:root 0600` for everyone
        // who is not in that group, and no virtual pad would ever appear.
        assert!(RULES_CONTENT.contains("TAG+=\"uaccess\""));
        assert!(RULES_CONTENT.contains("OPTIONS+=\"static_node=uinput\""));
        assert!(
            !RULES_CONTENT.to_lowercase().contains("group"),
            "the rule must not rely on a group anywhere:\n{RULES_CONTENT}"
        );
        let directives: Vec<&str> = RULES_CONTENT
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .collect();
        assert_eq!(
            directives,
            vec![
                "KERNEL==\"uinput\", SUBSYSTEM==\"misc\", TAG+=\"uaccess\", OPTIONS+=\"static_node=uinput\""
            ],
            "the only directive must be the exact rule, with no group and no mode"
        );
    }

    #[test]
    fn the_module_file_is_exactly_uinput() {
        // Red if the module file gains a second line or a distro-specific name:
        // `modules-load.d` would then try to load something that does not exist
        // and the kernel would boot without `uinput`.
        assert_eq!(MODULE_CONTENT.trim(), "uinput");
        assert_eq!(MODULE_CONTENT.lines().count(), 1);
    }

    #[test]
    fn a_locked_device_gets_the_three_steps_in_order() {
        // Red if the plan loses the rule, the module file or the reload, if it
        // installs them anywhere else, or if it stops escalating every command
        // (without root the writes fail and the ACL is never updated).
        let applied = applying(locked());
        assert_eq!(applied.escalation, Escalation::Pkexec);
        assert!(!applied.device_writable);
        let steps = &applied.steps;
        assert_eq!(steps.len(), 3, "exactly three steps: {steps:#?}");

        let rules = one_step(steps, 0);
        assert_eq!(rules.commands.len(), 1);
        assert_eq!(rules.commands[0].program, "pkexec");
        assert_eq!(
            rules.commands[0].args,
            vec!["tee".to_owned(), RULES_PATH.to_owned()]
        );
        assert_eq!(rules.commands[0].stdin, Some(RULES_CONTENT));
        assert!(
            rules.description.contains(RULES_PATH),
            "{}",
            rules.description
        );

        let module = one_step(steps, 1);
        assert_eq!(module.commands.len(), 1);
        assert_eq!(
            module.commands[0].args,
            vec!["tee".to_owned(), MODULE_PATH.to_owned()]
        );
        assert_eq!(module.commands[0].stdin, Some(MODULE_CONTENT));
        assert!(
            module.description.contains(MODULE_PATH),
            "{}",
            module.description
        );

        assert_eq!(invocations(steps, 2), reload_commands());
    }

    #[test]
    fn a_writable_device_with_matching_files_needs_no_step() {
        // Red if the fix keeps writing files and asking for a password on a
        // machine that already works and is already configured.
        let state = State {
            device_writable: true,
            files: Files {
                rules: true,
                module: true,
            },
            ..locked()
        };
        assert_eq!(plan(state).expect("no error expected"), Plan::NothingToDo);
    }

    #[test]
    fn a_writable_device_still_installs_whatever_is_missing() {
        // Red if current writability short-circuits to nothing to do: exactly
        // this machine has /dev/uinput writable through another mechanism, so
        // the module file would never be installed and the fix would not
        // survive a reboot. The device is not broken, so the plan must not say
        // it is.
        let state = State {
            device_writable: true,
            files: Files {
                rules: true,
                module: false,
            },
            ..locked()
        };
        let applied = applying(state);
        assert!(applied.device_writable);
        assert_eq!(applied.steps.len(), 2, "{:#?}", applied.steps);
        assert_eq!(
            applied.steps[0].commands[0].args,
            vec!["tee".to_owned(), MODULE_PATH.to_owned()]
        );
        assert_eq!(invocations(&applied.steps, 1), reload_commands());

        let rendered = render(&applied.plan());
        assert!(rendered.contains("es escribible ahora"), "{rendered}");
        assert!(rendered.contains(MODULE_PATH), "{rendered}");
    }

    #[test]
    fn a_rules_file_that_already_matches_is_not_written_again() {
        // Red if a matching file is overwritten anyway: the installer promises
        // it never clobbers configuration that is already what it wants, and
        // rewriting the rules file loses nothing but is still a write as root.
        let state = State {
            files: Files {
                rules: true,
                ..locked().files
            },
            ..locked()
        };
        let applied = applying(state);
        let steps = &applied.steps;
        assert_eq!(steps.len(), 2, "the rule must be skipped: {steps:#?}");
        assert_eq!(
            steps[0].commands[0].args,
            vec!["tee".to_owned(), MODULE_PATH.to_owned()],
            "the module file is the first step once the rule is in place"
        );
        assert_eq!(invocations(steps, 1), reload_commands());
        assert!(
            steps
                .iter()
                .flat_map(|step| &step.commands)
                .flat_map(|command| &command.args)
                .all(|argument| argument != RULES_PATH),
            "the rules file must never be written again: {steps:#?}"
        );
    }

    #[test]
    fn matching_files_still_need_the_udev_reload() {
        // Red if matching files suppress the reload too: after a fresh clone of
        // the configuration the files exist but the ACL is not applied until
        // udev re-reads them, so the device would stay unwritable.
        let state = State {
            files: Files {
                rules: true,
                module: true,
            },
            ..locked()
        };
        let applied = applying(state);
        let steps = &applied.steps;
        assert_eq!(steps.len(), 1, "only the reload survives: {steps:#?}");
        assert_eq!(invocations(steps, 0), reload_commands());
    }

    #[test]
    fn pkexec_is_preferred_over_sudo() {
        // Red if sudo wins on a desktop with polkit: that turns a graphical
        // authorisation prompt into a terminal password, which the AppImage
        // launched from a file manager does not have.
        let applied = applying(locked());
        assert_eq!(applied.escalation, Escalation::Pkexec);
        assert!(
            applied
                .steps
                .iter()
                .flat_map(|step| &step.commands)
                .all(|command| command.program == "pkexec")
        );
    }

    #[test]
    fn sudo_is_used_when_pkexec_is_absent() {
        // Red if a machine without polkit (a minimal server, or a container
        // image) cannot be fixed at all, or if the plan silently pretends it
        // escalated.
        let state = State {
            wrappers: Wrappers {
                pkexec: false,
                sudo: true,
            },
            ..locked()
        };
        let applied = applying(state);
        assert_eq!(applied.escalation, Escalation::Sudo);
        assert!(
            applied
                .steps
                .iter()
                .flat_map(|step| &step.commands)
                .all(|command| command.program == "sudo"),
            "{:#?}",
            applied.steps
        );
    }

    #[test]
    fn no_escalation_tool_at_all_is_an_error() {
        // Red if the plan turns into a no-op or a plain unprivileged write when
        // neither wrapper exists: the user would get exit code 0 and a device
        // that still does not work.
        let state = State {
            wrappers: Wrappers {
                pkexec: false,
                sudo: false,
            },
            ..locked()
        };
        let error = plan(state).expect_err("without pkexec and sudo there is no plan");
        assert!(matches!(error, FixError::NoEscalation), "{error}");
        assert!(error.to_string().contains("pkexec"), "{error}");
    }

    #[test]
    fn a_dry_run_prints_the_plan_and_runs_nothing() {
        // Red if the dry run reaches the executor, which on a real machine means
        // udevadm and pkexec actually run while the user only asked to look.
        let plan = applying(locked()).plan();
        let rendered = render(&plan);
        assert!(rendered.contains(RULES_PATH), "{rendered}");
        assert!(rendered.contains(MODULE_PATH), "{rendered}");
        assert!(
            rendered.contains("pkexec udevadm control --reload-rules"),
            "{rendered}"
        );
        assert!(
            rendered.contains("pkexec udevadm trigger --name-match=uinput"),
            "{rendered}"
        );

        let executor = Recorder::default();
        apply(&plan, true, &executor).expect("a dry run always succeeds");
        assert!(
            executor.ran.borrow().is_empty(),
            "a dry run executed: {:?}",
            executor.ran.borrow()
        );
    }

    #[test]
    fn a_dry_run_of_a_writable_device_says_so() {
        // Red if the dry run invents work on a machine that needs none, or stops
        // saying that the configuration is already installed there.
        let rendered = render(&Plan::NothingToDo);
        assert!(rendered.contains(DEVICE), "{rendered}");
        assert!(rendered.contains("configuración"), "{rendered}");
        assert!(!rendered.contains("udevadm"), "{rendered}");
    }

    #[test]
    fn applying_the_plan_runs_every_command_in_order() {
        // Red if a step is dropped or reordered: udevadm would reload rules that
        // were never written, or the trigger would fire before the reload.
        let applied = applying(locked());
        let expected: Vec<String> = applied
            .steps
            .iter()
            .flat_map(|step| step.commands.iter().map(Invocation::display))
            .collect();
        let plan = applied.plan();
        let executor = Recorder::default();
        apply(&plan, false, &executor).expect("the plan must apply");

        assert_eq!(expected.len(), 4, "{expected:#?}");
        assert_eq!(*executor.ran.borrow(), expected);
    }

    #[test]
    fn a_failing_command_stops_the_plan() {
        // Red if the executor error is swallowed: `--fix-udev` would exit 0
        // after failing to install the rule, and the installer would report a
        // working machine that cannot create a single pad.
        let plan = applying(locked()).plan();
        let executor = Recorder {
            fail_at: Some(2),
            ..Recorder::default()
        };
        let error = apply(&plan, false, &executor).expect_err("the failure must surface");
        assert!(matches!(error, FixError::Step { .. }), "{error}");
        assert!(error.to_string().contains("udev"), "{error}");
        assert!(error.to_string().contains("fallo simulado"), "{error}");
        let ran = executor.ran.borrow().clone();
        assert_eq!(
            ran.len(),
            3,
            "nothing after the failing command runs: {ran:#?}"
        );
        assert!(
            !ran.iter().any(|command| command.contains("trigger")),
            "the trigger must not run after a failed reload: {ran:#?}"
        );
    }

    #[test]
    fn a_file_only_matches_the_content_the_plan_would_write() {
        // Red if a different rules file is treated as matching: the fix would
        // report success and keep a rule that does not grant the ACL.
        let scratch = Scratch::new("matches");
        let installed = scratch.path.join("60-mando-uinput.rules");

        assert!(!file_matches(&installed.to_string_lossy(), RULES_CONTENT));

        std::fs::write(&installed, RULES_CONTENT).expect("write the shipped content");
        assert!(file_matches(&installed.to_string_lossy(), RULES_CONTENT));

        std::fs::write(&installed, "# KERNEL==\"uinput\", MODE=\"0666\"\n")
            .expect("write a different rule");
        assert!(!file_matches(&installed.to_string_lossy(), RULES_CONTENT));
    }

    #[test]
    fn the_real_executor_feeds_the_file_content_through_stdin() {
        // Red if the content is passed as an argument or dropped: `tee` would
        // create an empty rules file, and nothing here needs root because the
        // target is a scratch file, not `/etc`.
        let scratch = Scratch::new("tee");
        let target = scratch.path.join("60-mando-uinput.rules");
        let command = Invocation {
            program: "tee",
            args: vec![target.to_string_lossy().into_owned()],
            stdin: Some(RULES_CONTENT),
        };
        SystemExecutor
            .run(&command)
            .expect("tee must accept the content");
        assert_eq!(
            std::fs::read_to_string(&target).expect("read the written rule"),
            RULES_CONTENT
        );
    }

    #[test]
    fn a_probe_that_fails_twice_then_succeeds_is_reported_as_working() {
        // Red if the retry gives up on the first failure, which is exactly what
        // `udevadm trigger` produces: it only queues events, so an immediate
        // probe sees a correct install as broken, exits 1 and makes T11's
        // installer gate reject a machine that works. Both the probe and the
        // clock are injected, so this never sleeps.
        let calls = Cell::new(0);
        let probe = || {
            calls.set(calls.get() + 1);
            if calls.get() < 3 {
                Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
            } else {
                Ok(())
            }
        };
        let waiter = CountingWaiter::default();
        let report = wait_until_writable(&probe, &waiter);

        assert!(report.succeeded(), "{report:?}");
        assert_eq!(report.attempts, 3, "the third probe is the one that worked");
        assert_eq!(calls.get(), 3, "no probe after the first success");
        assert_eq!(waiter.waited.borrow().len(), 2, "one wait per failed probe");
        assert!(
            waiter
                .waited
                .borrow()
                .iter()
                .all(|duration| *duration == PROBE_INTERVAL),
            "every wait must be the short interval"
        );
        let advice = describe(&report);
        assert!(advice.contains("sondeo 3 de 10"), "{advice}");
        assert!(!advice.contains("grupo"), "{advice}");
    }

    #[test]
    fn a_probe_that_never_succeeds_stops_after_the_bounded_attempts() {
        // Red if the retry loops forever (a machine that truly cannot use
        // /dev/uinput would hang `--fix-udev` instead of failing) or gives up
        // before the bound without telling the user.
        let calls = Cell::new(0);
        let probe = || {
            calls.set(calls.get() + 1);
            Err::<(), _>(std::io::Error::from(std::io::ErrorKind::NotFound))
        };
        let waiter = CountingWaiter::default();
        let report = wait_until_writable(&probe, &waiter);

        assert!(!report.succeeded(), "{report:?}");
        assert_eq!(report.attempts, PROBE_ATTEMPTS);
        assert_eq!(
            calls.get(),
            PROBE_ATTEMPTS,
            "exactly the bounded number of probes, no more"
        );
        assert_eq!(
            waiter.waited.borrow().len(),
            9,
            "no pointless wait after the last attempt"
        );
        assert!(report.last_error.is_some(), "{report:?}");
    }

    #[test]
    fn the_failure_advice_names_the_headless_case_and_its_alternative() {
        // Red if the message goes back to mentioning only logout or reboot: on a
        // host with no graphical session (SSH, a server, or a box driven only by
        // the phone) the uaccess ACL never arrives, so that advice is false and
        // the user is left with a fix that can never work there.
        let report = ProbeReport {
            attempts: PROBE_ATTEMPTS,
            last_error: Some(std::io::Error::from(std::io::ErrorKind::PermissionDenied)),
        };
        let advice = describe(&report);
        assert!(advice.contains("no tiene sesión gráfica"), "{advice}");
        assert!(advice.contains("grupo «input»"), "{advice}");
        assert!(advice.contains("usermod -aG input"), "{advice}");
        assert!(advice.contains("reinicia"), "{advice}");
        assert!(advice.contains(DEVICE), "{advice}");
    }

    #[test]
    fn wrappers_are_found_outside_path() {
        // Red if discovery is PATH-only: a systemd unit, a minimal environment or
        // an AppImage launched from a file manager can carry neither /usr/sbin
        // nor /sbin, and the fix would claim there is no pkexec and no sudo on a
        // machine that has both.
        let scratch = Scratch::new("wrappers");
        let directory = scratch.path.to_string_lossy().into_owned();
        make_executable(&scratch.path.join("pkexec"));
        let empty_path = Some(OsStr::new(""));

        assert!(
            find_wrapper("pkexec", empty_path, &[directory.as_str()]),
            "an absolute directory must be enough"
        );
        assert!(
            !find_wrapper("pkexec", empty_path, &[]),
            "nothing found anywhere must stay not found"
        );
        assert!(
            !find_wrapper("sudo", empty_path, &[directory.as_str()]),
            "a wrapper that is not installed must not be invented"
        );
    }

    /// Records the waits it is asked for; it never sleeps.
    #[derive(Default)]
    struct CountingWaiter {
        waited: RefCell<Vec<Duration>>,
    }

    impl Waiter for CountingWaiter {
        fn wait(&self, duration: Duration) {
            self.waited.borrow_mut().push(duration);
        }
    }

    /// Creates a file that looks like a program; nothing runs it.
    fn make_executable(path: &Path) {
        use std::os::unix::fs::PermissionsExt as _;

        std::fs::write(path, b"#!/bin/sh\nexit 0\n").expect("write the program");
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
            .expect("make it executable");
    }

    /// Records every command it is asked to run; never runs anything.
    #[derive(Default)]
    struct Recorder {
        ran: RefCell<Vec<String>>,
        fail_at: Option<usize>,
    }

    impl Executor for Recorder {
        fn run(&self, command: &Invocation) -> std::io::Result<()> {
            let index = self.ran.borrow().len();
            self.ran.borrow_mut().push(command.display());
            if self.fail_at == Some(index) {
                return Err(std::io::Error::other("fallo simulado"));
            }
            Ok(())
        }
    }

    /// A scratch directory outside the worktree, removed when the test ends.
    struct Scratch {
        path: PathBuf,
    }

    impl Scratch {
        fn new(label: &str) -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let unique = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "mando-udev-{label}-{}-{unique}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).expect("create the scratch directory");
            Self { path }
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

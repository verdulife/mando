//! The udev rule that makes `/dev/uinput` usable, and `mando doctor --fix-udev`.
//!
//! The two files under `packaging/` are the single source of truth: the
//! installer ships them verbatim and this binary embeds the same bytes, so the
//! shipped rule and the installed one can never drift apart.

use std::fmt::Write as _;
use std::io::Write as _;
use std::process::{Command as Process, Stdio};

/// The rule the installer ships and `--fix-udev` installs.
pub const RULES_CONTENT: &str = include_str!("../../../packaging/60-mando-uinput.rules");

/// The `modules-load.d` file that makes the kernel load `uinput` at boot.
pub const MODULE_CONTENT: &str = include_str!("../../../packaging/mando-uinput.conf");

/// Where the rule lives once installed.
pub const RULES_PATH: &str = "/etc/udev/rules.d/60-mando-uinput.rules";

/// Where the module file lives once installed.
pub const MODULE_PATH: &str = "/etc/modules-load.d/mando-uinput.conf";

/// The device node that must be writable for any virtual pad to exist.
pub const DEVICE: &str = "/dev/uinput";

/// The privilege escalation wrapper the plan will use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Escalation {
    /// Preferred: polkit asks the desktop session for authorisation.
    Pkexec,
    /// Fallback for systems without polkit.
    Sudo,
}

impl Escalation {
    const fn program(self) -> &'static str {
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
    /// `/dev/uinput` is already writable by the current user.
    NothingToDo,
    /// Install what is missing and reload udev.
    Apply {
        /// The wrapper every command goes through.
        escalation: Escalation,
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
    if state.device_writable {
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
    steps.push(Step {
        description: "recargar las reglas de udev y volver a activar uinput".to_owned(),
        commands: vec![
            escalated(escalation, "udevadm", &["control", "--reload-rules"]),
            escalated(escalation, "udevadm", &["trigger", "--name-match=uinput"]),
        ],
    });
    Ok(Plan::Apply { escalation, steps })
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
            format!("Nada que hacer: {DEVICE} ya es escribible por el usuario actual.\n")
        }
        Plan::Apply { escalation, steps } => {
            let mut text = format!(
                "Plan para arreglar {DEVICE} (no escribible), con «{}»:\n",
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
pub fn probe_device() -> std::io::Result<()> {
    std::fs::OpenOptions::new()
        .write(true)
        .open(DEVICE)
        .map(|_file| ())
}

/// Whether an installed file already carries the content the plan would write.
pub fn file_matches(path: &str, expected: &str) -> bool {
    std::fs::read_to_string(path).is_ok_and(|existing| existing.trim_end() == expected.trim_end())
}

/// Whether a program is reachable through `PATH`.
pub fn in_path(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|directories| {
        std::env::split_paths(&directories).any(|directory| is_executable(&directory.join(program)))
    })
}

fn is_executable(path: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;

    std::fs::metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

/// Inspects the real system so [`plan`] can decide.
pub fn probe() -> State {
    State {
        device_writable: probe_device().is_ok(),
        files: Files {
            rules: file_matches(RULES_PATH, RULES_CONTENT),
            module: file_matches(MODULE_PATH, MODULE_CONTENT),
        },
        wrappers: Wrappers {
            pkexec: in_path("pkexec"),
            sudo: in_path("sudo"),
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
    match probe_device() {
        Ok(()) => {
            println!("{DEVICE} ya es escribible por el usuario actual.");
            Ok(())
        }
        Err(error) => anyhow::bail!(
            "se aplicó el arreglo pero {DEVICE} sigue sin ser escribible ({error}); cierra la \
             sesión y vuelve a entrar para que logind aplique la ACL, o reinicia"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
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

    fn applying(state: State) -> (Escalation, Vec<Step>) {
        match plan(state).expect("the plan must be buildable") {
            Plan::Apply { escalation, steps } => (escalation, steps),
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
        let (escalation, steps) = applying(locked());
        assert_eq!(escalation, Escalation::Pkexec);
        assert_eq!(steps.len(), 3, "exactly three steps: {steps:#?}");

        let rules = one_step(&steps, 0);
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

        let module = one_step(&steps, 1);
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

        assert_eq!(invocations(&steps, 2), reload_commands());
    }

    #[test]
    fn a_writable_device_needs_no_step() {
        // Red if the fix starts writing files or asking for a password on the
        // machine where /dev/uinput is already writable, which is the case this
        // session runs on and the one where daily use must stay sudo-free.
        let state = State {
            device_writable: true,
            ..locked()
        };
        assert_eq!(plan(state).expect("no error expected"), Plan::NothingToDo);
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
        let (_, steps) = applying(state);
        assert_eq!(steps.len(), 2, "the rule must be skipped: {steps:#?}");
        assert_eq!(
            steps[0].commands[0].args,
            vec!["tee".to_owned(), MODULE_PATH.to_owned()],
            "the module file is the first step once the rule is in place"
        );
        assert_eq!(invocations(&steps, 1), reload_commands());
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
        let (_, steps) = applying(state);
        assert_eq!(steps.len(), 1, "only the reload survives: {steps:#?}");
        assert_eq!(invocations(&steps, 0), reload_commands());
    }

    #[test]
    fn pkexec_is_preferred_over_sudo() {
        // Red if sudo wins on a desktop with polkit: that turns a graphical
        // authorisation prompt into a terminal password, which the AppImage
        // launched from a file manager does not have.
        let (escalation, steps) = applying(locked());
        assert_eq!(escalation, Escalation::Pkexec);
        assert!(
            steps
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
        let (escalation, steps) = applying(state);
        assert_eq!(escalation, Escalation::Sudo);
        assert!(
            steps
                .iter()
                .flat_map(|step| &step.commands)
                .all(|command| command.program == "sudo"),
            "{steps:#?}"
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
        let (_, steps) = applying(locked());
        let plan = Plan::Apply {
            escalation: Escalation::Pkexec,
            steps,
        };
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
        // Red if the dry run invents work on a machine that needs none.
        let rendered = render(&Plan::NothingToDo);
        assert!(rendered.contains(DEVICE), "{rendered}");
        assert!(!rendered.contains("udevadm"), "{rendered}");
    }

    #[test]
    fn applying_the_plan_runs_every_command_in_order() {
        // Red if a step is dropped or reordered: udevadm would reload rules that
        // were never written, or the trigger would fire before the reload.
        let (_, steps) = applying(locked());
        let plan = Plan::Apply {
            escalation: Escalation::Pkexec,
            steps: steps.clone(),
        };
        let executor = Recorder::default();
        apply(&plan, false, &executor).expect("the plan must apply");

        let expected: Vec<String> = steps
            .iter()
            .flat_map(|step| step.commands.iter().map(Invocation::display))
            .collect();
        assert_eq!(expected.len(), 4, "{expected:#?}");
        assert_eq!(*executor.ran.borrow(), expected);
    }

    #[test]
    fn a_failing_command_stops_the_plan() {
        // Red if the executor error is swallowed: `--fix-udev` would exit 0
        // after failing to install the rule, and the installer would report a
        // working machine that cannot create a single pad.
        let (_, steps) = applying(locked());
        let plan = Plan::Apply {
            escalation: Escalation::Pkexec,
            steps,
        };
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

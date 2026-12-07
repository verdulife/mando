//! `mando doctor --fix-firewall`: allow the port Mando serves on, when it can.
//!
//! The probe and its three answers live in [`mando_server::firewall`], which is
//! what the panel and `mando doctor` read. This module is the half that changes
//! the machine: it reuses the escalation wrapper, the executor and the failure
//! shape of [`crate::udev`], so there is exactly one privileged path in the
//! binary and not two.
//!
//! What it will not do is the other half of the promise: it never installs a
//! firewall, never disables one and never removes or rewrites a rule that is not
//! ours.

use std::fmt::Write as _;

use crate::udev::{
    Escalation, FixError, Invocation, Step, SystemExecutor, WRAPPER_DIRECTORIES, apply_steps,
    find_wrapper,
};
use mando_server::firewall::{self, Firewall, PortAccess};

/// What `--fix-firewall` would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    /// Nothing is filtered, or the port is already allowed.
    NothingToDo,
    /// Add the one rule that lets the port in.
    Apply {
        /// The wrapper every command goes through.
        escalation: Escalation,
        /// The firewall whose rule is added.
        firewall: Firewall,
        /// Exactly what runs, in order.
        steps: Vec<Step>,
    },
}

/// Builds the plan for one probe answer. This is the only decision point.
///
/// `unknown` is planned like `blocked`: the rules could not be read, and adding a
/// rule that already exists is a no-op in both firewalls, so the worst case of
/// trying is a line that says the rule was already there.
pub fn plan(
    access: &PortAccess,
    port: u16,
    escalation: Option<Escalation>,
) -> Result<Plan, FixError> {
    let Some(firewall) = access.firewall() else {
        return Ok(Plan::NothingToDo);
    };
    if !access.is_blocking() && !matches!(access, PortAccess::Unknown { .. }) {
        return Ok(Plan::NothingToDo);
    }
    let Some(escalation) = escalation else {
        return Err(FixError::NoEscalation);
    };
    Ok(Plan::Apply {
        escalation,
        firewall,
        steps: vec![allow(escalation, firewall, port)],
    })
}

/// One step: the firewall's own allow command, never a `sed` over its files.
fn allow(escalation: Escalation, firewall: Firewall, port: u16) -> Step {
    let commands = match firewall {
        Firewall::Ufw => vec![escalated(
            escalation,
            "ufw",
            &["allow", &format!("{port}/tcp")],
        )],
        // Permanently *and* now: `--add-port` alone is lost on the next reload, and
        // `--permanent` alone does nothing until one happens.
        Firewall::Firewalld => vec![
            escalated(
                escalation,
                "firewall-cmd",
                &["--permanent", &format!("--add-port={port}/tcp")],
            ),
            escalated(escalation, "firewall-cmd", &["--reload"]),
        ],
    };
    Step {
        description: match firewall {
            Firewall::Ufw => format!("permitir el puerto {port}/tcp en ufw"),
            Firewall::Firewalld => {
                format!("permitir el puerto {port}/tcp en firewalld (zona por defecto, permanente)")
            }
        },
        commands,
    }
}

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

/// Renders the plan for the terminal, in the user's language.
pub fn render(plan: &Plan, port: u16) -> String {
    match plan {
        Plan::NothingToDo => {
            format!("Nada que hacer: nadie está filtrando el puerto {port}, o ya está permitido.\n")
        }
        Plan::Apply {
            escalation, steps, ..
        } => {
            let mut text = format!(
                "Plan para permitir el puerto {port} en el cortafuegos, con «{}»:\n",
                escalation.program()
            );
            for (index, step) in steps.iter().enumerate() {
                let _ = writeln!(text, "  {}. {}", index + 1, step.description);
                for command in &step.commands {
                    let _ = writeln!(text, "     $ {}", command.display());
                }
            }
            text
        }
    }
}

/// The privilege wrapper this machine offers, preferring the one that asks the
/// desktop session instead of a terminal this process may not have.
fn escalation() -> Option<Escalation> {
    let path = std::env::var_os("PATH");
    let path = path.as_deref();
    if find_wrapper("pkexec", path, &WRAPPER_DIRECTORIES) {
        Some(Escalation::Pkexec)
    } else if find_wrapper("sudo", path, &WRAPPER_DIRECTORIES) {
        Some(Escalation::Sudo)
    } else {
        None
    }
}

/// The sentence `fix` prints once the probe has been asked again.
pub fn describe(access: &PortAccess, port: u16) -> String {
    match access {
        PortAccess::NoFirewall => {
            format!("Ningún cortafuegos activo: el puerto {port} no necesita permiso.")
        }
        PortAccess::Allowed { firewall } => {
            format!("{} permite el puerto {port}/tcp.", firewall.name())
        }
        PortAccess::Blocked { firewall } => format!(
            "{} sigue sin permitir el puerto {port}/tcp; ejecuta a mano «{}»",
            firewall.name(),
            firewall.allow_command(port)
        ),
        PortAccess::Unknown { firewall, reason } => format!(
            "no se pudo comprobar si {} permite el puerto {port}/tcp ({reason}); si el móvil no \
             conecta, ejecuta «{}»",
            firewall.name(),
            firewall.allow_command(port)
        ),
    }
}

/// `mando doctor --fix-firewall`, real system and real privilege escalation.
pub fn fix(dry_run: bool, port: u16) -> anyhow::Result<()> {
    let machine = firewall::System;
    let access = firewall::probe(&machine, port);
    let planned = plan(&access, port, escalation())?;
    print!("{}", render(&planned, port));
    if planned == Plan::NothingToDo {
        return Ok(());
    }
    if dry_run {
        println!(
            "\nSimulación: no se ha abierto ningún puerto ni se ha pedido ninguna contraseña."
        );
        return Ok(());
    }

    let Plan::Apply { steps, .. } = &planned else {
        return Ok(());
    };
    apply_steps(steps, &SystemExecutor)?;
    println!();

    let after = firewall::probe(&machine, port);
    if after.is_blocking() {
        anyhow::bail!("{}", describe(&after, port));
    }
    println!("{}", describe(&after, port));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The plan of one blocked port, already destructured for inspection.
    fn applying(firewall: Firewall, port: u16) -> (Escalation, Vec<Step>) {
        let access = PortAccess::Blocked { firewall };
        match plan(&access, port, Some(Escalation::Pkexec)).expect("the plan must be buildable") {
            Plan::Apply {
                escalation, steps, ..
            } => (escalation, steps),
            Plan::NothingToDo => panic!("a blocked port must produce a plan"),
        }
    }

    fn commands(steps: &[Step]) -> Vec<String> {
        steps
            .iter()
            .flat_map(|step| step.commands.iter())
            .map(Invocation::display)
            .collect()
    }

    #[test]
    fn a_blocked_ufw_gets_the_one_rule_and_nothing_else() {
        // Red if the fix rewrites a rules file, disables the firewall or opens more
        // than the port Mando serves: the promise is one rule of ours, added through
        // the firewall's own command so it survives and stays visible to `ufw status`.
        let (escalation, steps) = applying(Firewall::Ufw, 7355);
        assert_eq!(escalation, Escalation::Pkexec);
        assert_eq!(steps.len(), 1, "{steps:#?}");
        assert_eq!(
            commands(&steps),
            vec!["pkexec ufw allow 7355/tcp".to_owned()]
        );
        assert!(
            steps[0].description.contains("7355/tcp"),
            "{}",
            steps[0].description
        );
    }

    #[test]
    fn a_blocked_firewalld_gets_the_port_permanently_and_at_once() {
        // Red if only `--add-port` is run (the rule is gone after the next reload) or
        // only `--permanent` (nothing changes until one happens): the phone would
        // work until the next boot, or not at all.
        let (_, steps) = applying(Firewall::Firewalld, 7355);
        assert_eq!(
            commands(&steps),
            vec![
                "pkexec firewall-cmd --permanent --add-port=7355/tcp".to_owned(),
                "pkexec firewall-cmd --reload".to_owned(),
            ]
        );
        assert_eq!(steps.len(), 1, "the two commands are one step: {steps:#?}");
    }

    #[test]
    fn an_allowed_port_a_missing_firewall_and_an_unknown_one() {
        // Red if the fix asks for a password on a machine where nothing is wrong, or
        // refuses on the machine where the rules could not be read: an `allow` of a
        // rule that already exists is a no-op, so trying is the safe answer there.
        for access in [
            PortAccess::NoFirewall,
            PortAccess::Allowed {
                firewall: Firewall::Ufw,
            },
        ] {
            assert_eq!(
                plan(&access, 7355, Some(Escalation::Pkexec)).expect("no error"),
                Plan::NothingToDo,
                "{access:?} needs no rule"
            );
        }
        let unknown = PortAccess::Unknown {
            firewall: Firewall::Ufw,
            reason: String::from("/etc/ufw/user.rules no es legible sin privilegios"),
        };
        assert!(matches!(
            plan(&unknown, 7355, Some(Escalation::Pkexec)),
            Ok(Plan::Apply { .. })
        ));
    }

    #[test]
    fn without_a_privilege_wrapper_the_plan_says_so() {
        // Red if the plan silently pretends it can escalate: the user would see a
        // failure from a program that was never installed, which explains nothing.
        let access = PortAccess::Blocked {
            firewall: Firewall::Ufw,
        };
        let error = plan(&access, 7355, None).expect_err("no wrapper, no plan");
        assert!(error.to_string().contains("pkexec"), "{error}");
    }

    #[test]
    fn the_dry_run_plan_renders_the_command_it_would_run() {
        // Red if `--dry-run` prints a plan without the command, or claims it did
        // something: a simulation that hides the line the user must approve is
        // worse than none.
        let (_, steps) = applying(Firewall::Ufw, 7355);
        let rendered = render(
            &Plan::Apply {
                escalation: Escalation::Pkexec,
                firewall: Firewall::Ufw,
                steps,
            },
            7355,
        );
        assert!(rendered.contains("pkexec ufw allow 7355/tcp"), "{rendered}");
        assert!(rendered.contains("permitir el puerto 7355"), "{rendered}");
        assert!(
            !rendered.contains("abierto"),
            "a plan must not claim the port was opened: {rendered}"
        );
    }
}

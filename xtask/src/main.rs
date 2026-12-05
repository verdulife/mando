//! Repository tasks, invoked as `cargo xtask <task>`.
//!
//! Keeping the checks in one place means the developer and CI run exactly the
//! same commands.

use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let task = std::env::args().nth(1).unwrap_or_else(|| "ci".to_owned());

    let steps: Vec<Vec<&str>> = match task.as_str() {
        "ci" => vec![
            vec!["fmt", "--all", "--check"],
            vec![
                "clippy",
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
            vec!["test", "--workspace"],
        ],
        "fmt" => vec![vec!["fmt", "--all"]],
        "test" => vec![vec!["test", "--workspace"]],
        other => {
            eprintln!("tarea desconocida: {other} (disponibles: ci, fmt, test)");
            return ExitCode::from(2);
        }
    };

    for args in steps {
        if run(&args).is_err() {
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

fn run(args: &[&str]) -> Result<(), ()> {
    println!("$ cargo {}", args.join(" "));
    let status = Command::new("cargo").args(args).status().map_err(|_| ())?;
    if status.success() {
        Ok(())
    } else {
        eprintln!("cargo {} terminó con error", args.join(" "));
        Err(())
    }
}

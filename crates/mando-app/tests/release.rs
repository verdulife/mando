//! Tests for the scripts that turn a git tag into the published release assets,
//! and for the agreement between them and `.github/workflows/release-rust.yml`.
//!
//! The workflow itself only runs on GitHub's runners (it needs rustup, the musl
//! toolchain and a `/dev/uinput` the runner can open), so what is pinned here is
//! the part it shares with any machine: baking the version into the installer,
//! refusing a tag the binary does not report, and the artifact names the build,
//! checksum, attestation and upload steps have to agree on.

#![cfg(target_os = "linux")]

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

fn workflow() -> String {
    fs::read_to_string(repository().join(".github/workflows/release-rust.yml"))
        .expect("the release workflow is readable")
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
            "mando-release-{label}-{}-{unique}",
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

/// Runs one of the repository's release scripts with a minimal environment.
fn run_script(script: &str, args: &[&str], scratch: &Scratch) -> Output {
    Command::new(bash())
        .arg(repository().join("scripts").join(script))
        .args(args)
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", scratch.join("home"))
        .env("TMPDIR", scratch.join("tmp"))
        .env("LC_ALL", "C.UTF-8")
        .current_dir(&scratch.root)
        .output()
        .unwrap_or_else(|error| panic!("scripts/{script} must run: {error}"))
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// The value of a `readonly NAME="value"` line in `install.sh`.
fn install_constant(name: &str) -> String {
    let script =
        fs::read_to_string(repository().join("install.sh")).expect("install.sh is readable");
    let prefix = format!("readonly {name}=\"");
    script
        .lines()
        .find_map(|line| {
            line.strip_prefix(&prefix)
                .and_then(|rest| rest.strip_suffix('"'))
        })
        .unwrap_or_else(|| panic!("install.sh must declare `readonly {name}=\"…\"`"))
        .to_owned()
}

/// The `dist/…` entries of the YAML block that follows `header`.
fn block_entries(text: &str, header: &str) -> Vec<String> {
    let mut entries = Vec::new();
    let mut inside = false;
    let mut indent = 0;
    for line in text.lines() {
        if !inside {
            if line.contains(header) {
                inside = true;
                indent = line.len() - line.trim_start().len();
            }
            continue;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if line.len() - line.trim_start().len() <= indent {
            break;
        }
        if trimmed.starts_with("dist/") {
            entries.push(trimmed.to_owned());
        }
    }
    entries.sort();
    entries
}

/// The body of the step whose `- name:` contains `name`, up to the next step.
fn step_body(text: &str, name: &str) -> String {
    let mut body = String::new();
    let mut inside = false;
    let mut found = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        let starts_step = trimmed.starts_with("- name:") || trimmed.starts_with("- uses:");
        if starts_step {
            if inside {
                break;
            }
            if line.contains(name) {
                inside = true;
                found = true;
            }
            continue;
        }
        if inside {
            body.push_str(line);
            body.push('\n');
        }
    }
    assert!(found, "the workflow must have a step named «{name}»");
    body
}

#[test]
fn the_baked_installer_resolves_the_tag_it_was_baked_with() {
    // Red environment: a substitution that rewrites every placeholder in the
    // file also rewrites the one inside `resolve_version`, which is the value
    // `BAKED_VERSION` is compared with. The published installer then exits 1 with
    // «no sé qué versión instalar» and installs nothing, and the release has no
    // way of knowing: the tag, the checksums and the attestation are all fine.
    let scratch = Scratch::new("baked-version");
    fs::create_dir_all(scratch.join("tmp")).expect("create the temporary directory");
    let baked = scratch.join("mando-installer.sh");
    let baked_arg = baked.display().to_string();
    let output = run_script(
        "bake-installer.sh",
        &["--version", "v9.9.9", "--output", &baked_arg],
        &scratch,
    );
    assert!(
        output.status.success(),
        "the bake must succeed: {}",
        stderr(&output)
    );

    // Run exactly what the user downloads, with no `--version` and no
    // `MANDO_VERSION`: the baked tag is the only source of the version.
    let prefix = scratch.join("prefix");
    let prefix_arg = prefix.display().to_string();
    let installed = Command::new(bash())
        .arg(&baked)
        .args(["--dry-run", "--prefix", &prefix_arg])
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", scratch.join("home"))
        .env("XDG_CONFIG_HOME", scratch.join("config"))
        .env("TMPDIR", scratch.join("tmp"))
        .env("LC_ALL", "C.UTF-8")
        .current_dir(&scratch.root)
        .output()
        .expect("the baked installer must run");
    let report = stdout(&installed);
    assert!(
        installed.status.success(),
        "the baked installer must resolve its own tag: {report}\n{}",
        stderr(&installed)
    );
    assert!(
        report.contains("Mando v9.9.9 — instalador"),
        "the baked installer must announce the tag it was built with:\n{report}"
    );
    assert!(
        report.contains("releases/download/v9.9.9/mando-x86_64"),
        "the baked installer must download from the release it was built for:\n{report}"
    );
    assert!(
        !report.contains("@MANDO_VERSION@"),
        "the placeholder must not survive into the published installer:\n{report}"
    );
}

#[test]
fn the_bake_refuses_anything_that_is_not_a_release_tag() {
    // Red environment: without the shape check a manual run (whose input is a
    // branch name) or a typo bakes a tag that 404s, and the failure shows up in
    // the user's terminal as «comprueba la conexión» — the installer keeps
    // saying the release does not exist while the release is fine.
    let scratch = Scratch::new("bake-tag");
    fs::create_dir_all(scratch.join("tmp")).expect("create the temporary directory");
    for tag in ["0.9.9", "main", "v1.0", "v1.0.0/../evil"] {
        let output = scratch.join("mando-installer.sh");
        let output_arg = output.display().to_string();
        let result = run_script(
            "bake-installer.sh",
            &["--version", tag, "--output", &output_arg],
            &scratch,
        );
        assert!(
            !result.status.success(),
            "«{tag}» must be refused as a release tag"
        );
        assert!(
            stderr(&result).contains("release tag"),
            "the refusal must say what is wrong with «{tag}»: {}",
            stderr(&result)
        );
        assert!(
            !output.exists(),
            "a refused tag must not leave an installer behind for «{tag}»"
        );
    }

    let empty = scratch.join("empty.sh");
    let empty_arg = empty.display().to_string();
    let missing = run_script(
        "bake-installer.sh",
        &["--version", "", "--output", &empty_arg],
        &scratch,
    );
    assert!(!missing.status.success(), "an empty tag must be refused");
    assert!(
        stderr(&missing).contains("--version is required"),
        "an empty tag must be named as a missing input: {}",
        stderr(&missing)
    );
    assert!(!empty.exists(), "nothing may be written without a tag");
}

#[test]
fn the_unbaked_installer_refuses_to_guess_its_version() {
    // Preserved behaviour: `resolve_version` now recognises the placeholder by
    // its leading `@` instead of comparing against it. The script taken straight
    // from the tree carries the placeholder, so it must still stop and say so
    // rather than install a release it invented.
    let scratch = Scratch::new("unbaked");
    fs::create_dir_all(scratch.join("tmp")).expect("create the temporary directory");
    let prefix = scratch.join("prefix");
    let prefix_arg = prefix.display().to_string();
    let output = Command::new(bash())
        .arg(repository().join("install.sh"))
        .args(["--dry-run", "--prefix", &prefix_arg])
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", scratch.join("home"))
        .env("TMPDIR", scratch.join("tmp"))
        .env("LC_ALL", "C.UTF-8")
        .current_dir(&scratch.root)
        .output()
        .expect("the installer must run");
    assert!(
        !output.status.success(),
        "an installer with no baked version must not install anything"
    );
    assert!(
        stderr(&output).contains("no sé qué versión instalar"),
        "the refusal must say it cannot resolve the version: {}",
        stderr(&output)
    );
    assert!(!prefix.exists(), "nothing may be planned or written");
}

#[test]
fn the_version_gate_matches_the_tag_against_the_binary() {
    // Red environment: publishing a `v0.2.0` tag over a binary built from a
    // `0.1.0` manifest gives a release whose installer downloads a `v0.2.0`
    // binary that reports `0.1.0` in the panel and in `mando --version`, while
    // every other check is green. The gate is the only place that compares them.
    let scratch = Scratch::new("version-gate");
    fs::create_dir_all(scratch.join("tmp")).expect("create the temporary directory");
    let binary = scratch.join("mando");
    write_file(&binary, "#!/bin/sh\nprintf 'mando 0.1.0\\n'\n", 0o755);
    let binary_arg = binary.display().to_string();

    let matching = run_script(
        "check-release-version.sh",
        &["--tag", "v0.1.0", "--binary", &binary_arg],
        &scratch,
    );
    assert!(
        matching.status.success(),
        "a tag the binary reports must pass: {}",
        stderr(&matching)
    );

    let drifted = run_script(
        "check-release-version.sh",
        &["--tag", "v0.2.0", "--binary", &binary_arg],
        &scratch,
    );
    let errors = stderr(&drifted);
    assert!(
        !drifted.status.success(),
        "a tag the binary does not report must stop the release"
    );
    assert!(errors.contains("v0.2.0"), "{errors}");
    assert!(
        errors.contains("0.1.0"),
        "the refusal must name the version the binary reports:\n{errors}"
    );
    assert!(
        errors.contains("Cargo.toml"),
        "the refusal must name the file to change:\n{errors}"
    );

    // A pre-release tag is a version too: `v0.1.0-beta` over a `0.1.0-beta`
    // build passes, and over a plain `0.1.0` build it does not.
    let pre = scratch.join("mando-beta");
    write_file(&pre, "#!/bin/sh\nprintf 'mando 0.1.0-beta\\n'\n", 0o755);
    let pre_arg = pre.display().to_string();
    let pre_release = run_script(
        "check-release-version.sh",
        &["--tag", "v0.1.0-beta", "--binary", &pre_arg],
        &scratch,
    );
    assert!(
        pre_release.status.success(),
        "a pre-release tag must compare like any other version: {}",
        stderr(&pre_release)
    );
    let pre_over_stable = run_script(
        "check-release-version.sh",
        &["--tag", "v0.1.0-beta", "--binary", &binary_arg],
        &scratch,
    );
    assert!(
        !pre_over_stable.status.success(),
        "a pre-release tag over a stable binary is still a mismatch"
    );

    let silent = scratch.join("mando-silent");
    write_file(&silent, "#!/bin/sh\nexit 3\n", 0o755);
    let silent_arg = silent.display().to_string();
    let broken = run_script(
        "check-release-version.sh",
        &["--tag", "v0.1.0", "--binary", &silent_arg],
        &scratch,
    );
    assert!(
        !broken.status.success(),
        "a binary that cannot report its version must stop the release"
    );
}

#[test]
fn the_release_publishes_the_files_the_installer_downloads() {
    // Red environment: renaming the binary in one of the four steps (build,
    // checksums, attestation, upload) leaves the others green and the installer
    // asking for a name the release does not carry. The name is taken from
    // `install.sh` here, not typed twice.
    let text = workflow();
    let asset = install_constant("ASSET");
    let panel = install_constant("PANEL_ASSET");

    let published = block_entries(&text, "files: |");
    assert_eq!(
        published,
        vec![
            "dist/SHA256SUMS".to_owned(),
            "dist/mando-installer.sh".to_owned(),
            format!("dist/{panel}"),
            format!("dist/{asset}"),
            "dist/mando.AppImage".to_owned(),
        ],
        "the published assets must be the ones the installer and the docs name"
    );
    assert!(
        text.contains(&format!(
            "install -m 0755 \"target/$TARGET/release/mando\" dist/{asset}"
        )),
        "the build step must produce dist/{asset}"
    );

    let sums = step_body(&text, "Generate SHA256SUMS");
    for name in [
        "mando-installer.sh".to_owned(),
        "mando.AppImage".to_owned(),
        asset,
        panel,
    ] {
        assert!(
            sums.contains(&name),
            "SHA256SUMS must cover {name}:\n{sums}"
        );
    }
}

#[test]
fn the_attestation_covers_exactly_the_files_the_release_publishes() {
    // Red environment: the release publishes a file the attestation does not
    // cover, or attests a file it does not publish. Either way the provenance a
    // user checks says something other than what they downloaded.
    let text = workflow();
    let published = block_entries(&text, "files: |");
    let attested = block_entries(&text, "subject-path: |");
    assert!(
        !published.is_empty(),
        "the publish step must list its files"
    );
    assert_eq!(
        attested, published,
        "the attestation must cover the published files, no more and no fewer"
    );
}

#[test]
fn the_workflow_can_be_run_by_hand_without_publishing() {
    // Red environment: a workflow that can only run on a `v*` tag makes the
    // release the first execution of the release path, which is what this task
    // exists to prevent. A manual run must build, assemble and checksum, and must
    // not attest or publish: both would attach to a release nobody asked for.
    let text = workflow();
    assert!(
        text.contains("workflow_dispatch:"),
        "the workflow must be dispatchable by hand"
    );
    assert!(
        text.contains("MANDO_TAG:") && text.contains("inputs.tag || github.ref_name"),
        "a manual run takes the tag from its input; a tag push takes it from the ref"
    );

    for step in ["Attest the build provenance", "Publish the release assets"] {
        let body = step_body(&text, step);
        assert!(
            body.contains("if: github.event_name == 'push'"),
            "«{step}» must be skipped when the run is manual:\n{body}"
        );
    }
    assert!(
        text.contains("actions/upload-artifact"),
        "a manual run must leave the artifacts behind to be inspected"
    );
}

#[test]
fn the_release_never_allows_a_dynamic_binary() {
    // Red environment: `--allow-dynamic` added to the CI call to make a build
    // pass wraps a glibc binary in the AppImage, which then only runs on the
    // distribution that built it and contradicts S7.
    let text = workflow();
    let appimage = step_body(&text, "Build the AppImage");
    assert!(
        appimage.contains("--binary dist/"),
        "the AppImage must wrap the binary the release publishes:\n{appimage}"
    );
    assert!(
        !appimage.contains("--allow-dynamic"),
        "the release must never assemble an AppImage from a dynamic binary:\n{appimage}"
    );

    // The proof itself lives in one script now, because writing this check twice is what
    // broke the release twice: both copies looked for "statically linked" and Rust emits
    // "static-pie". The step must ask that script, not carry its own grep.
    let check = step_body(&text, "Verify the binary has no shared libraries");
    assert!(
        check.contains("scripts/check-static.sh"),
        "the release must prove the binary is static before it is published:\n{check}"
    );
    assert!(
        !check.contains("grep"),
        "and must not keep a second copy of the check:\n{check}"
    );
}

#[test]
fn the_installer_is_baked_through_the_script_that_is_tested() {
    // Red environment: baking the version with an inline `sed -g` in the
    // workflow rewrites the placeholder `resolve_version` compares against. The
    // substitution lives in `scripts/bake-installer.sh` so that the suite runs
    // the same command the release runs.
    let text = workflow();
    assert!(
        text.contains("scripts/bake-installer.sh"),
        "the workflow must bake the installer with the tested script"
    );
    assert!(
        !text.contains("@MANDO_VERSION@"),
        "the placeholder must live in install.sh only, never in the workflow"
    );
}

/// Red environment: writing the "is it static?" check twice is what broke the release
/// twice. The first copy refused the `AppImage`, the second refused the upload, and both
/// said "statically linked" while Rust emits "static-pie linked". One script owns the
/// verdict now, and this test fails if a caller goes back to grepping on its own.
#[test]
fn the_static_binary_verdict_lives_in_one_script() {
    let root = repository();
    let workflow = fs::read_to_string(root.join(".github/workflows/release-rust.yml"))
        .expect("the release workflow is in the tree");
    assert!(
        workflow.contains("scripts/check-static.sh"),
        "the release must ask the shared script whether the binary is static"
    );
    assert!(
        !workflow.contains("grep -q 'statically linked'"),
        "the workflow must not carry its own copy of the check"
    );

    let appimage = fs::read_to_string(root.join("scripts/build-appimage.sh"))
        .expect("the AppImage recipe is in the tree");
    assert!(
        appimage.contains("scripts/check-static.sh"),
        "the AppImage recipe must ask the same script"
    );
    assert!(
        !appimage.contains("grep -Eq 'statically linked|static-pie linked'"),
        "and must not keep a second copy either"
    );

    // The verdict itself, against a stubbed `file`: `static-pie linked` is accepted
    // (that is what the release builds) and a dynamic binary is refused.
    let scratch = std::env::temp_dir().join(format!("mando-static-{}", std::process::id()));
    let bin = scratch.join("bin");
    fs::create_dir_all(&bin).expect("create the stub directory");
    let stub = bin.join("file");
    let binary = scratch.join("mando");
    fs::write(&binary, b"not a real binary").expect("write the fake binary");
    let script = root.join("scripts/check-static.sh");
    let run_with = |description: &str| {
        fs::write(
            &stub,
            format!("#!/bin/sh\nprintf '%s\\n' '{description}'\n"),
        )
        .expect("write the stub");
        let mut permissions = fs::metadata(&stub).expect("stub metadata").permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&stub, permissions).expect("make the stub executable");
        std::process::Command::new("bash")
            .arg(&script)
            .arg(&binary)
            .env(
                "PATH",
                format!(
                    "{}:{}",
                    bin.display(),
                    std::env::var("PATH").unwrap_or_default()
                ),
            )
            .output()
            .expect("the script runs")
    };

    let static_pie =
        run_with("ELF 64-bit LSB pie executable, x86-64, static-pie linked, not stripped");
    assert!(
        static_pie.status.success(),
        "static-pie is what the release builds: {}",
        String::from_utf8_lossy(&static_pie.stderr)
    );
    let dynamic = run_with("ELF 64-bit LSB pie executable, x86-64, dynamically linked");
    assert!(
        !dynamic.status.success(),
        "a dynamically linked binary must be refused"
    );
    let _ = fs::remove_dir_all(&scratch);
}

/// The value of a `readonly NAME="value"` line in any script of the tree.
fn script_constant(script: &str, name: &str) -> String {
    let text = fs::read_to_string(repository().join(script))
        .unwrap_or_else(|error| panic!("{script} is readable: {error}"));
    let prefix = format!("readonly {name}=\"");
    text.lines()
        .find_map(|line| {
            line.strip_prefix(&prefix)
                .and_then(|rest| rest.strip_suffix('"'))
        })
        .unwrap_or_else(|| panic!("{script} must declare `readonly {name}=\"…\"`"))
        .to_owned()
}

#[test]
fn the_panel_artifact_is_one_name_for_the_build_the_sums_and_the_installer() {
    // Red environment: the release publishes `mando-panel.tar.gz` while the
    // installer asks for `mando-panel.tgz`, or the build script writes the name
    // the workflow does not upload. Every other check is green and the panel of a
    // downloaded installer is a 404 — the one failure this whole task exists to
    // remove, reintroduced by a rename.
    let name = script_constant("install.sh", "PANEL_ASSET");
    let built = script_constant("scripts/build-panel-package.sh", "PANEL_ASSET");
    assert_eq!(
        built, name,
        "the installer must ask for what the packaging script writes"
    );

    let text = workflow();
    let step = step_body(&text, "Package the bar panel");
    assert!(
        step.contains("scripts/build-panel-package.sh"),
        "the artifact must be built by the script the suite runs:\n{step}"
    );
    assert!(
        step.contains(&format!("dist/{name}")),
        "the build must produce dist/{name}:\n{step}"
    );
    assert!(
        !step.contains("tar "),
        "the recipe lives in the script, not in the workflow:\n{step}"
    );

    // The sums the installer verifies it against, the attestation and the upload
    // all name it, and the manual run leaves it behind for a hand test.
    let asset = format!("dist/{name}");
    let sums = step_body(&text, "Generate SHA256SUMS");
    assert!(
        sums.contains(&name),
        "SHA256SUMS must cover the panel artifact the installer verifies:\n{sums}"
    );
    for header in ["subject-path: |", "files: |"] {
        let entries = block_entries(&text, header);
        assert!(
            entries.contains(&asset),
            "«{header}» must carry {asset}:\n{}",
            entries.join("\n")
        );
    }
    let manual = step_body(&text, "Keep the artifacts of a manual run");
    assert!(
        manual.contains(&asset),
        "a manual run must leave the panel asset to be tested by hand:\n{manual}"
    );
}

#[test]
fn the_panel_artifact_carries_the_plugin_and_nothing_it_should_not() {
    // Red environment: package the plugin's folder instead of its contents and the
    // shell loads nothing; package the checkout's `__pycache__` and the release
    // ships byte code from the machine that built it. The tarball is built from a
    // copy with a `__pycache__` in it, so the exclusion is observed and not
    // assumed.
    let scratch = Scratch::new("panel-package");
    fs::create_dir_all(scratch.join("tmp")).expect("create the temporary directory");
    let source = scratch.join("build/mando-panel");
    copy_tree(
        &repository().join("packaging/omarchy-plugin/mando-panel"),
        &source,
    );
    write_file(
        &source.join("tests/__pycache__/status_contract.cpython-313.pyc"),
        "not byte code, but a file that must not travel",
        0o644,
    );
    let source_arg = source.display().to_string();
    let output = scratch.join("dist/mando-panel.tar.gz");
    let output_arg = output.display().to_string();
    let result = run_script(
        "build-panel-package.sh",
        &["--source", &source_arg, "--output", &output_arg],
        &scratch,
    );
    assert!(
        result.status.success(),
        "the panel must package: {}",
        stderr(&result)
    );

    let listing = Command::new("tar")
        .arg("-tzf")
        .arg(&output)
        .output()
        .expect("tar must be installed to read the artifact");
    assert!(
        listing.status.success(),
        "the artifact must be a readable tar.gz: {}",
        stderr(&listing)
    );
    let entries: Vec<String> = String::from_utf8_lossy(&listing.stdout)
        .lines()
        .map(|line| line.trim_end_matches('/').to_owned())
        .filter(|line| !line.is_empty())
        .collect();
    for required in [
        "mando-panel/manifest.json",
        "mando-panel/Panel.qml",
        "mando-panel/Service.qml",
        "mando-panel/mando_status.py",
        "mando-panel/mando-symbolic.svg",
        "mando-panel/i18n/es.json",
        "mando-panel/tests/status_contract.py",
    ] {
        assert!(
            entries.iter().any(|entry| entry == required),
            "the artifact must carry {required}:\n{}",
            entries.join("\n")
        );
    }
    for entry in &entries {
        assert!(
            entry == "mando-panel" || entry.starts_with("mando-panel/"),
            "the whole artifact must live under one folder the installer can point at: {entry}"
        );
        assert!(
            !entry.contains("__pycache__")
                && !Path::new(entry)
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("pyc")),
            "byte code from the build machine must not be published: {entry}"
        );
    }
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

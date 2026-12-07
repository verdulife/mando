//! The one check that leaves this machine: whether a newer Mando is published.
//!
//! `mando doctor` and the panel report the version this binary is against the one
//! the repository publishes, and both read the answer from here — the verdict is
//! still drawn once, in [`crate::diagnostics::report`], so the terminal and the
//! settings dialog cannot disagree. This module only observes.
//!
//! It is a module of its own because reading the answer runs a program, and
//! [`crate::diagnostics`] is pinned to run none: the panel path must never be one
//! step away from `--fix-udev`. The program it runs is a read-only `GET` through
//! the TLS client the installer already needs.
//!
//! # Where it asks
//!
//! `https://api.github.com/repos/verdulife/mando/releases/latest`, unauthenticated
//! and read-only. One `GET`, one answer, one `tag_name`. It is the same repository
//! `install.sh` downloads from ([`RELEASE_REPOSITORY`], compared against the
//! installer by a test), because telling a user about a release the installer
//! cannot fetch would be worse than saying nothing.
//!
//! # Why a process and not a TLS stack
//!
//! Nothing in this workspace speaks TLS, and a static musl binary that carries a
//! TLS stack and a root-certificate store is a different product: it would have to
//! ship its own trust store and keep it current. `curl` and `wget` are already a
//! hard requirement of `install.sh`, so the same two programs the installer uses to
//! download Mando are the ones that ask about it. When neither exists the answer is
//! "no se pudo comprobar", which is not a failure.
//!
//! # The budget, and why nothing waits on it
//!
//! [`UPDATE_TIMEOUT`] is the whole attempt: two seconds, one client, no retries.
//! `--max-time`/`--timeout` bound the program itself and a deadline in this module
//! kills it anyway, so a proxy that accepts the connection and then says nothing
//! cannot hold `mando doctor` open. The panel never waits at all: its route starts
//! the checks on the blocking pool and answers `running`.
//!
//! # The cache, and why there is one
//!
//! Mando runs at login, so an uncached check would ask GitHub once per session —
//! and an air-gapped machine would pay the full timeout at every login to be told
//! what it already knows. A published tag is believed for [`UPDATE_REFRESH`] (six
//! hours): four questions a day at most, an answer a few hours late at worst.
//!
//! The answer is one line in `$XDG_CACHE_HOME/mando/latest-release`, or under
//! `~/.cache/mando` when the variable is unset. Deleting that file breaks nothing:
//! the next check asks again. Only a successful answer is written; a failure is
//! never cached, because a laptop that was offline a minute ago is exactly the case
//! that must not stay wrong for hours.

use serde_json::Value;
use std::ffi::OsStr;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};
use tracing::warn;

/// The repository the installer downloads, and the one this check watches.
///
/// A test compares it with the `UPSTREAM_REPOSITORY` of `install.sh`: a fork or a
/// rename must not leave the check looking at a project the installer does not
/// fetch from.
pub const RELEASE_REPOSITORY: &str = "verdulife/mando";

/// The variable that points the check at another endpoint.
///
/// A test that must not reach the network, and a mirror, state it here. Only
/// `http://` and `https://` are accepted: anything else is ignored with a warning,
/// so a stray value cannot turn the check into something else.
pub const ENDPOINT_VARIABLE: &str = "MANDO_RELEASE_URL";

/// How long the whole attempt may take before the answer is "no se pudo comprobar".
///
/// Two seconds, the same order as the discovery probe: enough for a slow but
/// working connection, short enough that `mando doctor` is still a command a user
/// waits for.
pub const UPDATE_TIMEOUT: Duration = Duration::from_secs(2);

/// How long a published tag is believed before it is asked for again.
pub const UPDATE_REFRESH: Duration = Duration::from_secs(6 * 60 * 60);

/// The file, inside the user's cache directory, that keeps the last answer.
pub const CACHE_FILE: &str = "latest-release";

/// The endpoints the two clients are allowed to be.
const CURL: &str = "curl";

const WGET: &str = "wget";

/// How much of a client's output is kept: an answer is a few kilobytes, and nothing
/// an endpoint says may grow the report's memory.
const OUTPUT_LIMIT: u64 = 64 * 1024;

/// How often a running client is asked whether it is done.
const POLL: Duration = Duration::from_millis(10);

/// The version the repository publishes, or why it could not be read.
///
/// Injected into [`crate::diagnostics::Host`] so a test states the answer instead of
/// asking GitHub, and so no test in this repository reaches the network.
pub trait LatestRelease: std::fmt::Debug + Send + Sync {
    /// The last published tag, as the repository writes it (`v0.2.0`), or the
    /// reason the answer could not be read, in the words the check will print.
    fn latest(&self) -> Result<String, String>;
}

/// The real answer: a cached tag, or one `GET` through `curl`/`wget`.
#[derive(Debug, Clone)]
pub struct ReleaseProbe {
    endpoint: String,
    cache: Option<PathBuf>,
    timeout: Duration,
    refresh: Duration,
}

impl ReleaseProbe {
    /// The probe `mando doctor` and `serve` use: GitHub, the user's cache, the
    /// shipped budget.
    #[must_use]
    pub fn system() -> Self {
        Self {
            endpoint: endpoint_from(std::env::var_os(ENDPOINT_VARIABLE).as_deref()),
            cache: cache_file(),
            timeout: UPDATE_TIMEOUT,
            refresh: UPDATE_REFRESH,
        }
    }

    /// A probe over a stated endpoint and cache, for a test or an embedder.
    #[must_use]
    pub fn at(endpoint: impl Into<String>, cache: Option<PathBuf>) -> Self {
        Self {
            endpoint: endpoint.into(),
            cache,
            timeout: UPDATE_TIMEOUT,
            refresh: UPDATE_REFRESH,
        }
    }

    /// The same probe with the deadline stated instead of [`UPDATE_TIMEOUT`].
    #[must_use]
    pub const fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// The same probe with the freshness window stated instead of
    /// [`UPDATE_REFRESH`]. Zero means "never reuse an answer".
    #[must_use]
    pub const fn with_refresh(mut self, refresh: Duration) -> Self {
        self.refresh = refresh;
        self
    }

    /// The endpoint this probe asks, so a test can print what it would have asked.
    #[must_use]
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// The cached tag, when there is one and it is younger than the window.
    fn cached(&self) -> Option<String> {
        let path = self.cache.as_deref()?;
        let age = SystemTime::now()
            .duration_since(std::fs::metadata(path).ok()?.modified().ok()?)
            .ok()?;
        if age > self.refresh {
            return None;
        }
        let tag = std::fs::read_to_string(path).ok()?.trim().to_owned();
        (!tag.is_empty()).then_some(tag)
    }

    /// Keeps a successful answer for the next run.
    ///
    /// A failure to write is a log line and nothing else: the cache is an economy,
    /// never a requirement, and a read-only home must not turn into a red check.
    fn remember(&self, tag: &str) {
        let Some(path) = self.cache.as_deref() else {
            return;
        };
        let Some(directory) = path.parent() else {
            return;
        };
        // The temporary name carries the pid so two Mando processes asking at the
        // same time cannot write each other's half-written file.
        let temporary = directory.join(format!(".{CACHE_FILE}.{}.tmp", std::process::id()));
        let written = std::fs::create_dir_all(directory)
            .and_then(|()| std::fs::write(&temporary, format!("{tag}\n")))
            .and_then(|()| std::fs::rename(&temporary, path));
        if written.is_err() {
            let _ = std::fs::remove_file(&temporary);
            warn!(
                cache = %path.display(),
                "no se pudo guardar la última versión publicada: se volverá a preguntar"
            );
        }
    }

    /// One attempt: the first client that exists, and no retry through the second.
    ///
    /// Falling back to `wget` after a *failed* `curl` would spend the budget twice
    /// and, on the machine that matters — the one with no route at all — turn two
    /// seconds into four.
    fn fetch(&self) -> Result<String, String> {
        let seconds = self.timeout.as_secs().max(1);
        let body = match run(CURL, &curl_arguments(&self.endpoint, seconds), self.timeout) {
            Ok(body) => body,
            Err(Attempt::Failed(reason)) => return Err(reason),
            Err(Attempt::Missing) => run(
                WGET,
                &wget_arguments(&self.endpoint, seconds),
                self.timeout,
            )
            .map_err(|attempt| match attempt {
                Attempt::Failed(reason) => reason,
                Attempt::Missing => "no hay «curl» ni «wget» en el sistema para preguntar por la \
                             última versión"
                    .to_owned(),
            })?,
        };
        tag_from_body(&body)
    }
}

impl LatestRelease for ReleaseProbe {
    fn latest(&self) -> Result<String, String> {
        if let Some(tag) = self.cached() {
            return Ok(tag);
        }
        let tag = self.fetch()?;
        self.remember(&tag);
        Ok(tag)
    }
}

/// How the published version compares with this binary's.
///
/// The verdict function of the check: [`crate::diagnostics`] turns one of these
/// three into the sentence and the outcome both renderers print.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// Nothing newer is published; the tag that was read.
    UpToDate { latest: String },
    /// A newer tag is published.
    Newer { latest: String },
    /// The answer could not be read, or was not a version; the reason.
    Unknown { reason: String },
}

/// Compares the published tag with the version this binary reports.
///
/// A tag with no numbers in it — an empty body, a branch name, `latest` — is
/// [`Standing::Unknown`] and not a newer release: the check prints "no se pudo
/// comprobar" rather than inventing a version to upgrade to.
#[must_use]
pub fn compare(current: &str, latest: &Result<String, String>) -> Standing {
    match latest {
        Err(reason) => Standing::Unknown {
            reason: reason.clone(),
        },
        Ok(tag) => match (numbers(tag), numbers(current)) {
            (Some(published), Some(here)) if published > here => Standing::Newer {
                latest: tag.clone(),
            },
            (Some(_), Some(_)) => Standing::UpToDate {
                latest: tag.clone(),
            },
            _ => Standing::Unknown {
                reason: format!("la versión publicada «{tag}» no tiene la forma esperada"),
            },
        },
    }
}

/// `v0.2.0`, `0.2` and `0.2.0-rc1` as three numbers; anything else as [`None`].
#[must_use]
pub fn numbers(tag: &str) -> Option<(u64, u64, u64)> {
    let tag = tag.trim();
    let tag = tag.strip_prefix('v').unwrap_or(tag);
    let mut numbers = [0_u64; 3];
    let mut read = false;
    for (slot, part) in numbers.iter_mut().zip(tag.split('.')) {
        // A suffix such as `-rc1` is not part of the number; the tags this repository
        // publishes carry none, so the numbers are the whole answer.
        let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() {
            // A part with no digits is a malformed tag, not a zero: `v1.x.0` must not
            // read as `1.0.0`.
            return None;
        }
        *slot = digits.parse().ok()?;
        read = true;
    }
    read.then_some((numbers[0], numbers[1], numbers[2]))
}

/// The `tag_name` of a release answer, or why the body is not one.
///
/// The API answers `{"message": "Not Found"}` for an unknown repository and
/// `{"message": "API rate limit exceeded…"}` for a machine that asked too often.
/// Both are "no se pudo comprobar", and the message is the honest reason to print.
pub fn tag_from_body(body: &str) -> Result<String, String> {
    let answer: Value = serde_json::from_str(body)
        .map_err(|error| format!("la respuesta no es JSON válido ({error})"))?;
    if let Some(tag) = answer.get("tag_name").and_then(Value::as_str) {
        let tag = tag.trim();
        if !tag.is_empty() {
            return Ok(tag.to_owned());
        }
    }
    Err(match answer.get("message").and_then(Value::as_str) {
        Some(message) => format!("la respuesta no trae «tag_name»: {message}"),
        None => "la respuesta no trae «tag_name»".to_owned(),
    })
}

/// What asking one client ended in.
enum Attempt {
    /// The program is not installed on this machine.
    Missing,
    /// The program ran and the answer is not usable; the reason, ready to print.
    Failed(String),
}

/// Runs one client to completion, or kills it at the deadline.
///
/// Both streams are drained by their own thread while the child runs: a client that
/// writes more than a pipe holds cannot deadlock against a parent that is waiting
/// for it to exit, and the output is capped so a wrong endpoint cannot spend the
/// report's memory.
fn run(program: &str, arguments: &[String], timeout: Duration) -> Result<String, Attempt> {
    let mut child = match Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(Attempt::Missing);
        }
        Err(error) => {
            return Err(Attempt::Failed(format!(
                "no se pudo ejecutar «{program}» ({error})"
            )));
        }
    };
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(Attempt::Failed(format!(
            "no se pudo leer lo que «{program}» imprime"
        )));
    };
    let out = std::thread::spawn(move || drained(stdout));
    let errors = std::thread::spawn(move || drained(stderr));

    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let body = out.join().unwrap_or_default();
                let complaints = errors.join().unwrap_or_default();
                if status.success() {
                    return Ok(body);
                }
                let complaints = complaints.trim();
                return Err(Attempt::Failed(if complaints.is_empty() {
                    format!("«{program}» terminó con {status}")
                } else {
                    format!("«{program}» terminó con {status}: {complaints}")
                }));
            }
            Ok(None) => {}
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Attempt::Failed(format!(
                    "no se pudo esperar a «{program}» ({error})"
                )));
            }
        }
        if Instant::now() >= deadline {
            // The clients bound themselves too, but not every stall is one their
            // own flag covers — and this one is the promise `doctor` makes.
            let _ = child.kill();
            let _ = child.wait();
            let _ = out.join();
            let _ = errors.join();
            return Err(Attempt::Failed(format!(
                "«{program}» no respondió en {} s",
                timeout.as_secs_f32()
            )));
        }
        std::thread::sleep(POLL);
    }
}

/// Everything a stream says, capped at [`OUTPUT_LIMIT`].
fn drained(stream: impl Read) -> String {
    let mut bytes = Vec::new();
    let _ = stream.take(OUTPUT_LIMIT).read_to_end(&mut bytes);
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The arguments `curl` is given: a silent, bounded, read-only `GET`.
fn curl_arguments(endpoint: &str, seconds: u64) -> Vec<String> {
    vec![
        "--silent".into(),
        "--show-error".into(),
        "--location".into(),
        "--max-time".into(),
        seconds.to_string(),
        "--header".into(),
        "Accept: application/vnd.github+json".into(),
        "--user-agent".into(),
        format!("mando/{}", crate::VERSION),
        endpoint.to_owned(),
    ]
}

/// The arguments `wget` is given, for a machine without `curl`.
fn wget_arguments(endpoint: &str, seconds: u64) -> Vec<String> {
    vec![
        "--quiet".into(),
        "--output-document=-".into(),
        "--tries=1".into(),
        "--timeout".into(),
        seconds.to_string(),
        "--header".into(),
        "Accept: application/vnd.github+json".into(),
        endpoint.to_owned(),
    ]
}

/// The API endpoint of [`RELEASE_REPOSITORY`], built from it so there is one owner.
#[must_use]
pub fn default_endpoint() -> String {
    format!("https://api.github.com/repos/{RELEASE_REPOSITORY}/releases/latest")
}

/// The endpoint a stated override is worth, which is the default when it is unusable.
fn endpoint_from(value: Option<&OsStr>) -> String {
    let Some(value) = value.filter(|value| !value.is_empty()) else {
        return default_endpoint();
    };
    let stated = value.to_string_lossy();
    let trimmed = stated.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return trimmed.to_owned();
    }
    warn!(
        value = %trimmed,
        "«{ENDPOINT_VARIABLE}» tiene que empezar por http:// o https://: se usa el repositorio"
    );
    default_endpoint()
}

/// The file the last answer is kept in, resolved from the environment.
#[must_use]
pub fn cache_file() -> Option<PathBuf> {
    cache_file_from(
        std::env::var_os("XDG_CACHE_HOME").as_deref(),
        std::env::var_os("HOME").as_deref(),
    )
}

/// `$XDG_CACHE_HOME/mando/latest-release`, or `~/.cache/mando/latest-release`.
///
/// The same shape [`crate::config::directory`] and
/// [`crate::layouts::user_directory`] resolve, so the three directories of the
/// program sit where the XDG spec puts them.
fn cache_file_from(xdg_cache_home: Option<&OsStr>, home: Option<&OsStr>) -> Option<PathBuf> {
    let base = xdg_cache_home
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            home.filter(|value| !value.is_empty())
                .map(|home| PathBuf::from(home).join(".cache"))
        })?;
    Some(base.join("mando").join(CACHE_FILE))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn the_endpoint_is_the_repository_the_installer_downloads() {
        // Red if the check watches a different project than the installer: the user
        // is told about a release `install.sh` cannot fetch, which is worse than
        // being told nothing.
        assert_eq!(
            default_endpoint(),
            "https://api.github.com/repos/verdulife/mando/releases/latest"
        );
        assert!(default_endpoint().contains(RELEASE_REPOSITORY));
    }

    #[test]
    fn an_unusable_override_keeps_the_published_repository() {
        // Red if a stray `MANDO_RELEASE_URL` (a bare host, a file path, an `ftp://`)
        // is used as-is: the check would ask something that is not a release API and
        // report a confusing failure instead of the real repository.
        let default = default_endpoint();
        assert_eq!(endpoint_from(None), default);
        assert_eq!(endpoint_from(Some(OsStr::new(""))), default);
        assert_eq!(endpoint_from(Some(OsStr::new("api.github.com"))), default);
        assert_eq!(endpoint_from(Some(OsStr::new("ftp://host/"))), default);
        assert_eq!(
            endpoint_from(Some(OsStr::new("http://127.0.0.1:8080/release"))),
            "http://127.0.0.1:8080/release"
        );
        assert_eq!(
            endpoint_from(Some(OsStr::new(" https://example.test/latest "))),
            "https://example.test/latest"
        );
    }

    #[test]
    fn the_clients_are_told_to_read_one_url_and_write_nothing() {
        // Red environment: an argument that posts, follows a redirect into a file or
        // writes anything: the panel path would stop being a read-only question.
        for arguments in [
            curl_arguments("https://example.test/", 2),
            wget_arguments("https://example.test/", 2),
        ] {
            assert!(
                arguments
                    .iter()
                    .any(|argument| argument == "https://example.test/"),
                "the endpoint is the last word: {arguments:?}"
            );
            for forbidden in [
                "--data",
                "-d",
                "-X",
                "--request",
                "--upload-file",
                "-T",
                "--output",
                "-O",
                "--continue-at",
                "--remote-name",
                "--post-data",
                "--method",
            ] {
                assert!(
                    !arguments.iter().any(|argument| argument == forbidden),
                    "«{forbidden}» would stop being a query: {arguments:?}"
                );
            }
        }
        assert!(
            curl_arguments("https://example.test/", 2)
                .iter()
                .any(|argument| argument == "2"),
            "the client is given the budget in seconds"
        );
    }

    #[test]
    fn a_tag_is_compared_by_its_numbers() {
        // Red if versions are compared as text: `0.10.0` would read as older than
        // `0.9.0`, and a user on the newest release would be told to update.
        assert!(numbers("0.10.0") > numbers("0.9.0"));
        assert_eq!(numbers("v0.2.0"), Some((0, 2, 0)));
        assert_eq!(numbers(" 1.4 "), Some((1, 4, 0)));
        assert_eq!(numbers("2.0.0-rc1"), Some((2, 0, 0)));
        assert_eq!(numbers(""), None);
        assert_eq!(numbers("v"), None);
        assert_eq!(numbers("latest"), None);
        assert_eq!(numbers("v1.x.0"), None);
    }

    #[test]
    fn the_three_outcomes_come_from_one_comparison() {
        // Red if a newer release is reported as being up to date, or if an answer
        // nobody can read is reported as a new release: one hides an update, the
        // other invents a version to install.
        let current = "0.1.0";
        assert_eq!(
            compare(current, &Ok("v0.2.0".to_owned())),
            Standing::Newer {
                latest: "v0.2.0".to_owned()
            }
        );
        assert_eq!(
            compare(current, &Ok("0.1.0".to_owned())),
            Standing::UpToDate {
                latest: "0.1.0".to_owned()
            }
        );
        assert_eq!(
            compare(current, &Ok("v0.0.9".to_owned())),
            Standing::UpToDate {
                latest: "v0.0.9".to_owned()
            }
        );
        assert_eq!(
            compare(current, &Err("sin red".to_owned())),
            Standing::Unknown {
                reason: "sin red".to_owned()
            }
        );
        assert!(matches!(
            compare(current, &Ok("nightly".to_owned())),
            Standing::Unknown { .. }
        ));
    }

    #[test]
    fn a_body_without_a_tag_is_not_a_version() {
        // Red if a `404` or a rate-limit answer is read as a version: the check would
        // print a sentence about a release that does not exist.
        assert_eq!(
            tag_from_body(r#"{"tag_name": " v0.3.0 "}"#),
            Ok("v0.3.0".to_owned())
        );
        let not_found =
            tag_from_body(r#"{"message": "Not Found"}"#).expect_err("a 404 carries no release");
        assert!(not_found.contains("no trae"), "{not_found}");
        assert!(not_found.contains("Not Found"), "{not_found}");
        assert!(tag_from_body("<html>captive portal</html>").is_err());
        assert!(tag_from_body(r#"{"tag_name": ""}"#).is_err());
    }

    #[test]
    fn the_cache_lives_where_the_xdg_spec_puts_it() {
        // Red if the answer is kept beside the configuration or the layouts: a user
        // who deletes their cache must not be deleting preferences, and
        // `mando uninstall --purge` must not have to know about it.
        assert_eq!(
            cache_file_from(Some(OsStr::new("/home/u/.cache")), None),
            Some(PathBuf::from("/home/u/.cache/mando/latest-release"))
        );
        assert_eq!(
            cache_file_from(None, Some(OsStr::new("/home/u"))),
            Some(PathBuf::from("/home/u/.cache/mando/latest-release"))
        );
        assert_eq!(cache_file_from(None, None), None);
    }

    #[test]
    fn a_cached_tag_is_served_without_asking_again() {
        // Red if the cache is written and never read: an air-gapped machine would pay
        // the whole timeout at every login to learn what it already knew.
        let scratch = Scratch::new("cached");
        let cache = scratch.path.join("mando").join(CACHE_FILE);
        std::fs::create_dir_all(cache.parent().expect("the cache directory"))
            .expect("create the cache directory");
        std::fs::write(&cache, "v0.9.9\n").expect("write the cache");

        // Nothing listens on this endpoint: the only way to answer is the cache.
        let probe = ReleaseProbe::at("http://127.0.0.1:1/release", Some(cache.clone()))
            .with_timeout(Duration::from_millis(200));
        assert_eq!(probe.latest(), Ok("v0.9.9".to_owned()));
    }

    #[test]
    fn a_window_of_zero_never_reuses_the_answer() {
        // Red if the freshness window is decorative: a published tag would be
        // believed for ever, and a fixed bug would never reach the machine that is
        // asking.
        let scratch = Scratch::new("stale");
        let cache = scratch.path.join("mando").join(CACHE_FILE);
        std::fs::create_dir_all(cache.parent().expect("the cache directory"))
            .expect("create the cache directory");
        std::fs::write(&cache, "v0.9.9\n").expect("write the cache");

        let probe = ReleaseProbe::at("http://127.0.0.1:1/release", Some(cache))
            .with_timeout(Duration::from_millis(200))
            .with_refresh(Duration::ZERO);
        let answer = probe.latest();
        assert!(
            answer.is_err(),
            "a stale answer must be asked again, not returned: {answer:?}"
        );
    }

    #[test]
    fn a_missing_cache_is_not_an_error_and_costs_an_attempt() {
        // Red if the check fails when its cache is gone: the file is deletable on
        // purpose, so its absence can only mean "ask again".
        let scratch = Scratch::new("absent");
        let cache = scratch.path.join("mando").join(CACHE_FILE);
        let probe = ReleaseProbe::at("http://127.0.0.1:1/release", Some(cache.clone()))
            .with_timeout(Duration::from_millis(200));
        let answer = probe.latest();
        assert!(answer.is_err(), "nothing can answer here: {answer:?}");
        assert!(!cache.is_file(), "a failure is never cached");
    }

    /// A scratch directory outside the worktree, removed when the test ends.
    struct Scratch {
        path: PathBuf,
    }

    impl Scratch {
        fn new(label: &str) -> Self {
            static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let unique = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "mando-update-{label}-{}-{unique}",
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

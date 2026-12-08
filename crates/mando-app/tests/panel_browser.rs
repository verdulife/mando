//! Browser smoke test for the admin panel.
//!
//! Every behaviour of `/admin` had only ever been checked against the *served
//! text*: the markup, the dictionary, the strings a handler writes. That cannot
//! see a card whose drawing collapses, a 16:9 frame that is not 16:9, a drag that
//! no longer starts or a deletion that removes the wrong area. This test drives a
//! real headless Chromium over the `DevTools` protocol and asserts on what the page
//! actually becomes.
//!
//! It is the only test in the tree that needs a browser. Discovery is:
//! `MANDO_CHROMIUM` if set, then a short list of known names on `PATH`, then the
//! Playwright cache under `~/.cache/ms-playwright`. When none is found the test
//! fails and says how to provide one; `MANDO_SKIP_BROWSER_TESTS=1` opts out
//! locally, and setting it under `CI` is an error, because CI must never skip
//! this test.
//!
//! Every process is started in its own session: the server by a `Child` handle,
//! Chromium in its own process group so its children die with it. Ports are
//! always allocated by the kernel, never fixed.

#![cfg(target_os = "linux")]

use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

/// How long a freshly started server may take to answer `/health`.
const STARTUP: Duration = Duration::from_secs(20);
/// How long Chromium may take to publish its `DevTools` port and first tab.
const BROWSER_STARTUP: Duration = Duration::from_secs(30);
/// How long a page condition may take before the test calls it hung.
const PAGE_TIMEOUT: Duration = Duration::from_secs(15);
/// How long a single socket read may block.
const SOCKET_TIMEOUT: Duration = Duration::from_secs(10);
/// The product's promise: a press reaches the drawing within a second.
const PRESS_WINDOW: Duration = Duration::from_secs(1);

/// The drawing is built, so a press can be painted at all.
const PREVIEW_READY: &str = r"(() => {
  const preview = document.querySelector('mando-preview');
  return Boolean(preview && preview.shadowRoot && preview.shadowRoot.getElementById('BBottom'));
})()";

/// The face button named `BA` is lit. At rest its path carries a `fill-opacity`
/// of `0.1`; a press lifts it to `1`, which is what the panel actually shows.
const PREVIEW_BA_LIT: &str = r"(() => {
  const preview = document.querySelector('mando-preview');
  const group = preview && preview.shadowRoot && preview.shadowRoot.getElementById('BBottom');
  const path = group && group.querySelector('path');
  return Boolean(path) && getComputedStyle(path).fillOpacity === '1';
})()";

/// The number of columns and rows the grid resolved to, plus the geometry the
/// shape assertions need: how much of the grid one card occupies and whether two
/// cards sit on the same row.
const GRID_SHAPE: &str = r"(() => {
  const list = document.getElementById('clients-list');
  const cards = [...list.children];
  const columns = getComputedStyle(list).gridTemplateColumns.split(' ').length;
  const rows = getComputedStyle(list).gridTemplateRows.split(' ').length;
  const listWidth = list.getBoundingClientRect().width;
  const widths = cards.map((card) => card.getBoundingClientRect().width);
  const tops = cards.map((card) => card.getBoundingClientRect().top);
  return { count: cards.length, columns, rows, listWidth, widths, tops };
})()";

/// The composition frame's border box and how far it is from exact 16:9.
const FRAME: &str = r"(() => {
  const frame = document.getElementById('builder-preview');
  const box = frame.getBoundingClientRect();
  return { width: box.width, height: box.height, delta: Math.abs(box.width - box.height * 16 / 9) };
})()";

/// What the editor's drawing layer actually contains: 72 cells and the real
/// components the grid engine built, not a picture of them.
const EDITOR_DRAWING: &str = r"(() => {
  const grid = document.getElementById('builder-grid');
  return {
    cells: grid.querySelectorAll('[data-r]').length,
    controls: grid.querySelectorAll('#app mando-button, #app mando-pad, #app mando-joystick').length
  };
})()";

/// The components inside the editor's drawing, so a deletion can be compared
/// before and after without looking at the editor's private model.
const EDITOR_COMPONENTS: &str = r"(() => {
  const app = document.querySelector('#builder-grid #app');
  return {
    buttons: [...app.querySelectorAll('mando-button')].map((button) => button.getAttribute('name')).sort(),
    pads: app.querySelectorAll('mando-pad').length,
    joysticks: app.querySelectorAll('mando-joystick').length
  };
})()";

/// The entry the panel marks as the layout this device uses.
const SIDEBAR_USING: &str = r#"(() => {
  const entry = document.querySelector('[data-builder-layout="__ID__"]');
  return {
    current: Boolean(entry) && entry.getAttribute('aria-current') === 'true',
    marked: Boolean(entry) && Boolean(entry.querySelector('.builder-mark-using'))
  };
})()"#;

/// The marks on the layout the editor holds after choosing another one.
const SIDEBAR_AFTER_CHOICE: &str = r#"(() => {
  const device = document.querySelector('[data-builder-layout="__DEVICE__"]');
  const chosen = document.querySelector('[data-builder-layout="__CHOSEN__"]');
  return {
    deviceCurrent: Boolean(device) && device.getAttribute('aria-current') === 'true',
    deviceMarked: Boolean(device) && Boolean(device.querySelector('.builder-mark-using')),
    chosenMarked: Boolean(chosen) && Boolean(chosen.querySelector('.builder-mark-using')),
    chosenEditing: Boolean(chosen) && chosen.getAttribute('data-editing') === 'true'
  };
})()"#;

/// A scratch directory outside the worktree, removed when the test ends.
struct Scratch {
    root: PathBuf,
}

impl Scratch {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "mando-panel-browser-{label}-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("create the scratch directory");
        Self { root }
    }

    fn join(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }

    /// The environment of a session with no bus and no desktop, so no test writes
    /// to the real user's configuration and none depends on a tray.
    ///
    /// `MANDO_RELEASE_URL` points the published-version check at a closed loopback
    /// port: the panel's diagnosis runs the real checks, and this suite must not ask
    /// GitHub. A closed port answers at once, so the eighth row is the "no se pudo
    /// comprobar" sentence on every machine, with or without a network — which is
    /// also what an offline user reads.
    fn command(&self) -> Command {
        let mut command = Command::new(binary());
        command
            .env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("LC_ALL", "C.UTF-8")
            .env("HOME", self.join("home"))
            .env("XDG_CONFIG_HOME", self.join("config"))
            .env("XDG_DATA_HOME", self.join("data"))
            .env("XDG_CACHE_HOME", self.join("cache"))
            .env("XDG_RUNTIME_DIR", self.join("runtime"))
            .env("MANDO_RELEASE_URL", "http://127.0.0.1:1/releases/latest")
            .env("MANDO_LOG", "info")
            .env_remove("DBUS_SESSION_BUS_ADDRESS");
        for directory in ["home", "config", "data", "cache", "runtime"] {
            fs::create_dir_all(self.join(directory)).expect("create the scratch session");
        }
        command
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_mando"))
}

/// A port nothing listens on right now.
fn free_port() -> u16 {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a free port");
    let port = listener.local_addr().expect("the bound address").port();
    drop(listener);
    port
}

/// One loopback request with `Connection: close`, no client crate.
///
/// The body is read by `Content-Length` when the server sends one, because
/// Chromium ignores `Connection: close` and keeps the socket open; waiting for
/// EOF there would block until the read timeout.
fn http_get(port: u16, path: &str) -> Option<String> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(1)).ok()?;
    stream.set_read_timeout(Some(SOCKET_TIMEOUT)).ok()?;
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    )
    .ok()?;
    let mut raw = Vec::new();
    let mut chunk = [0_u8; 4096];
    loop {
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            break;
        }
        raw.extend_from_slice(&chunk[..read]);
        if let Some(body) = complete_body(&raw) {
            return Some(body);
        }
    }
    let text = String::from_utf8(raw).ok()?;
    text.split_once("\r\n\r\n").map(|(_, body)| body.to_owned())
}

/// The body of a response whose `Content-Length` the buffer already satisfies.
fn complete_body(raw: &[u8]) -> Option<String> {
    let position = raw.windows(4).position(|window| window == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&raw[..position]).ok()?;
    let length = head.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if !name.eq_ignore_ascii_case("content-length") {
            return None;
        }
        value.trim().parse::<usize>().ok()
    })?;
    let body = raw.get(position + 4..position + 4 + length)?;
    String::from_utf8(body.to_vec()).ok()
}

fn wait_for_health(port: u16) -> bool {
    let deadline = Instant::now() + STARTUP;
    while Instant::now() < deadline {
        if let Some(body) = http_get(port, "/health")
            && body.contains("\"status\":\"ok\"")
        {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

/// The real binary, serving on a port the kernel chose, in a scratch session.
struct Server {
    child: Child,
    port: u16,
}

impl Server {
    fn start(scratch: &Scratch, label: &str) -> Self {
        let port = free_port();
        let log = File::create(scratch.join(&format!("server-{label}.log")))
            .expect("create the server log");
        let stderr = log.try_clone().expect("clone the server log");
        let mut child = scratch
            .command()
            .args(["serve", "--port", &port.to_string()])
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(stderr))
            .spawn()
            .expect("the binary must run");
        if !wait_for_health(port) {
            let message = fs::read_to_string(scratch.join(&format!("server-{label}.log")))
                .unwrap_or_default();
            let _ = child.kill();
            let _ = child.wait();
            panic!("the server never answered /health on port {port}: {message}");
        }
        Self { child, port }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The phone app speaks the language the panel stored, from the one dictionary.
///
/// Red environment: an `index.html` that never reads the stored language (the pad
/// says «Conectando...» under an English panel), a dictionary module that is not the
/// panel's (two copies of the same sentences, one of them stale), or a bootstrap that
/// runs after the component so the chip is painted in Spanish and corrected on the
/// next socket event. None of those is visible in the served text.
#[test]
fn the_phone_speaks_the_language_the_panel_chose() {
    let Some(chrome) = chromium() else { return };
    let scratch = Scratch::new("phone-language");
    // The setting the panel writes, before the server starts: the language is the
    // server's, not the browser's, so nothing here depends on `Accept-Language` or on
    // a hand-driven click.
    let config = scratch.join("config/mando");
    fs::create_dir_all(&config).expect("create the config directory");
    fs::write(
        config.join("config.toml"),
        "version = 2\ndefault_layout = \"default\"\nlanguage = \"en\"\nsound_enabled = true\nvibration_enabled = true\n",
    )
    .expect("write the config file");

    let server = Server::start(&scratch, "phone-language");
    let browser = Browser::start(&chrome, &scratch);
    let mut page = open_admin(&server, &browser, "/");

    // The pad's own words, painted from the dictionary in the stored language.
    page.wait_for(
        "document.getElementById('status') && document.getElementById('status').textContent === 'Connected'",
        PAGE_TIMEOUT,
        "the pad to greet in English",
    );
    let lang = page.evaluate("document.documentElement.lang");
    assert_eq!(
        lang.as_str(),
        Some("en"),
        "the page must declare the language it is speaking: {lang}"
    );

    // The drawing is built too, so the page is the real pad and not a stalled
    // bootstrap: a translation that never finishes rendering is a blank screen.
    page.wait_for(
        "document.querySelector('#app mando-button, #app mando-pad, #app mando-joystick') !== null",
        PAGE_TIMEOUT,
        "the layout to be drawn",
    );

    // The server's greeting uses the same setting: the socket speaks the language of
    // the page that opened it. The number is the pad's place in the roster — the page
    // itself already holds one — so only the sentence is asserted.
    let phone = Phone::connect(server.port);
    let greeting = phone
        .hello
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(
        greeting.starts_with("Connected as Mando "),
        "the greeting travels in the stored language, not in the browser's: {greeting:?}"
    );
}

/// `MANDO_CHROMIUM`, then the usual names on `PATH`, then the Playwright cache.
///
/// Returns `None` only when the local opt-out is set; every other way of not
/// finding a browser panics with how to provide one.
/// A smoke test that hangs is worse than one that fails: CI waits for its step limit,
/// the log stays empty, and nobody learns which line was stuck. One watchdog for the
/// whole binary, started by the first test, aborts it after the budget with a message
/// naming the last milestone reached.
const WATCHDOG: Duration = Duration::from_secs(180);

fn breadcrumb(phase: &str) {
    static START: std::sync::Once = std::sync::Once::new();
    START.call_once(|| {
        std::thread::spawn(|| {
            std::thread::sleep(WATCHDOG);
            eprintln!(
                "[panel] the smoke test has not finished in {} s: the browser or the page is blocked",
                WATCHDOG.as_secs()
            );
            // Aborting fails the suite with a signal, which is the only way out of a
            // thread stuck inside a blocking read.
            std::process::abort();
        });
    });
    eprintln!("[panel] {phase}");
}

fn chromium() -> Option<PathBuf> {
    let ci = std::env::var_os("CI").is_some_and(|value| !value.is_empty() && value != "0");
    let opted_out = std::env::var_os("MANDO_SKIP_BROWSER_TESTS")
        .is_some_and(|value| !value.is_empty() && value != "0");

    if opted_out {
        assert!(
            !ci,
            "CI must run the panel smoke test, but MANDO_SKIP_BROWSER_TESTS is set"
        );
        eprintln!("panel smoke test skipped: MANDO_SKIP_BROWSER_TESTS is set");
        return None;
    }

    if let Some(path) = std::env::var_os("MANDO_CHROMIUM") {
        let path = PathBuf::from(path);
        assert!(
            path.is_file(),
            "MANDO_CHROMIUM points at {}, which is not a file",
            path.display()
        );
        return Some(path);
    }

    for name in [
        "chromium",
        "chromium-browser",
        "google-chrome",
        "google-chrome-stable",
        "chrome",
    ] {
        if let Some(path) = on_path(name) {
            return Some(path);
        }
    }

    if let Some(path) = playwright_chromium() {
        return Some(path);
    }

    panic!(
        "no Chromium found for the panel smoke test: set MANDO_CHROMIUM=/path/to/chrome, install \
         Chromium or Google Chrome, or set MANDO_SKIP_BROWSER_TESTS=1 to skip it locally. CI never \
         skips this test."
    );
}

fn on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|directory| directory.join(name))
        .find(|candidate| candidate.is_file())
}

/// The full Chromium the Playwright cache keeps on this machine. The headless
/// shell is deliberately not used: it cannot render the panel's shadow roots and
/// CSS the way the browser a person runs does.
fn playwright_chromium() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    let cache = PathBuf::from(home).join(".cache/ms-playwright");
    let entries = fs::read_dir(cache).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("chromium-") {
            continue;
        }
        for relative in ["chrome-linux64/chrome", "chrome-linux/chrome"] {
            let candidate = entry.path().join(relative);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// A headless Chromium on a port the browser chose, in its own process group so
/// its children are killed with it.
struct Browser {
    child: Child,
    port: u16,
}

impl Browser {
    fn start(chrome: &Path, scratch: &Scratch) -> Self {
        let profile = scratch.join("chrome-profile");
        fs::create_dir_all(&profile).expect("create the browser profile");
        let home = scratch.join("chrome-home");
        fs::create_dir_all(&home).expect("create the browser home");
        let config = scratch.join("chrome-config");
        fs::create_dir_all(&config).expect("create the browser config");
        let cache = scratch.join("chrome-cache");
        fs::create_dir_all(&cache).expect("create the browser cache");
        let runtime = scratch.join("chrome-runtime");
        fs::create_dir_all(&runtime).expect("create the browser runtime");
        let log = File::create(scratch.join("chrome.log")).expect("create the browser log");
        let stderr = log.try_clone().expect("clone the browser log");
        let child = Command::new(chrome)
            // A browser inherits `HOME` for its crash database and its profile
            // defaults; pointing all of it inside the scratch directory keeps the
            // test off the real user's configuration.
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", &config)
            .env("XDG_CACHE_HOME", &cache)
            .env("XDG_RUNTIME_DIR", &runtime)
            .args([
                "--headless=new",
                "--no-sandbox",
                // Chrome 111+ refuses a DevTools websocket that carries an Origin
                // unless the flag says otherwise; harmless when it does not.
                "--remote-allow-origins=*",
                "--disable-gpu",
                "--disable-dev-shm-usage",
                "--no-first-run",
                "--no-default-browser-check",
                "--window-size=1440,900",
                "--remote-debugging-port=0",
            ])
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg("about:blank")
            .process_group(0)
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(stderr))
            .spawn()
            .expect("Chromium must run");
        let port = Self::wait_for_port(&profile, scratch);
        Self { child, port }
    }

    fn wait_for_port(profile: &Path, scratch: &Scratch) -> u16 {
        let announced = profile.join("DevToolsActivePort");
        let deadline = Instant::now() + BROWSER_STARTUP;
        while Instant::now() < deadline {
            if let Ok(contents) = fs::read_to_string(&announced)
                && let Some(port) = contents.lines().next().and_then(|line| line.parse().ok())
            {
                return port;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let log = fs::read_to_string(scratch.join("chrome.log")).unwrap_or_default();
        panic!(
            "Chromium never published its DevTools port in {}: {log}",
            announced.display()
        );
    }

    /// The WebSocket of the first page target, once Chromium has one.
    fn page_web_socket(&self) -> String {
        breadcrumb("chromium is listening; waiting for a page target");
        let deadline = Instant::now() + BROWSER_STARTUP;
        while Instant::now() < deadline {
            if let Some(body) = http_get(self.port, "/json/list")
                && let Ok(targets) = serde_json::from_str::<Value>(&body)
                && let Some(url) = targets
                    .as_array()
                    .and_then(|list| {
                        list.iter().find(|target| {
                            target.get("type").and_then(Value::as_str) == Some("page")
                        })
                    })
                    .and_then(|target| target.get("webSocketDebuggerUrl"))
                    .and_then(Value::as_str)
            {
                return url.to_owned();
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("Chromium never exposed a page target on port {}", self.port);
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        // `--remote-debugging-port=0` and a fresh profile make Chromium a
        // process-group leader; killing the group takes the renderer, the GPU
        // process and the zygote with it instead of orphaning them.
        let group = format!("-{}", self.child.id());
        let killed = Command::new("kill")
            .args(["-KILL", &group])
            .status()
            .is_ok_and(|status| status.success());
        if !killed {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

/// A blocking `DevTools` client: JSON-RPC over the page's WebSocket, nothing more.
struct Cdp {
    socket: WebSocket<MaybeTlsStream<TcpStream>>,
    next_id: u64,
}

impl Cdp {
    fn connect(url: &str) -> Self {
        // The handshake is done here and not by `tungstenite::connect`, because that
        // helper reads and writes with no deadline and the deadline can only be set on
        // a socket that already exists. On a runner that accepted the connection and
        // then said nothing, it waited until the watchdog killed the suite.
        let rest = url.strip_prefix("ws://").expect("a ws:// DevTools url");
        let (authority, path) = rest
            .split_once('/')
            .map_or((rest, "/"), |(authority, path)| (authority, path));
        let target = std::net::ToSocketAddrs::to_socket_addrs(&authority)
            .expect("the DevTools authority resolves")
            .next()
            .expect("the DevTools authority has an address");
        let stream = TcpStream::connect_timeout(&target, SOCKET_TIMEOUT)
            .expect("connect to the DevTools port");
        set_timeouts_raw(&stream);
        // A hand-built request has to carry the handshake headers itself: passing a
        // bare one to `client` fails with "invalid sec-websocket-key", which is how
        // this was found. The key only has to be 16 bytes in base64.
        let request = tungstenite::http::Request::builder()
            .uri(format!("ws://{authority}/{path}"))
            .header("host", authority)
            .header("upgrade", "websocket")
            .header("connection", "Upgrade")
            .header("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==")
            .header("sec-websocket-version", "13")
            .body(())
            .expect("a websocket handshake request");
        let (socket, _) = tungstenite::client(request, MaybeTlsStream::Plain(stream))
            .expect("complete the DevTools handshake");
        Self { socket, next_id: 1 }
    }

    fn call(&mut self, method: &str, params: &Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        let payload = json!({ "id": id, "method": method, "params": params }).to_string();
        self.socket
            .send(Message::Text(payload.into()))
            .unwrap_or_else(|error| panic!("CDP {method} could not be sent: {error}"));
        loop {
            let text = match self.socket.read() {
                Ok(Message::Text(text)) => text,
                Ok(Message::Close(frame)) => {
                    panic!("CDP {method}: the browser closed the socket: {frame:?}")
                }
                Ok(_) => continue,
                Err(error) => panic!("CDP {method}: {error}"),
            };
            let message: Value =
                serde_json::from_str(text.as_str()).expect("the browser sends JSON");
            if message.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            if let Some(error) = message.get("error") {
                panic!("CDP {method} failed: {error}");
            }
            return message.get("result").cloned().unwrap_or(Value::Null);
        }
    }

    fn evaluate(&mut self, expression: &str) -> Value {
        let result = self.call(
            "Runtime.evaluate",
            &json!({
                "expression": expression,
                "awaitPromise": true,
                "returnByValue": true,
            }),
        );
        if let Some(exception) = result.get("exceptionDetails") {
            panic!("the page threw while evaluating `{expression}`: {exception}");
        }
        result
            .get("result")
            .and_then(|value| value.get("value"))
            .cloned()
            .unwrap_or(Value::Null)
    }

    fn navigate(&mut self, url: &str) {
        breadcrumb(&format!(
            "DevTools connected; enabling the page domain for {url}"
        ));
        self.call("Page.enable", &json!({}));
        breadcrumb("page domain enabled; asking for the navigation");
        let result = self.call("Page.navigate", &json!({ "url": url }));
        breadcrumb("navigation answered; waiting for the page to finish loading");
        if let Some(error) = result.get("errorText").and_then(Value::as_str) {
            panic!("the browser refused to open {url}: {error}");
        }
        self.wait_for(
            "document.readyState === 'complete'",
            PAGE_TIMEOUT,
            "the page to finish loading",
        );
    }

    /// Polls a boolean expression until it holds, and fails with `description`
    /// after `timeout` instead of letting a hung page hang the suite.
    fn wait_for(&mut self, expression: &str, timeout: Duration, description: &str) -> Duration {
        let started = Instant::now();
        let mut last_report = Instant::now();
        loop {
            if last_report.elapsed() >= Duration::from_secs(15) {
                last_report = Instant::now();
                breadcrumb(&format!(
                    "still waiting for {description} after {:?}",
                    started.elapsed()
                ));
            }
            if self.evaluate(&format!("Boolean({expression})")) == Value::Bool(true) {
                return started.elapsed();
            }
            assert!(
                started.elapsed() <= timeout,
                "timed out after {timeout:?} waiting for {description}"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// The timeouts, applied to the raw socket: the handshake happens before a
/// `WebSocket` exists, and the handshake is exactly where a silent peer used to hang.
fn set_timeouts_raw(stream: &TcpStream) {
    let _ = stream.set_read_timeout(Some(SOCKET_TIMEOUT));
    let _ = stream.set_write_timeout(Some(SOCKET_TIMEOUT));
}

fn set_timeouts(socket: &WebSocket<MaybeTlsStream<TcpStream>>) {
    if let MaybeTlsStream::Plain(stream) = socket.get_ref() {
        let _ = stream.set_read_timeout(Some(SOCKET_TIMEOUT));
        let _ = stream.set_write_timeout(Some(SOCKET_TIMEOUT));
    }
}

/// A phone driving one session over `/ws`, speaking the browser protocol.
struct Phone {
    socket: WebSocket<MaybeTlsStream<TcpStream>>,
    hello: Value,
}

impl Phone {
    fn connect(port: u16) -> Self {
        let (mut socket, _) =
            tungstenite::connect(format!("ws://127.0.0.1:{port}/ws")).expect("connect a phone");
        set_timeouts(&socket);
        socket
            .send(Message::Text(
                json!({
                    "type": "device_info",
                    "userAgent": "mando-panel-browser-test",
                    "platform": "Linux",
                    "maxTouchPoints": 0,
                    "isIOS": false,
                    "layout": "default",
                })
                .to_string()
                .into(),
            ))
            .expect("introduce the phone");
        let hello = wait_for_message(&mut socket, "hello");
        Self { socket, hello }
    }

    fn send(&mut self, message: &Value) {
        self.socket
            .send(Message::Text(message.to_string().into()))
            .expect("send to the server");
    }
}

fn wait_for_message(socket: &mut WebSocket<MaybeTlsStream<TcpStream>>, kind: &str) -> Value {
    loop {
        match socket.read().expect("read from the server") {
            Message::Text(text) => {
                let message: Value =
                    serde_json::from_str(text.as_str()).expect("the server sends JSON");
                if message.get("type").and_then(Value::as_str) == Some(kind) {
                    return message;
                }
            }
            Message::Close(frame) => panic!("the server closed the socket: {frame:?}"),
            _ => {}
        }
    }
}

/// Opens the panel on a fresh browser tab and waits for it to load.
fn open_admin(server: &Server, browser: &Browser, path: &str) -> Cdp {
    breadcrumb(&format!("navigating to {path}"));
    let mut page = Cdp::connect(&browser.page_web_socket());
    page.navigate(&format!("http://127.0.0.1:{}{path}", server.port));
    page
}

fn components(page: &mut Cdp) -> Value {
    page.evaluate(EDITOR_COMPONENTS)
}

fn numbers(page: &mut Cdp, key: &str) -> Vec<f64> {
    page.evaluate(GRID_SHAPE)
        .get(key)
        .and_then(Value::as_array)
        .expect("a list of measurements")
        .iter()
        .map(|value| value.as_f64().expect("a measurement"))
        .collect()
}

#[test]
fn a_connected_pad_becomes_a_card_and_a_press_lights_its_drawing() {
    // Red environment: a card that is created but never painted (the artwork route
    // missing, the shadow root not built), a press that never reaches `/ws/admin`,
    // or a preview that receives the state but never repaints. Any of those leaves
    // the panel looking connected while the drawing stays cold, which the text
    // assertions on the served page cannot see.
    let Some(chrome) = chromium() else { return };
    let scratch = Scratch::new("card");
    let server = Server::start(&scratch, "card");
    let browser = Browser::start(&chrome, &scratch);
    let mut phone = Phone::connect(server.port);
    let mut page = open_admin(&server, &browser, "/admin");

    page.wait_for(
        "document.querySelectorAll('#clients-list > div').length === 1",
        PAGE_TIMEOUT,
        "one card for the connected pad",
    );
    page.wait_for(
        PREVIEW_READY,
        PAGE_TIMEOUT,
        "the card's drawing to be built",
    );

    phone.send(&json!({ "type": "button_down", "button": "BA" }));
    let lit = page.wait_for(
        PREVIEW_BA_LIT,
        PRESS_WINDOW + Duration::from_secs(2),
        "a press on BA to light the drawing",
    );
    assert!(
        lit <= PRESS_WINDOW,
        "the press must light the drawing within a second, took {lit:?}"
    );
    phone.send(&json!({ "type": "button_up", "button": "BA" }));

    let shape = page.evaluate(GRID_SHAPE);
    assert_eq!(shape.get("columns").and_then(Value::as_u64), Some(1));
    assert_eq!(shape.get("rows").and_then(Value::as_u64), Some(1));
    let width = shape
        .get("listWidth")
        .and_then(Value::as_f64)
        .expect("the grid width");
    let card_width = shape
        .get("widths")
        .and_then(Value::as_array)
        .and_then(|widths| widths.first())
        .and_then(Value::as_f64)
        .expect("the card width");
    assert!(
        (width - card_width).abs() <= 2.0,
        "one pad must fill the grid: grid {width}px, card {card_width}px"
    );

    let _second = Phone::connect(server.port);
    page.wait_for(
        "document.querySelectorAll('#clients-list > div').length === 2",
        PAGE_TIMEOUT,
        "a second card",
    );
    let both = page.evaluate(GRID_SHAPE);
    assert_eq!(both.get("columns").and_then(Value::as_u64), Some(2));
    assert_eq!(both.get("rows").and_then(Value::as_u64), Some(1));
    let tops = numbers(&mut page, "tops");
    assert_eq!(tops.len(), 2);
    assert!(
        (tops[0] - tops[1]).abs() <= 1.0,
        "two pads must share the row, not stack: {tops:?}"
    );
}

#[test]
fn the_editor_keeps_its_frame_and_deletes_only_the_selected_area() {
    // Red environment: a frame that stops being 16:9 (a percentage height, a
    // missing aspect ratio), a grid that draws a picture instead of components, a
    // sidebar whose «En uso» mark follows the choice instead of the device, or a
    // deletion that empties the wrong cells. None of those change the served HTML.
    let Some(chrome) = chromium() else { return };
    let scratch = Scratch::new("editor");
    let server = Server::start(&scratch, "editor");
    let browser = Browser::start(&chrome, &scratch);
    let phone = Phone::connect(server.port);
    let device_layout = phone
        .hello
        .get("layout")
        .and_then(Value::as_str)
        .expect("the greeting names the device layout")
        .to_owned();
    let mut page = open_admin(&server, &browser, "/admin");

    page.wait_for(
        "document.querySelectorAll('#clients-list > div').length === 1",
        PAGE_TIMEOUT,
        "one card for the connected pad",
    );
    page.evaluate(
        "document.querySelector('#clients-list > div button[aria-haspopup=\"dialog\"]').click()",
    );
    page.wait_for(
        "(() => { const frame = document.getElementById('builder-preview'); return Boolean(frame) && frame.style.width !== '' && Boolean(frame.querySelector('#builder-grid')); })()",
        PAGE_TIMEOUT,
        "the layout editor to open on a drawn grid",
    );

    let frame = page.evaluate(FRAME);
    let delta = frame
        .get("delta")
        .and_then(Value::as_f64)
        .expect("the frame's distance from 16:9");
    assert!(
        delta <= 1.0,
        "the composition frame must be 16:9 within a pixel: {frame}"
    );

    let drawing = page.evaluate(EDITOR_DRAWING);
    assert_eq!(
        drawing.get("cells").and_then(Value::as_u64),
        Some(72),
        "the grid must draw twelve columns by six rows: {drawing}"
    );
    assert!(
        drawing
            .get("controls")
            .and_then(Value::as_u64)
            .is_some_and(|controls| controls >= 5),
        "the grid must draw the real components: {drawing}"
    );

    let chosen = choose_another_layout(&mut page, &device_layout);
    assert_sidebar_marks(&mut page, &device_layout, &chosen);
    delete_selected_area(&mut page, &chosen);
}

/// Chooses a catalogue entry other than the device's own, and returns its id.
fn choose_another_layout(page: &mut Cdp, device_layout: &str) -> String {
    page.wait_for(
        "document.querySelectorAll('#builder-layouts [data-builder-layout]').length >= 2",
        PAGE_TIMEOUT,
        "the saved layouts to fill the left sidebar",
    );
    let using = page.evaluate(&SIDEBAR_USING.replace("__ID__", device_layout));
    assert_eq!(
        using.get("current").and_then(Value::as_bool),
        Some(true),
        "the device's layout must be marked as in use when the editor opens: {using}"
    );
    assert_eq!(
        using.get("marked").and_then(Value::as_bool),
        Some(true),
        "the device's layout must carry the «En uso» mark: {using}"
    );

    let ids: Vec<String> = serde_json::from_value(
        page.evaluate(
            "[...document.querySelectorAll('#builder-layouts [data-builder-layout]')].map((entry) => entry.getAttribute('data-builder-layout'))",
        ),
    )
    .expect("the layout ids in the sidebar");
    let chosen = ids
        .into_iter()
        .find(|id| id != device_layout)
        .expect("the catalogue must offer a layout other than the device's own");

    page.evaluate(&format!(
        "document.querySelector('[data-builder-layout={}]').click()",
        json!(chosen)
    ));
    page.wait_for(
        &format!(
            "(() => {{ const entry = document.querySelector('[data-builder-layout={}]'); const name = document.getElementById('builder-name'); return Boolean(entry) && entry.getAttribute('data-editing') === 'true' && Boolean(name) && name.value.length > 0; }})()",
            json!(chosen)
        ),
        PAGE_TIMEOUT,
        "the chosen layout to load into the editor",
    );
    chosen
}

fn assert_sidebar_marks(page: &mut Cdp, device_layout: &str, chosen: &str) {
    let marks = page.evaluate(
        &SIDEBAR_AFTER_CHOICE
            .replace("__DEVICE__", device_layout)
            .replace("__CHOSEN__", chosen),
    );
    assert_eq!(
        marks.get("deviceCurrent").and_then(Value::as_bool),
        Some(true),
        "the device's layout keeps its mark after another layout is chosen: {marks}"
    );
    assert_eq!(
        marks.get("deviceMarked").and_then(Value::as_bool),
        Some(true),
        "the «En uso» mark must stay on the device's layout: {marks}"
    );
    assert_eq!(
        marks.get("chosenMarked").and_then(Value::as_bool),
        Some(false),
        "choosing a layout must not move the «En uso» mark to it: {marks}"
    );
    assert_eq!(
        marks.get("chosenEditing").and_then(Value::as_bool),
        Some(true),
        "the chosen layout is the one being edited: {marks}"
    );
}

/// Selects one area of the chosen layout through the grid and deletes it, then
/// asserts that exactly that component left the drawing.
fn delete_selected_area(page: &mut Cdp, chosen: &str) {
    // The areas come from the same route the editor reads, so the cell chosen
    // here is a cell of the model the editor holds.
    let layout = page.evaluate(&format!(
        "fetch('/api/layouts/' + {}).then((response) => response.json())",
        json!(chosen)
    ));
    let areas: Vec<String> = serde_json::from_value(
        layout
            .get("areas")
            .cloned()
            .expect("the chosen layout carries its areas"),
    )
    .expect("six rows of codes");

    let before = components(page);
    let name = before
        .get("buttons")
        .and_then(Value::as_array)
        .and_then(|buttons| buttons.first())
        .and_then(Value::as_str)
        .expect("the drawing has at least one button")
        .to_owned();

    let (row, column) = areas
        .iter()
        .enumerate()
        .find_map(|(row, line)| {
            line.split_whitespace()
                .position(|code| code == name)
                .map(|column| (row, column))
        })
        .expect("the button names a cell of the layout");

    page.evaluate(&format!(
        "document.querySelector('#builder-grid [data-r=\"{row}\"][data-c=\"{column}\"]').click()"
    ));
    page.wait_for(
        "Boolean(document.getElementById('builder-delete-area'))",
        PAGE_TIMEOUT,
        "the selection to offer its delete control",
    );
    page.evaluate("document.getElementById('builder-delete-area').click()");
    page.wait_for(
        &format!(
            "!document.querySelector('#builder-grid #app mando-button[name={}]')",
            json!(name)
        ),
        PAGE_TIMEOUT,
        "the deleted button to leave the drawing",
    );

    let after = components(page);
    let mut expected: Vec<String> = serde_json::from_value(
        before
            .get("buttons")
            .cloned()
            .expect("the buttons before the deletion"),
    )
    .expect("button names");
    let position = expected
        .iter()
        .position(|button| button == &name)
        .expect("the deleted button was there");
    expected.remove(position);
    let actual: Vec<String> = serde_json::from_value(
        after
            .get("buttons")
            .cloned()
            .expect("the buttons after the deletion"),
    )
    .expect("button names");
    assert_eq!(
        actual, expected,
        "deleting must remove exactly the selected code"
    );
    assert_eq!(
        after.get("pads"),
        before.get("pads"),
        "deleting one area must leave the other components alone"
    );
    assert_eq!(
        after.get("joysticks"),
        before.get("joysticks"),
        "deleting one area must leave the other components alone"
    );
    assert_eq!(
        page.evaluate("document.querySelectorAll('#builder-grid [data-r]').length")
            .as_u64(),
        Some(72),
        "the grid keeps its twelve by six cells"
    );
}

/// What the diagnosis section shows, read from the painted list.
const DIAGNOSIS_ROWS: &str = r"(() => {
  const section = document.getElementById('settings-diagnostics');
  const rows = [...document.querySelectorAll('#settings-diagnostics-list li')];
  return {
    state: section && section.getAttribute('data-state'),
    rows: rows.map((row) => ({
      outcome: row.getAttribute('data-outcome'),
      mark: row.querySelector('span') ? row.querySelector('span').textContent : '',
      name: row.querySelectorAll('p')[0] ? row.querySelectorAll('p')[0].textContent : '',
      detail: row.querySelectorAll('p')[1] ? row.querySelectorAll('p')[1].textContent : ''
    })),
    status: document.getElementById('settings-diagnostics-status').textContent,
    copy: document.getElementById('settings-diagnostics-copy').textContent,
    copyDisabled: document.getElementById('settings-diagnostics-copy').disabled
  };
})()";

#[test]
fn the_settings_dialog_diagnoses_the_machine_and_forgets_the_devices() {
    // Red environment: a diagnosis section that paints its own sentences instead of
    // the ones `mando doctor` prints (the two drift and the pasted report is a
    // fiction), a section that stays «comprobando» for ever, a reset that reports
    // success without the server having forgotten anything, or one that disconnects the
    // pad it is not supposed to touch. None of that changes the served HTML.
    let Some(chrome) = chromium() else { return };
    let scratch = Scratch::new("settings");
    let server = Server::start(&scratch, "settings");
    let browser = Browser::start(&chrome, &scratch);
    let _phone = Phone::connect(server.port);
    let mut page = open_admin(&server, &browser, "/admin");
    page.wait_for(
        "document.querySelectorAll('#clients-list > div').length === 1",
        PAGE_TIMEOUT,
        "one card for the connected pad",
    );

    page.evaluate("document.getElementById('settings-button').click()");
    page.wait_for(
        "document.getElementById('settings-dialog').open === true",
        PAGE_TIMEOUT,
        "the settings dialog to open",
    );
    // The checks run on the server and take seconds; the dialog is open the whole
    // time and says it is working, which is what this waits on.
    page.wait_for(
        "document.getElementById('settings-diagnostics').getAttribute('data-state') === 'ready'",
        PAGE_TIMEOUT,
        "the diagnosis section to finish checking",
    );
    assert_diagnosis_paints_the_served_checks(&mut page);

    // A layout is remembered for this device, then the smaller reset is exercised: the
    // native dialog asks first, and forgetting the device does not disconnect it.
    page.evaluate(
        "window.__remembered = null; fetch('/api/clients/1/settings', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ layout: 'racing' }) }) \
          .then((response) => response.json()) \
          .then(() => fetch('/api/settings')) \
          .then((response) => response.json()) \
          .then((settings) => { window.__remembered = settings.rememberedDevices; })",
    );
    page.wait_for(
        "window.__remembered === 1",
        PAGE_TIMEOUT,
        "the device's layout to be remembered",
    );
    assert_the_smaller_reset_asks_and_forgets(&mut page);
}

/// The section paints the checks the route serves, sentence for sentence, and offers
/// the terminal's text to copy.
fn assert_diagnosis_paints_the_served_checks(page: &mut Cdp) {
    let painted = page.evaluate(DIAGNOSIS_ROWS);
    let rows = painted
        .get("rows")
        .and_then(Value::as_array)
        .expect("the diagnosis rows")
        .clone();
    assert_eq!(rows.len(), 8, "the panel must show every check: {painted}");
    assert_eq!(
        painted.get("copyDisabled").and_then(Value::as_bool),
        Some(false),
        "a finished report can be copied: {painted}"
    );
    assert!(
        painted
            .get("copy")
            .and_then(Value::as_str)
            .is_some_and(|label| !label.is_empty()),
        "the copy button needs its label from the dictionary: {painted}"
    );

    // The section paints the very checks the route serves: a second set of strings in
    // the page would fail here.
    let answer = page.evaluate(
        "fetch('/api/diagnostics').then((response) => response.json()).then((report) => ({
           checks: report.checks.map((check) => ({ outcome: check.outcome, name: check.name, detail: check.detail })),
           text: report.text
         }))",
    );
    let expected = answer
        .get("checks")
        .and_then(Value::as_array)
        .expect("the checks the route serves")
        .clone();
    let painted_checks: Vec<Value> = rows
        .iter()
        .map(|row| {
            json!({
                "outcome": row["outcome"],
                "name": row["name"],
                "detail": row["detail"],
            })
        })
        .collect();
    assert_eq!(
        serde_json::to_value(&painted_checks).unwrap(),
        serde_json::to_value(&expected).unwrap(),
        "the panel must paint the server's checks, not a copy of them"
    );
    assert!(
        answer
            .get("text")
            .and_then(Value::as_str)
            .is_some_and(|text| text.starts_with('[')),
        "the report carries the terminal's text for pasting: {answer}"
    );

    // The note around the checks is markup, not a sentence with tags printed in it.
    let note = page
        .evaluate("document.getElementById('settings-diagnostics-note').textContent")
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(!note.is_empty(), "the note must say what the section is");
    assert!(
        !note.contains('<'),
        "the note is painted as markup, not as tags: {note}"
    );
}

/// «Olvidar los dispositivos» asks first, names the count, forgets the memory in the
/// server and leaves the connected pad alone.
fn assert_the_smaller_reset_asks_and_forgets(page: &mut Cdp) {
    page.evaluate(
        "window.__asks = []; window.confirm = (message) => { window.__asks.push(message); return true; }",
    );
    page.evaluate("document.getElementById('settings-forget').click()");
    page.wait_for(
        "document.getElementById('settings-reset-status').textContent.length > 0",
        PAGE_TIMEOUT,
        "the section to say what the reset did",
    );
    let asks: Vec<String> =
        serde_json::from_value(page.evaluate("window.__asks")).expect("the asks");
    assert_eq!(asks.len(), 1, "the reset must ask before it acts");
    assert!(
        asks[0].contains('1'),
        "the question must name how many devices are lost: {}",
        asks[0]
    );

    page.evaluate(
        "window.__remembered = null; fetch('/api/settings').then((response) => response.json())
          .then((settings) => { window.__remembered = settings.rememberedDevices; })",
    );
    page.wait_for(
        "window.__remembered === 0",
        PAGE_TIMEOUT,
        "the server to forget the device, not just the panel",
    );
    assert_eq!(
        page.evaluate("document.querySelectorAll('#clients-list > div').length")
            .as_u64(),
        Some(1),
        "a reset must not disconnect the pad it does not touch"
    );
    assert!(
        page.evaluate("document.getElementById('settings-reset-status').textContent")
            .as_str()
            .is_some_and(|said| !said.is_empty()),
        "the section must say what happened afterwards"
    );
}

#[test]
fn the_panel_opens_and_consumes_the_connect_parameter() {
    // Red environment: a panel that ignores `?connect=1` (the tray's row means no
    // more than «Abrir el panel») or one that leaves the parameter in the address
    // (a reload reopens a modal nobody asked for). Both were invisible to the
    // served-text test, which can only see that the handler exists.
    let Some(chrome) = chromium() else { return };
    let scratch = Scratch::new("connect");
    let server = Server::start(&scratch, "connect");
    let browser = Browser::start(&chrome, &scratch);
    let mut page = open_admin(&server, &browser, "/admin?connect=1");

    page.wait_for(
        "document.getElementById('connect-dialog').open === true",
        PAGE_TIMEOUT,
        "the connect dialog asked for by address",
    );
    let address = page.evaluate("location.pathname + location.search + location.hash");
    assert_eq!(
        address.as_str(),
        Some("/admin"),
        "the parameter must be consumed before the dialog opens: {address}"
    );
}

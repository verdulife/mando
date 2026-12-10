# AGENTS.md — Mando

Mando turns one or more phones (iPhone, iPad, anything with a browser) into
virtual Xbox 360 controllers. A server on the PC creates one virtual pad per
connected device, and each device drives its own pad over Wi-Fi from a touch
webapp.

## Two implementations live here

| Tree | What it is | State |
|---|---|---|
| `crates/`, `web/`, `packaging/`, `install.sh`, `scripts/build-appimage.sh`, `scripts/appimage/`, `.github/workflows/release-rust.yml` | The **Rust** implementation: Linux x86_64 only, pads through `/dev/uinput`, frontend embedded with `rust-embed` | Active. Works end to end on Linux. **Never released**: no tag, no published artifact |
| `src/`, `src/public/`, `scripts/*.ts`, `package.json`, `bun.lock`, `assets/`, `.github/workflows/release.yml` | The **Bun** implementation: Windows x64, pads through ViGEmBus | Released as `mando.exe`. Frozen: no new features |

**Active for new work: the Rust tree** (`crates/`, `web/`, `packaging/`).

`web/` is the Rust copy of the frontend. The two copies are allowed to diverge
and already do: `web/components/mando-gamepad.js` handles the `rumble` message,
`web/styles-input.css` scans with relative `@source` paths, and `web/styles.css`
is generated and committed. `src/public/` is frozen as it is; never port a
feature from `web/` into it.

The Bun line is not deleted and must not be documented as if it never existed:
it is what users download today. What it must not gain is new behaviour.

Do not claim the Rust line is released, downloadable from GitHub Releases, or
verified on a clean machine. None of that has happened: the release workflow has
only been read, never executed — a `workflow_dispatch` entry point exists so it
can be run by hand before a tag, and it has not been run either — and the static
`x86_64-unknown-linux-musl` binary has never been built.

## Commands that exist

### Rust (the active line)

```bash
cargo run -p xtask -- ci      # fmt --all --check, clippy -D warnings, test --workspace
cargo run -p xtask -- test    # test --workspace only
cargo run -p xtask -- fmt     # fmt --all, writing
cargo run -p mando-app -- serve
cargo run -p mando-app -- doctor
cargo run -p mando-app -- doctor --fix-udev
cargo run -p mando-app -- doctor --fix-udev --dry-run

# The static binary the release ships. `rustup` is not needed for daily work, only
# for this target: the system `rustc` carries the host std alone.
rustup target add x86_64-unknown-linux-musl          # once
cargo build --release --target x86_64-unknown-linux-musl -p mando-app
file target/x86_64-unknown-linux-musl/release/mando  # "static-pie linked"
```

That binary is what `install.sh` accepts and what the AppImage wraps. Rust emits a
**static-pie** executable, and `file` calls it `static-pie linked`, never
`statically linked`: a check that only knows the older spelling refuses the very
binary the release builds.
cargo run -p mando-app -- doctor --probe-pad
```

- `serve` is the default subcommand, so `cargo run -p mando-app -- --port 7400`
  works too. `--port`/`-p` defaults to `7355`, and `MANDO_PORT` does the same.
  `MANDO_LOG` filters tracing (`info` when unset).
- `serve` shows a `StatusNotifierItem` (`ksni` over `zbus`, no GTK and no Qt) with
  three entries: `Abrir el panel` (`xdg-open <url>/admin`, silent when there is
  no opener), `Estado` (how many pads are connected) and `Salir` (the same
  graceful shutdown a signal runs). A session with no bus, no
  `org.kde.StatusNotifierWatcher` or no `xdg-open` costs one `WARN`/`INFO` line
  and nothing else: the tray is never a requirement, and
  `crates/mando-app/tests/second_instance.rs` starts a server on a session with
  no bus to prove it.
- A second `serve` on a port another **Mando of this protocol version** already
  serves prints one Spanish sentence naming `http://localhost:<port>/` and exits
  `0`; a port held by anything else keeps the old `no se pudo servir en` error.
  The answer is `/health` (`status` plus `protocol`), asked only after a bind on
  the same wildcard address failed with `AddrInUse`.
- `POST /api/shutdown` is the only route that stops the process, and it exists
  because the Omarchy panel's `Salir` cannot: the tray owned the server, a bar
  widget does not, and killing `mando` from a bar would skip the graceful
  shutdown that withdraws `mando.local`. It answers `200 {"status":"ok",
  "stopping":true}` and resolves the same future `SIGTERM` resolves. It answers
  only a client of its own machine — loopback peer, `POST`, `Content-Type:
  application/json`, no `Origin` — so a phone on the Wi-Fi gets `403`, a
  navigation or a bookmark `405`, and a cross-origin form `415`. It is not a
  security boundary: another process or another local user of the same machine
  can still stop Mando, because there is no token and nowhere safe to keep one.
  `crates/mando-server/tests/shutdown.rs` pins all four facts, and
  `serve_listener_until` takes a listener a test bound so the real serve loop,
  publication included, is what the test drives.
- `doctor` prints eight checks (`uinput` module, `/dev/uinput`, write permission,
  Avahi discovery, port free, firewall, autostart, published version) and exits
  non-zero when a blocking one fails. It installs nothing.
- The eighth check is the only one that leaves the machine: it asks GitHub
  (`https://api.github.com/repos/verdulife/mando/releases/latest`, over TLS
  through `curl`, or `wget`) whether a newer Mando is published. It answers
  «al día», «hay una versión más nueva» or «no se pudo comprobar», and none of
  the three is blocking: no network, a DNS failure, a timeout, a proxy that eats
  the request or an answer nobody understands is a warning at most, because
  nothing about an offline machine is broken. `MANDO_RELEASE_URL` points it
  elsewhere, for a test or a mirror. `--max-time`/`--timeout` bound the client and
  `mando_server::update` kills it at two seconds anyway, so `doctor` never waits
  longer than that and a panel request never waits at all. A successful answer is
  cached for six hours in `$XDG_CACHE_HOME/mando/latest-release` (`~/.cache`
  when unset): it is the reason a login costs one question and an air-gapped
  machine does not pay the timeout at every login. Deleting that file is safe.
  Failures are never cached, so reconnecting answers on the next run.
- The checks are not in `mando-app`: they are
  `crates/mando-server/src/diagnostics.rs`, and `mando doctor` and the panel's
  `GET /api/diagnostics` use the same `observe`/`report`/`render_text`. Never add
  a check to one renderer only, and never give the panel path a way to fix
  anything: `--fix-udev` and `--fix-firewall` stay behind the command line, and
  `diagnostics.rs` starts no process of its own. The port is the one fact the two
  callers state differently (`PortProbe::Free` when nobody is serving,
  `PortProbe::Served` inside the server). The published-version probe lives in
  `crates/mando-server/src/update.rs` precisely so this stays true: it is the one
  place a program is run, it runs only `curl`/`wget` with read-only arguments, and
  a test pins both facts.
- The panel asks for the diagnosis on demand and the route answers `running`
  while the checks run on the blocking pool, so a slow probe never holds a
  request open: the section says «Comprobando…» and asks again. A report younger
  than five seconds answers without touching the machine.
- `POST /api/devices/forget` forgets every remembered device — its name and its
  remembered layout — and nothing else; `POST /api/settings/reset` does that plus
  the four global defaults. Both are irreversible from the panel and both ask
  first. Neither touches a layout file the user created, and neither touches a
  connected pad: what a reset destroys is the memory behind it.
- `doctor`'s `autostart` check reports the truth about login startup: one XDG
  entry (OK), nothing (WARN), both the XDG entry and a `systemd --user` unit
  (WARN, with the command that removes the extra one), a unit that nothing
  switches on (WARN), or a home it cannot resolve (WARN). It never deletes
  anything.
- `doctor --fix-udev` writes `packaging/60-mando-uinput.rules` and
  `packaging/mando-uinput.conf` (embedded into the binary), running each command
  through `pkexec` (preferred) or `sudo`, then reloads udev and waits for the
  node to become writable. It never runs `modprobe`.
- `doctor --probe-pad` creates a real pad, writes a button and an axis, destroys
  it and fails if the device survives. It writes nothing and does not combine
  with `--fix-udev`/`--dry-run`.
- `web/build-css.sh` regenerates `web/styles.css` with the Tailwind CLI
  (`4.3.5`) installed in `.css-engine/`. Not part of `xtask ci`.
- `bash install.sh --version vX.Y.Z --dry-run` prints the installer plan without
  touching anything; `--prefix DIR` performs a staged install with no root. A
  local, network-free run needs `--binary FILE` **and** `--sums FILE`.
- **One icon, by construction.** When the installer linked and enabled the bar
  panel it writes `Exec="<bin>" serve --no-tray` into the autostart entry, so the
  login start has no tray to sit beside the panel. That is the only place the
  decision is made: the installer knows whether the shell really took the plugin,
  and the server or the panel cannot know it at the moment the choice is made.
  `--no-tray` stays the explicit override, and the entry is a file the user can
  read and edit.
- `scripts/build-appimage.sh --binary … --version … --output …` assembles the
  AppDir and calls `appimagetool`. It refuses a dynamically linked binary unless
  `--allow-dynamic` is passed, which is for a local smoke test only.
- `scripts/bake-installer.sh --version vX.Y.Z --output dist/mando-installer.sh`
  writes the published installer, rewriting only the `readonly BAKED_VERSION=`
  line of `install.sh`. Never bake the version with an inline `sed` over the
  whole file: the placeholder also appears in `resolve_version`, and rewriting
  it publishes an installer that refuses to run.
- `scripts/build-panel-package.sh --output dist/mando-panel.tar.gz` packages the
  Omarchy bar panel as its own release asset: one top-level `mando-panel/` folder,
  fixed metadata (two builds of one commit are byte-identical), and no
  `__pycache__`/`*.pyc` from whoever ran the plugin's Python tests. The release
  runs it, `install.sh` asks for its name (`readonly PANEL_ASSET`), and the name
  is in `SHA256SUMS` and in the attestation — three places, one string, pinned by
  `crates/mando-app/tests/release.rs`, which also runs this script and reads the
  tarball it writes.
- `scripts/check-release-version.sh --tag vX.Y.Z --binary FILE` fails when the
  tag is not the version the binary reports (`[workspace.package] version`). The
  release runs it before the AppImage.
- `crates/mando-app/tests/release.rs` pins the scripts above and the agreement
  between `.github/workflows/release-rust.yml` and `install.sh` on the artifact
  names: `mando-x86_64`, `mando.AppImage`, `mando-installer.sh`,
  `mando-panel.tar.gz` and `SHA256SUMS`.
- `crates/mando-app/tests/panel_browser.rs` is the panel's browser test, in two
  families. The **DOM** family loads a page with
  `--headless --dump-dom --virtual-time-budget` and asserts on the serialised DOM:
  the header, the empty state and the dialogs of a booted `/admin`, a card (and the
  grid's `--cols`) for pads connected over `/ws` while the page loads, `?connect=1`
  opening the dialog with the address, `/demo` running the game, and the language
  the server stored. It needs no WebSocket and no protocol, and it is what CI runs.
  The **`DevTools`** family drives a headless Chromium over the protocol and asserts
  what only interaction can: the press that lights the drawing, the editor's 16:9
  frame, the sidebar marks, one deletion, `?connect=1` consuming the parameter.
  It runs locally and **skips in CI with one printed line**, because Google Chrome
  on the runner parks inside a single `DevTools` call after `Page.navigate`;
  `MANDO_CDP_BROWSER_TESTS=1` restores it. Neither family needs Node. Discovery is
  `MANDO_CHROMIUM`, then a known name on `PATH`, then the Playwright cache; with no
  browser it fails and says how to provide one. `cargo run -p xtask -- ci` needs a
  browser; `MANDO_SKIP_BROWSER_TESTS=1` skips both families locally, and setting it
  under `CI` is an error because CI never skips the DOM assertions.
  `.github/workflows/ci.yml` installs Google Chrome's `.deb` and points
  `MANDO_CHROMIUM` at it.

### The Omarchy panel (QML and Python, outside `xtask ci`)

`packaging/omarchy-plugin/mando-panel/` is the shell's plugin: the helmet in
Omarchy's bar, behind a left click the pads with their sound, vibration and
layout, and behind a right click the menu the tray icon used to carry — the
version, whether the server answers, and `Salir`, which stops the server. It is a
client of a running Mando and holds no crate, so nothing in `cargo xtask ci`
compiles or runs it.

```bash
cd packaging/omarchy-plugin/mando-panel
python3 -m py_compile mando_status.py tools/stub_server.py tests/*.py  # the helper and its fixtures
timeout 120 python3 tests/status_contract.py   # the helper against a stub server; needs Python only
timeout 240 python3 tests/qml_logic.py         # the panel in an offscreen Quickshell; needs quickshell
omarchy plugin validate .                      # the manifest checks the shell runs at load time
omarchy agent look plugin .                    # the mark and its QML errors, on a strip of bar
```

`tests/qml_logic.py` finds Omarchy's shell modules at `OMARCHY_SHELL`
(`/usr/share/omarchy/shell` by default) and fails, rather than skipping, when
`quickshell` or that directory is missing. **The installer installs it, and
`mando uninstall` removes it.** When Omarchy is present — its plugin directory
and the `omarchy` command, both — `install.sh` symlinks the plugin into
`~/.config/omarchy/plugins/mando-panel`, asks the shell to rescan and enables it
with `omarchy plugin enable mando.panel --before omarchy.clock`; without Omarchy
it says one line and installs nothing of the panel. A shell that refuses the
enable does not fail the installation: the plugin stays linked, the tray icon
stays on, and the summary says both, because a panel the shell never loaded
cannot be the only icon. `mando uninstall` calls
`omarchy plugin disable mando.panel` (only through `PATH`, only when the link is
there) and then removes the link, tolerating a shell that refuses or is not
installed.

The plugin payload is the checkout's `packaging/omarchy-plugin/mando-panel`,
found beside `install.sh` (or named by `MANDO_PANEL_SOURCE`). The published
single-file `mando-installer.sh` is one file and cannot carry a folder of QML,
Python and JSON, so the release also publishes `mando-panel.tar.gz`, built from
that folder by `scripts/build-panel-package.sh`; a downloaded installer fetches
it from the release it is installing from, verifies it against that release's
`SHA256SUMS`, unpacks it in its own scratch and links the copy it leaves at
`~/.local/share/mando/mando-panel` (`DIR/share/mando/mando-panel` under
`--prefix`) — never the scratch directory, which is deleted on exit. `mando
uninstall` removes that copy too, with its contents: it is the only target that is
a directory, and the only recursive delete in the command, fenced to that exact
path — never `~/.local/share/mando`, which is where the user's layouts live. On a
machine
without Omarchy it downloads nothing at all. A missing asset or a checksum that
does not match is not a failed installation: one sentence, no panel, the tray as
the only icon, and nothing unverified in between. A staged install (`--prefix
DIR`) puts the link under the prefix, never in the caller's home.

The plugin reads Mando over `GET /health` (the version the menu names),
`GET /api/clients`, `GET /api/layouts`, `GET /api/settings` and
`POST /api/clients/{playerId}/settings`, through `mando_status.py` (a process per
snapshot, with a deadline on every read and a ceiling on every answer) rather than
through QML's own HTTP client. Its words live in `i18n/en.json` and `i18n/es.json`
and follow Omarchy's language, not the server's; the pad palette and the mark are
copies of `web/styles-input.css` and `crates/mando-app/assets/mando-symbolic.svg`,
and `tests/status_contract.py` fails when either copy drifts — the mark byte for
byte, and its three paths and square viewBox against `web/logo.svg`, which is what
the tray's pixel maps are rasterised from. `Helmet.qml` draws that file (an
`Image`, tinted through a mask only when the bar's foreground is light) rather
than carrying a second copy of the paths. Every `Text` in `Panel.qml` sets
`textFormat: Text.PlainText`, because a device name is data that can look like
markup; the same test counts them.

`Salir` in that menu is the one place outside a terminal where the server can be
stopped, and a widget cannot `kill` a process it does not own, so it calls
`POST /api/shutdown` (see the `serve` bullets above). The pads stay in the panel
and out of the menu on purpose: a native menu row cannot paint a pad's colour or
hold the layout catalogue, and the panel already draws both better.

### Bun (legacy, still what the release ships)

```bash
bun install
bun run dev        # PORT=8080 changes the port
bun run build      # dist/mando.exe, Windows
bun run build:css  # PostCSS + Tailwind v4, src/public/styles.css
```

Pushing a `v*` tag runs **both** workflows: `release.yml` builds `mando.exe` and
`release-rust.yml` builds the Linux artifacts. `release-rust.yml` also runs on
`workflow_dispatch` with the tag as an input; that run builds everything and
stops before the attestation and the upload, so the release path can be exercised
by hand without publishing anything.

## Repository layout

```
crates/
  mando-core/      domain only: wire protocol, layout-code to pad mapping
  mando-input/     VirtualPad/PadFactory traits, NullPad, Linux uinput backend, probe
  mando-server/    axum router, sessions, layouts, config, Avahi discovery, assets,
                   diagnostics (the checks `mando doctor` and the panel share)
  mando-app/       the `mando` binary: CLI, doctor, udev fix, tray, second-instance check
xtask/             cargo xtask ci|test|fmt
web/               frontend served by the Rust server (embedded)
  layouts/         9 layout JSONs + diccionario.js
  components/      mando-gamepad, mando-button, mando-joystick, mando-pad, grid-engine
  admin.html, index.html, layout-builder.js, sw.js, manifest.json, icons/
  build-css.sh, styles-input.css, styles.css
packaging/         60-mando-uinput.rules, mando-uinput.conf (the only copies)
  omarchy-plugin/mando-panel/  the Omarchy bar plugin: QML, a Python helper, its tests
install.sh         single-file installer for Linux x86_64
scripts/
  build-appimage.sh, appimage/AppRun
  bake-installer.sh, check-release-version.sh
docs/adr/          ADR 0001-0004, the accepted decisions
odd/tasks/         rust-linux-migration.md: specs, tasks, and the log
.github/workflows/ release.yml (Bun), release-rust.yml (Rust)
src/               frozen Bun server + its copy of the frontend in src/public/
```

## Conventions in force

- **Language.** Repository artifacts — code, comments, `AGENTS.md`,
  `ARCHITECTURE.md` — are written in English. Anything a user reads is Spanish:
  `README.md`, CLI output, HTTP error bodies, runtime log messages. The ADRs
  under `docs/adr/` and `odd/tasks/rust-linux-migration.md` are Spanish today;
  follow the language of the file you are editing instead of converting it.
- **No `unsafe`.** `[workspace.lints.rust] unsafe_code = "forbid"`.
- **No new `#[allow]`.** Clippy runs `pedantic` plus `-D warnings`. One
  documented exception survives (`crates/mando-server/src/session.rs:250`); do
  not add a second.
- **A test that cannot fail in CI is not a test.** Every test states, in its own
  comment, the environment that turns it red. If that environment does not exist
  in CI, the test is not an acceptance criterion.
- **A layout id is only honoured if the catalogue can serve it.** That rule holds
  at every crossing: the config default, the layout remembered per device, the
  `layout` a browser claims in `device_info`, the admin panel's settings call,
  and a saved layout. A `200` followed by a `404` fetch renders a blank pad.
- Tests keep scratch state in the system temp directory and delete only
  directories they created. They never mutate the process environment
  (`set_var` is `unsafe` in edition 2024).
- Do not run `npm install` at the repository root or inside `web/`: the root
  `node_modules` belongs to the frozen Bun app, and anything under `web/` would
  be embedded into the binary.
- **Undo a temporary edit by editing it back out.** Never use
  `git checkout <file>` — or anything else that restores a path from the index or
  from `HEAD` — in a working tree with uncommitted work: it throws away **every**
  uncommitted change in that file, not just the line you meant to drop. Copy the
  file aside first, or revert the edit by hand.

## Real constraints

- **`target/` no se acumula sin techo.** `.cargo/config.toml` desactiva la compilación
  incremental: en este árbol no ahorra (cada `xtask ci` recompila todo) y sus cachés
  dejaron 712 directorios y 9,5 GB. Además conviene compilar con **un solo toolchain**;
  tener el de la distribución y el de `rustup` a la vez duplica cada artefacto porque
  los fingerprints difieren. Si `target/` crece por encima de unos pocos gigas,
  `cargo clean` y a seguir: es todo regenerable y no hay nada tuyo ahí dentro.
- **Linked executables live in one directory per unit, and cargo never prunes them.**
  Under the current build-dir layout, `target/debug/build/<crate>/<hash>/out/<test>` *is*
  that unit's linked binary: there is no `target/debug/deps`, and a different `hash` is a
  brand-new directory cargo keeps forever. With `debug = 2` (the `dev` default) each test
  binary was 116 MB, and the tree held 109 directories for `mando-server` alone: 78 files
  over 20 MB adding up to 7 GB. That is why `Cargo.toml` sets `[profile.dev] debug =
  "line-tables-only"` and `[profile.dev.package."*"] debug = false`: a test backtrace still
  names the file and line of the tree's own code, dependencies carry no DWARF, and a clean
  `cargo build --workspace --all-targets` goes from 3.2 GB to 1.1 GB (the `mando` binary
  from 137 MB to 38 MB). `cargo clippy` still opens an era of its own (~0.4 GB of metadata
  units); that is what `-D warnings` in `xtask ci` costs.
- **One `rustc`, chosen before you compile.** A build and a `cargo clippy` are two
  artifact eras with their own copy of every unit — measured in this tree: 274 directories
  and 1.09 GiB for `cargo build --workspace --all-targets`, plus 292 and 0.29 GiB once
  clippy runs. And the *compiler* adds a third whenever it changes: `/usr/bin/rustc` (the
  distribution's) and `~/.cargo/bin/rustc` (rustup's) both report `1.100.1 (20ddd0171)`,
  but Arch's appends `(Arch Linux rust 1:1.100.1-1)` to `rustc -vV` and cargo hashes that
  text: the same crate built with each created two unit directories here (`8291…` for the
  system rustc, `1180…` for rustup's), so using both toolchains duplicates the whole graph.
  `cargo clippy` lands in `1180…` as well, because its wrapper reports the compiler without
  the vendor suffix — which is why this tree showed exactly two fingerprints while its
  three eras (build, clippy, and an earlier build under the rustup shim) overlapped.
  Nothing in the repository can pin the toolchain without breaking someone else's machine
  (an absolute `build.rustc` does not exist everywhere), so it is chosen on `PATH` and
  then left alone: `rustup default stable` — the toolchain the musl release already needs —
  with `~/.cargo/bin` first, or the system one, but not both. After switching `rustc`,
  `cargo clean`: the previous era's artifacts stay forever.


- **`/dev/uinput` needs the udev rule.** `packaging/60-mando-uinput.rules` uses
  `TAG+="uaccess"` so logind grants the active session's user access by ACL:
  nobody joins the `input` group and daily use needs no root. Without the rule
  the server still starts, serves the webapp and reports `gamepadClient: false`;
  no pad is created.
- **Port 5353 is never touched.** It belongs to `avahi-daemon`, which already
  answers on every desktop distro. Discovery asks that daemon to publish
  `mando.local` over D-Bus (`org.freedesktop.Avahi`), and a missing Avahi only
  costs the name, never the server: the IP and the QR code are the primary path.
- **The CSS engine lives in `.css-engine/`, and source detection stays
  automatic on purpose.** `web/build-css.sh` installs the pinned Tailwind CLI
  there and fails if `node` resolves the engine from anywhere else. Do not
  restrict the sources with `source(none)` plus an explicit file list: measured
  in this tree, that dropped fifteen utilities the frontend does generate
  (`outline`, `blur`, `grow`, `contents`, `inline`, `invisible`, `static`,
  `filter` and others), because `web/layout-builder.js` builds elements and
  inline styles through strings, so those classes never appear literally in a
  scanned file. The consequence is accepted and is not a bug: Tailwind walks the
  **whole repository**, not just `web/`, so a new word in a comment or a document
  can add a utility and change the committed `web/styles.css` — and regenerating
  that sheet afterwards is part of the change. `crates/mando-server/build.rs`
  fails the build if `web/node_modules` exists, because that tree would be
  embedded.
- **One autostart mechanism, and it is the XDG entry.** `install.sh` writes
  `~/.config/autostart/mando.desktop` and **no** `systemd --user` unit: two
  mechanisms start Mando twice at login. The entry wins because it is what every
  desktop and every distro honours without a service manager, it needs no
  `enable` step, and it inherits the session environment the tray icon needs. Do
  not add a unit back; if one has to exist for supervision, it must be mutually
  exclusive with the entry at runtime and the installer has to say so.
- **The tray never gates the server.** `crates/mando-app/src/tray.rs` treats a
  missing session bus, a missing watcher and a missing `xdg-open` as log lines.
  Anything that makes `serve` fail because the icon cannot be drawn is a
  regression.
- **Integration tests need a real `/dev/uinput`.** `crates/mando-input/tests/uinput.rs`
  and `crates/mando-app/tests/probe_pad.rs` create and destroy real pads and fail
  with the exact fix on a machine without a writable node. The rest — sessions,
  WebSocket, status, layouts, rumble — drive their own fakes and run anywhere.
- **Linux x86_64 only.** `mando_input::platform_factory()` returns `None` on
  every other platform, and the installer stops with a message on another kernel
  or architecture.

## How to verify a change

1. `cargo run -p xtask -- ci` must be green. It is the same gate CI runs. It
   now includes the panel's browser assertions, which need a Chromium:
   `MANDO_CHROMIUM` names one, a known name on `PATH` or the Playwright cache is
   found automatically, and `MANDO_SKIP_BROWSER_TESTS=1` skips them locally. The
   `DevTools` half also skips itself under `CI`, printing why and how to restore
   it; the DOM half never does.
2. Tests that touch the pad need `/dev/uinput`; run
   `cargo run -p mando-app -- doctor` first and fix what it reports.
3. Behaviour that depends on Avahi or on privileges is not proven by a green
   suite; say what you observed and on which machine.
4. If you change `web/styles-input.css`, `web/**/*.html` or `web/**/*.js` in a way
   that adds classes, regenerate with `web/build-css.sh` and commit the sheet.
   The same step applies after editing a document: a new word anywhere in the
   tree can add a utility, so check `git diff --stat web/styles.css` and
   regenerate if it moved.
5. Record the outcome, including discrepancies you found, in
   `odd/tasks/rust-linux-migration.md` (`## Log`).

## Where the design is written

- `ARCHITECTURE.md` — the Rust crates, HTTP/WebSocket surface, sessions,
  `uinput`, force feedback, discovery, config, layouts, packaging.
- `docs/adr/0001-rust-workspace-axum.md` — workspace shape, axum, why the
  frontend was not rewritten.
- `docs/adr/0002-linux-uinput-identity.md` — pad identity and why SDL needs it.
- `docs/adr/0003-discovery-qr-ip-avahi.md` — QR/IP first, Avahi second, never
  an mDNS socket.
- `docs/adr/0004-packaging-sh-and-appimage.md` — two artifacts, static musl
  binary, integrity, root only once.
- `odd/tasks/rust-linux-migration.md` — specs, tasks and the log that holds the
  evidence for every slice.

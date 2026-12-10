# ARCHITECTURE.md — Mando

How the Rust implementation is put together, deep enough to change it without
reading every file. The frozen Bun line is summarised at the end so the old
knowledge is not lost.

The Rust line has two published artifacts planned and none published yet: see
[Packaging](#packaging).

## Workspace

A Cargo workspace (`edition 2024`, `rust-version 1.85`) with four crates and
`xtask`. Platform decisions live behind traits in `mando-input`; the server never
learns which backend it has.

| Crate | Owns | Does not |
|---|---|---|
| `mando-core` | The wire protocol (`ClientMessage`, `ServerMessage`, `PROTOCOL_VERSION = 1`) and the layout-code → pad mapping (`PadButton`, `PadAxis`, `PadInput`) | Any I/O |
| `mando-input` | `VirtualPad`, `PadFactory`, `RumbleSink`; `NullPad`, `NullFactory`, `RecordingPad`; the Linux `uinput` backend and the functional probe | HTTP, sessions |
| `mando-server` | axum router, sessions and player ids, layout catalogue, `config.toml`, Avahi publishing, embedded assets, LAN address, clock | Process startup, privileges |
| `mando-app` | The `mando` binary: `serve`, `doctor`, the udev fix, tracing setup | Router internals |
| `xtask` | `cargo xtask ci`, `test`, `fmt` — the same commands CI runs | Shipping code |

`[workspace.lints.rust] unsafe_code = "forbid"`, and clippy runs `pedantic` with
`-D warnings` in CI (`missing_errors_doc`, `missing_panics_doc`,
`module_name_repetitions` and `must_use_candidate` are allowed workspace-wide).

## HTTP surface

`crates/mando-server/src/lib.rs` builds the router separately from the listener,
so a test can drive it with an in-memory request (`tower::ServiceExt::oneshot`)
or over a real socket.

| Method and path | Handler | Answers |
|---|---|---|
| `GET /health` | `health` | `{"status":"ok","version":"0.1.0","port":7355,"protocol":1}` |
| `GET /api/status` | `status` | Everything the admin panel needs, in camelCase |
| `GET /api/clients` | `list_clients` | Array of `ClientSummary`, ordered by player id |
| `GET /api/settings` / `POST /api/settings` | `get_settings`, `update_global_settings` | The four global defaults plus the read-only `rememberedDevices` count |
| `GET /api/firewall` | `firewall_report` | The port and what the active firewall does with it, read-only |
| `GET /api/diagnostics` | `diagnostics_report` | The checks `mando doctor` prints, as `state`, `checks` and the terminal's `text` |
| `POST /api/devices/forget` | `forget_devices` | `{"success":true,"forgottenDevices":n,…}`, or `500 {"error":…}` |
| `POST /api/shutdown` | `shutdown` | `{"status":"ok","stopping":true}`, then the process stops; `403` for a client that is not on this machine, `415` for a body that is not JSON |
| `POST /api/settings/reset` | `reset_settings` | The same shape, after restoring the factory values |
| `POST /api/clients/{player_id}/settings` | `update_settings` | `{"success":true}`, `404` for a client that is not connected, `400` for a malformed body |
| `GET /api/layouts` | `list_layouts` | `[{"id":"arcade-dpad","name":"…"}, …]`, ordered by id |
| `POST /api/layouts` | `save_layout` | `201 {"success":true,"id":"…"}`, `400` on an invalid id or body, `500` when there is nowhere to write |
| `GET /api/layouts/{id}` | `get_layout` | The layout JSON exactly as stored; `404 {"error":"Layout no encontrado"}` |
| `DELETE /api/layouts/{id}` | `delete_layout` | `{"success":true}`, or `404` when no user file exists |
| `GET /api/qr` | `qr_code` | SVG (`image/svg+xml`) of `?url=`, or of `http://localhost:{port}/` |
| `GET /ws` | `websocket_upgrade` | WebSocket upgrade |
| `GET /` | `index` | Embedded `index.html` |
| `GET /admin` | `admin` | Embedded `admin.html` |
| `GET /{*path}` | `static_asset` | Embedded asset, or a bare `404` |

`/api/status` is not an alias of `/health`. Its body is:

```json
{
  "status": "ok",
  "time": "2026-12-05T11:58:47.320Z",
  "localIp": "192.168.1.123",
  "port": 7355,
  "mdns": "mando.local:7355",
  "gamepadClient": true,
  "activeControllers": 1,
  "version": "0.1.0",
  "protocol": 1
}
```

- `localIp` is chosen **once at startup** (`network::pick_best_entry` over
  `if_addrs`): IPv4 non-internal addresses, virtual/container/VPN interfaces
  discarded, private before public, first candidate as a last resort,
  `127.0.0.1` when there is nothing else.
- `mdns` is `null` until Avahi accepted the records; discovery failure is not an
  error.
- `gamepadClient` is `true` when the pad factory produced a real device at
  startup, `false` on a machine without `/dev/uinput`.
- `activeControllers` is the number of connected clients when the backend is
  available, and `0` otherwise.
- `time` comes from `clock::iso8601_utc` (civil-from-days, no date crate).

Other methods on `/api/layouts` and `/api/layouts/{id}` answer `405`.

`POST /api/shutdown` is the only route that ends the process, and it exists for
one caller: the Omarchy panel's `Salir`. The tray could stop the server because it
owned it; a bar widget is a client, and killing `mando` from a bar would skip the
graceful shutdown that withdraws `mando.local`. So the route resolves the same
future `SIGTERM` resolves — `serve_listener_until` selects on the signal, the
supervisor's own stop, and this one — and the publication is released on the way
out. `stop_refusal` is the fence, and it states what it cannot do: the peer has to
be loopback (canonicalised, so a dual-stack socket's `::ffff:127.0.0.1` counts),
the method has to be `POST` (a navigation is a `GET` and gets a `405`), the body
has to claim `application/json` (a form is a simple request a browser sends
cross-origin without a preflight, and this server answers no preflight), and the
request must carry no `Origin` (which a browser sends on every cross-origin
request). Another process or another local user of the same machine can still stop
Mando: there is no token and nowhere safe to keep one, so this is a convenience
for local clients, not a security boundary.

## WebSocket surface

One socket per device at `/ws`. `handle_socket` splits it, registers a session and
pushes everything the server has to say through an unbounded channel, so settings
and rumble are written by the same task and never interleave.

Messages the client sends (plain JSON objects tagged with `type`):

```json
{ "type": "button_down", "button": "BA" }
{ "type": "button_up",   "button": "BA" }
{ "type": "axis",        "axis": "leftX", "value": 0.52 }
{ "type": "device_info", "userAgent": "…", "platform": "iPhone", "maxTouchPoints": 5, "isIOS": true, "layout": "racing" }
```

Parsing is tolerant by design: a missing or wrong-typed field degrades to a
default instead of dropping the frame, because a lost message loses input. A
frame with an unknown `type` becomes `ClientMessage::Unknown` and is ignored
without closing the socket; a frame that is not JSON or not an object is logged
and dropped, also without closing.

Messages the server sends:

```json
{ "type": "hello",    "playerId": 1, "soundEnabled": true, "vibrationEnabled": true, "layout": "default", "message": "Conectado como Mando 1" }
{ "type": "settings", "soundEnabled": false, "vibrationEnabled": true, "layout": "racing" }
{ "type": "rumble",   "value": 0.5 }
```

`hello` is sent right after the socket opens, `settings` whenever the admin panel
changes this client's settings, and `rumble` when the kernel asks this client's
pad to buzz (value clamped to `0.0..=1.0`; the browser turns it into
`navigator.vibrate(20 + value * 180)` ms and ignores it when vibration feedback is
disabled).

`websocket_upgrade` requires `ConnectInfo<SocketAddr>`, which `serve` always
provides. A router mounted by hand without it answers `500` on `/ws` rather than
pretending the peer is unknown.

## From layout code to pad input

`mando-core::pad` is the only place where the browser's codes become pad
inputs, so every backend maps them identically:

| Code | Pad input |
|---|---|
| `BA` / `A`, `BB` / `B`, `BX` / `X`, `BY` / `Y` | face buttons A, B, X, Y |
| `LB`, `RB` | `LEFT_SHOULDER`, `RIGHT_SHOULDER` |
| `SE`, `ST` | `BACK`, `START` |
| `L3`, `R3` | `LEFT_THUMB`, `RIGHT_THUMB` |
| `LT`, `RT` | `leftTrigger` / `rightTrigger` as **axes** (`0.0` or `1.0`) |
| `leftX`, `leftY`, `rightX`, `rightY` | the four stick axes |

`web/layouts/diccionario.js` defines the 19 codes the frontend can render
(buttons `SE ST LT LB RB RT BA BB BX BY L3 R3`, the pads `AY AB AX ABX PD`, the
joysticks `LS RS`). Sticks are sent as `axis` messages and clamped to
`-1.0..=1.0`; triggers are clamped to `0.0..=1.0`. An unknown code is still
recorded for `GET /api/clients` but emits nothing to the pad, and an out-of-range
message can never produce an invalid kernel report.

## Sessions and player ids

`SessionManager` owns `BTreeMap<player_id, {Session, outbound}>`.

- Identifiers are `u8`, handed out from 1 upwards, and the **lowest free one is
  recycled** (`free_player_ids`, kept sorted). At most 255 devices can be
  connected; when no identifier is left the socket is closed and the event is
  logged.
- A `Session` holds the held button codes, the axis values, sound and vibration
  preferences, its layout, the reported device info and its own `Box<dyn
  VirtualPad>` — one pad per connection, never shared.
- `apply()` records the message and returns the pad events it implies.
  `emit()` sends them; a backend error is logged, never propagated to the socket.
  Unknown codes are recorded but emit nothing.
- On disconnect `release()` neutralises the pad first (release every held button,
  every axis back to `0.0`), then frees the identifier. Dropping the `uinput`
  handle closes the descriptor, so the kernel destroys the device with every held
  key and axis: the "stuck button" bug cannot exist.
- `GET /api/clients` snapshots `playerId`, `remoteAddress`, `buttonsCount`,
  `axesCount`, `soundEnabled`, `vibrationEnabled`, `layout` and `deviceInfo`.

A device is identified across reconnects by a fingerprint of the three fields the
browser reports — user agent, platform and `maxTouchPoints` — hashed with FNV-1a
into sixteen hex digits (`session::fingerprint`). The user agent itself is never
persisted: the config file is a preferences file, not a record of who connected.

## Virtual pad: `uinput` and its identity

`mando-input::uinput` creates the device with `/dev/uinput`, the kernel interface
for userspace input devices. No driver is installed.

| Field | Value |
|---|---|
| `name` | `Microsoft X-Box 360 pad` |
| bus / vendor / product / version | `BUS_USB` / `0x045e` / `0x028e` / `0x0114` |

That identity is the whole point: SDL (and therefore Steam, Proton and most
games) ships a mapping keyed on that VID/PID, so the pad appears as a real Xbox
360 controller instead of an unknown device.

Capabilities: `EV_KEY` for `BTN_SOUTH/EAST/NORTH/WEST`, `BTN_TL/TR`,
`BTN_TL2/TR2`, `BTN_SELECT`, `BTN_START`, `BTN_THUMBL/THUMBR`; `EV_ABS` for
`ABS_X/Y` and `ABS_RX/RY` in `-32768..32767` and `ABS_Z/RZ` in `0..255`; `EV_FF`
for rumble.

Design consequences:

- One pad owns one descriptor, which lives in **its own blocking thread**. The
  handle the session holds only sends commands, so kernel writes stay ordered and
  off the async runtime.
- The descriptor is put in non-blocking mode once (`fcntl` with `nix`, no
  `unsafe`), because the same thread must also read the kernel's force-feedback
  requests without parking the writes.
- The loop alternates: drain the commands of the client, drain what the kernel
  has for the pad, then wait on the command channel with a **4 ms** deadline.
  Commands wake the thread immediately; the deadline only bounds how late a
  rumble can be noticed (a quarter of a 60 Hz frame). The cost of the design is
  stated where it is chosen: 250 wakeups per second per idle pad.
- Triggers are real analog axes (`0..255`), not a boolean.

## Force feedback, kernel to phone

The direction is the reverse of input:

1. A game uploads an effect, which arrives as an event on the pad's own
   descriptor (`UI_FF_UPLOAD`). It must be answered with `UI_END_FF_UPLOAD`, or
   the game's `EVIOCSFF` stays blocked forever; dropping the upload handle is
   what answers.
2. The decoder keeps the effect id and its strongest motor
   (`max(strong_magnitude, weak_magnitude)`), and forgets it when it is erased or
   replaced by another kind.
3. `EV_FF` play/stop events become a strength: the stored magnitude scaled by the
   device-wide `FF_GAIN`, both in `0..=65535`, so the result is in `0.0..=1.0` by
   construction. `value == 0` means stop.
4. The pad reports that number through the `RumbleSink` its session attached.
   The sink is per connection: a report that arrives after the client is gone
   writes into a closed channel and is dropped, never delivered to someone else.
5. `ServerMessage::rumble` clamps to `0.0..=1.0` (a non-finite reading becomes
   `0.0`, so a broken measurement leaves the phone still) and the message goes
   out on that client's socket.
6. `web/components/mando-gamepad.js` calls `navigator.vibrate` with a duration
   between 20 and 200 ms, gated on the device's vibration preference.

`RumbleSink` has no polling method on purpose: a pad with nothing to report costs
nothing.

## Discovery: Avahi over D-Bus, port 5353 untouched

`mando.local` is published by asking the system's own responder, never by opening
a socket: `avahi-daemon` already owns **5353** on every desktop distro, so a
library that opened its own socket would collide on the first install.

- Transport: `zbus` (pure Rust) on the system bus, `org.freedesktop.Avahi` →
  server object → `EntryGroupNew` → `AddAddress` + `AddService` → commit through
  the group's signals.
- Published names: host `mando.local`, service `_http._tcp`, instance `mando`.
- The address record asks for **no reverse (PTR) record** (`FLAGS_NO_REVERSE`):
  the daemon already owns the reverse record of that address, and claiming it
  makes the whole group fail to publish.
- When the LAN interface that owns `localIp` is known, the records are restricted
  to it, so `mando.local` does not also appear on loopback and on every VPN
  interface.
- A loopback or unspecified address is never published: a phone resolving
  `mando.local` to `127.0.0.1` would reach itself.
- The `Publication` handle keeps the records alive and withdraws them on
  `Ctrl-C`/`SIGTERM`; a leftover record would be stale.
- Every failure — no bus, no daemon, no permission, a refused name — is
  non-fatal: `/api/status` reports `mdns: null` and the IP plus QR code keep
  working. `mando doctor` reports a missing Avahi as `WARN`, never `FAIL`.

## Config file

`$XDG_CONFIG_HOME/mando/config.toml`, falling back to `~/.config/mando/config.toml`:

```toml
version = 2
default_layout = "default"
language = "es-ES"
sound_enabled = true
vibration_enabled = true

[devices]
"3f2a91c0d4e5b607" = "racing"

[devices."8a1c55d0e29b7f34"]
layout = "shooter"
name = "Salón"
```

- `default_layout` is what a device with no memory gets. It is validated against
  the catalogue **once, at startup**: a default the catalogue cannot serve falls
  back to `default` with one Spanish warning and the file is left as the user
  typed it.
- `[devices]` maps a device fingerprint to the layout its owner chose. Only a
  device that has sent `device_info` can be remembered; there is nothing stable
  to key on before that.
- Changing one phone's layout never changes the default for the next one.
- A remembered layout whose file is gone is dropped from the file and the default
  takes its place, so the next connection does not warn again.
- Loading never fails: a missing, empty, unreadable or corrupt file logs one
  warning and yields the defaults. Saving writes a temporary file next to the
  target and renames it into place, so a crash leaves the old file or the new
  one, never half of each.

### The file carries its version, and an old one migrates itself

The shape changed twice before anything recorded it: a device entry went from a
bare layout string to a table that can hold a name, and the four global defaults
arrived beside `default_layout`. Serde defaults were enough to *read* all of that
and not enough to rewrite it, because nothing in a file said which values it
already had. So the file has a version: `version = 2` is what this build writes,
and a file with no `version` key at all is version `1` — both historical shapes,
which the current parser reads and the current writer normalises.

On load, a file whose version is older is migrated in place, before anything reads
the settings:

1. The previous file is copied to `config.toml.v<from>.bak` beside it. The first
   backup of a version is never overwritten, so `config.toml.v1.bak` is what the
   machine had before Mando ever rewrote it, not the intermediate result of the
   last start. If the backup cannot be written, the migration does not happen at
   all: nothing is rewritten without a copy of what it replaced.
2. The settings are serialised in the current shape and written through the same
   rename-into-place every save uses, so a crash leaves the old file or the new
   one and the next start migrates again.
3. The migration is one `INFO` naming the backup, and the file is not touched
   again: a second load finds a file already in the current shape.

Nothing is lost on the way: names, remembered layouts, language, sound, vibration
and the layout default all survive, and a value the current build normalises on
read — an empty `default_layout`, a language the dictionary cannot speak — is
written normalised, which is what the version stamp is for.

A file written by a **newer** Mando is read and never rewritten: it keeps the keys
this build does not know, the version key included, and a save is refused with a
warning instead of downgrading the file and dropping them. A corrupt file is still
what it always was — one Spanish warning, the defaults, and the server starts.

## Layout catalogue

Layouts are JSON objects with `{id, name, areas}`; `areas` is the CSS grid rows
the renderer iterates. Two rules hold the catalogue together, because the
frontend fetches a layout by name and parses the body while it renders:

1. **The catalogue is keyed by file name, never by the `id` field inside the
   file.** An advertised identifier is always one `find` can serve.
2. **A user file is served only when it parses as a layout object.** A corrupt
   override falls back to the embedded layout instead of answering `200` with a
   body the browser cannot use.

- Built-in layouts are the nine files in `web/layouts/*.json`, embedded in the
  binary: `arcade-dpad`, `arcade-joystick`, `default`, `fighter-dpad`,
  `fighter-joystick`, `gameboy-dpad`, `gameboy-joystick`, `racing`, `shooter`.
- User layouts live in `$XDG_DATA_HOME/mando/layouts`, falling back to
  `~/.local/share/mando/layouts`. They add to the catalogue and shadow a built-in
  with the same id; the built-in keeps its name in the list.
- An id must match `[a-z0-9-]+` (checked before it becomes a path, in the handler
  and in the module), so `/api/layouts/..%2f..%2fCargo.toml` is a `404` and the
  manifest is never read.
- Writes only ever touch the user directory: an embedded layout cannot be
  overwritten or deleted by a request. Saving under a built-in id is allowed and
  logs a warning, because cloning a built-in layout is how the editor starts.
- "A layout id is only honoured if the catalogue can serve it" is applied at
  every crossing: the config default, the remembered layout, the `layout` claimed
  in `device_info` (a bad claim keeps the current layout and is not answered with
  an error, because this is a message stream), `POST /api/clients/:id/settings`
  (the whole patch is refused with `400`, so sound and vibration are not applied
  behind a layout change that never happened) and a saved layout.

## Panel browser test

`crates/mando-app/tests/panel_browser.rs` is the only test that needs a browser,
and it holds two families that need the same browser and two different
mechanisms. Both start the real `mando serve` in a scratch session; neither needs
Node or npm.

**The DOM family runs everywhere, CI included.**
`chrome --headless=new --dump-dom --virtual-time-budget=N <url>` loads the page,
lets it run and prints `document.documentElement.outerHTML` on stdout. There is no
socket to the browser and no protocol: the process either prints a DOM and exits
or the harness kills its process group at a deadline, and every failure carries
the browser's own log (`chrome.log` in the scratch directory, which `ci.yml` also
tails). It asserts what a serialised DOM can honestly show: the header, the empty
state and the two `<dialog>`s of a booted `/admin`, the dictionary painted in the
language the server stored (`<html lang>` included), a card — badge number, the
`mando-preview` host, the grid's `--cols`/`--rows` and the hidden empty state —
for pads connected over `/ws` while the page loads, `/admin?connect=1` opening the
dialog with the address and the QR it fetched, and `/demo` sizing its canvas and
painting its background from the game's own module.

Chrome prints the DOM when its virtual time budget expires, which can happen while
the page's `/ws/admin` socket is still handshaking — measured on the development
machine, about one run in five. A positive expectation is therefore re-sampled up
to five times. That is not a second chance for the panel: a page that never shows
the expected markup fails every attempt, and the last DOM and the browser's log
are printed with the failure.

**The `DevTools` family is for local runs.** It launches Chromium with
`--remote-debugging-port=0` and a temporary profile and talks to it over the
protocol with a blocking WebSocket client (`tungstenite`, a dev-dependency
already in the lock through axum). It holds what a dump cannot see: a
`button_down` lighting the drawing within a second, the editor's frame measuring
16:9 within a pixel, the «En uso» mark staying on the device's layout, a deletion
removing exactly the selected code, and `?connect=1` consuming its parameter.

It skips on `CI` with one printed line naming why and what restores it. The reason
is observed, not guessed: Google Chrome on the `ubuntu-24.04` runner accepts the
`DevTools` connection, enables the page domain and then parks inside a single
blocking call after `Page.navigate` — no error, no read timeout despite the socket
deadlines, no further breadcrumb for three minutes. Two runner rounds were spent
on it, and a hanging step teaches nothing. `MANDO_CDP_BROWSER_TESTS=1` runs them
under `CI` again on a runner whose Chrome finishes that call.

Browser discovery is `MANDO_CHROMIUM`, then `chromium`,
`chromium-browser`, `google-chrome`, `google-chrome-stable` or `chrome` on
`PATH`, then `~/.cache/ms-playwright/chromium-*/chrome-linux64/chrome`. With no
browser the test fails with how to provide one; `MANDO_SKIP_BROWSER_TESTS=1`
skips both families locally, and `CI` set together with that opt-out is a
deliberate failure. Every port comes from the kernel, every process is killed by
the handle that owns it (Chromium through its own process group), and every wait
has a timeout, so a hung page fails instead of hanging the suite.

`.github/workflows/ci.yml` runs `cargo run -p xtask -- ci` on every push and pull
request, installs Google Chrome from its `.deb` (Ubuntu's `chromium-browser` is a
snap wrapper, not usable in this container) and proves the binary exists
before the suite runs. `release-rust.yml` does the same for the release gate.

## Embedded assets

`web/` is compiled into the binary with `rust-embed`; a debug build (tests
included) reads it from disk, so editing a file needs no rebuild.

- `/` and `/admin` map to `index.html` and `admin.html`.
- Any other path is served only when its extension is one of the twelve the
  webapp uses: `html json js css png svg ico woff2 woff ttf otf eot`, each with
  its `Content-Type`.
- A path with a `..` segment is rejected **before** the embedded set is consulted
  (encoded `%2f` included); anything else is a bare `404`.
- `node_modules` is excluded from the embed and `crates/mando-server/build.rs`
  fails the build if `web/node_modules` exists: a dependency tree inside `web/`
  would be compiled into every release and readable in a debug build. The
  `#[exclude]` alone cannot prove this, because `rust-embed` fixes its set at
  compile time.

## CLI and diagnostics

```
mando [serve] [--port|-p <PORT>]        # default subcommand, env MANDO_PORT
mando doctor                            # eight checks, non-zero if one blocks
mando doctor --fix-udev [--dry-run]     # install the udev rule + module file
mando doctor --fix-firewall [--dry-run] # allow the port in the active firewall
mando doctor --probe-pad                # real pad, created and destroyed
```

`doctor` checks, in this order: the `uinput` kernel module, `/dev/uinput`,
whether the current user can write it, discovery through Avahi (2 s deadline,
`WARN` when missing), whether the HTTP port is free (`WARN` when taken), the
firewall (`FAIL` when it blocks the port), the autostart state, and whether a
newer Mando is published. Blocking failures exit non-zero with the exact fix in
Spanish.

### One set of checks, two renderers

The checks do not live in `mando-app`. They are
`crates/mando-server/src/diagnostics.rs`, because the panel is served by the
server and a second implementation behind `GET /api/diagnostics` would drift the
first time a sentence or an outcome changed. Three functions, and both callers
use all three:

- `observe(probe)` runs the probes and returns `Facts`: whether the module is
  loaded, whether the node exists, why it cannot be opened for writing, what
  Avahi answered, whether the port could be bound, what the firewall does with it,
  the two autostart paths, and the last published release tag (or why it could
  not be read). Nothing in it writes, and it starts no process of its own: the
  only programs it asks for are the read-only queries of `crate::firewall`. The
  published version is the exception to "this machine", and it is why
  `crate::update` is a module of its own — reading that answer runs `curl` or
  `wget` with read-only arguments, and the checks module stays a module that runs
  no program.
- `report(&facts)` turns facts into the eight checks — name, outcome, sentence.
  This is the single place a verdict exists.
- `render_text(&checks)` and `render_lines(&checks)` print them the way the
  terminal prints them. `GET /api/diagnostics` serves both the checks and that
  same text, so what the panel copies is byte for byte what `mando doctor` shows.

The port is the one fact that differs between the callers, and it has to: a
machine that is not serving asks whether it could bind the port (`WARN` when
somebody else holds it, which is usually an installed Mando already running),
and the server holds it, so the panel says so — `PortProbe::Free` and
`PortProbe::Served`. The verdict function is still one.

What did not move is privilege. `--fix-udev` and `--fix-firewall` stay in
`mando-app`, behind the command line, and `diagnostics.rs` owns no way to run a
program at all: its checks name the command in the sentence and the panel shows
it, for the person to run. `mando doctor` prints the lines and then its own
verdict (`READY` when nothing blocks, `BLOCKING` as the error), which are shared
constants so the copied report cannot disagree with the exit message.

The panel asks on demand, not on a timer. The checks take seconds — Avahi alone
gets two — so no request waits for them: the first `GET /api/diagnostics` starts
a run on the blocking pool and answers `state: "running"`, a request that arrives
meanwhile joins that run, and the panel paints «Comprobando…» and asks again
every 400 ms until the answer is `ready`. A report younger than five seconds
answers without touching the machine, which is what keeps that poll from starting
one run per poll; a modal reopened later gets a fresh one. The panel gives up
after fifteen seconds and says so, so a wedged probe can never leave the dialog
spinning.

### The one check that leaves the machine

The published-version check asks
`https://api.github.com/repos/verdulife/mando/releases/latest` — the repository
`install.sh` downloads from, compared against the installer by a test. It is
unauthenticated and read-only: one `GET`, one `tag_name`. Nothing in this
workspace speaks TLS, so the question goes through `curl` (or `wget`), the same
two programs the installer already needs; carrying a TLS stack and a root
certificate store would be a different product, and one that has to keep its
trust store current. A machine with neither client answers «no se pudo
comprobar».

Three outcomes and no failure: «al día», «hay una versión más nueva» (`WARN`, with
the published version named, because Mando works and the update is the user's
choice) and «no se pudo comprobar» (`WARN`, with the reason). An offline or
air-gapped machine must never see a red line here: nothing about it is broken,
and the installer's gate is a different question.

The attempt gets two seconds end to end — one client, no retries, a deadline in
`crate::update` that kills the process even if its own `--max-time` would not — so
`mando doctor` is still a command a user waits for, and the panel route never
waits at all. Only success is cached: the tag lives for six hours in
`$XDG_CACHE_HOME/mando/latest-release` (`~/.cache/mando` when the variable is
unset), which is what makes a program that runs at login ask once instead of
every session. The file can be deleted without breaking anything; a failure is
never written, so a laptop that was offline a minute ago recovers on the next run
instead of being wrong for hours.

### Reset: two acts, two routes

The settings modal offers two irreversible actions, and they are separate because
they are not the same act:

- **Olvidar los dispositivos** (`POST /api/devices/forget`) drops every
  `[devices]` entry: the custom name and the remembered layout of each device,
  and nothing else. The language, both feedbacks, the default layout and every
  layout file stay exactly as they were.
- **Volver a los valores de fábrica** (`POST /api/settings/reset`) does that and
  restores the four global defaults to what a fresh install has — `es-ES`, sound
  and vibration on, `default`.

Both go through `ConfigStore` like any other write: atomic rename, and a failure
puts the previous values back in memory and leaves the file byte-identical, so a
panel answered with a `500` is not running on a state no file holds. A file
written by a newer Mando cannot be reset at all — the write is refused for the
same reason every other write is. Neither can reach a layout the user created:
layouts are files in the layouts directory, not entries in `config.toml`.

A connected pad is deliberately untouched. Its name, layout, sound and vibration
are its own for the session; what a reset destroys is the memory behind it, so
the next connection arrives as a device nobody knows. The routes publish nothing
to `/ws`, and `tests/reset.rs` asserts that the pad hears nothing and keeps the
values it chose.

Both buttons ask first in the browser's own dialog, naming the count the server
reports (`rememberedDevices` in `/api/settings`, read again at the moment of the
click) and what will be lost, and both say afterwards what happened.

The `autostart` check reports what starts Mando at login, and it is the only
place that sees a machine with two mechanisms: one XDG entry is `OK`, nothing is
`WARN` with the installer as the fix, the XDG entry **and** a `systemd --user`
unit are `WARN` with the command that removes the extra start, a unit that
nothing switches on is `WARN` because it never runs, and an unresolvable home is
`WARN` rather than a guess. It reads the same paths `install.sh` writes and
deletes nothing: the file belongs to the user.

`--fix-udev` decides from one state snapshot and prints the plan before acting:
the rule and the module file are only written when their installed contents
differ, each command runs through `pkexec` (preferred) or `sudo`, `udevadm` is
reloaded and triggered, and the node is then probed up to ten times (200 ms
apart) because `udevadm trigger` only queues events. It does not run `modprobe`:
the module file in `modules-load.d` makes it load at boot. `--dry-run` prints the
plan and never reaches the executor.

`doctor --probe-pad` is the installer's gate: it creates a pad through the real
factory, waits for its Xbox 360 identity in `/sys/class/input`, writes the A
button and the X axis, destroys it and fails if the device survives or the kernel
rejects an event. It compares against the devices that already existed, so a real
Xbox pad plugged in cannot make it pass.

## Desktop presence

Mando lives on a desktop in three small pieces, and none of them is required for
the server to work.

**The tray icon.** While `serve` runs it registers a `StatusNotifierItem` through
`ksni`, which speaks the KDE/freedesktop protocol over `zbus` — the same pure-Rust
D-Bus stack discovery already uses, so no GTK, no Qt and no C library joins the
static binary. Its menu is the product in miniature:

- A header: `Mando <version>` and `Servidor en línea` (or `Servidor sin conexión`).
- One block per connected pad, in roster order: a heading with its number and the
  colour the panel gives that number (`Mando 1 · verde`), the name stored in the
  panel when there is one, then `Sonido` and `Vibración` as checkable rows and a
  `Layout` submenu holding the catalogue with the pad's current layout ticked.
- A foot with `Abrir el panel` (`xdg-open http://localhost:<port>/admin`),
  `Añadir un mando` (`/admin?connect=1`, which opens the connect dialog the panel
  already has, once: the page reads the parameter and drops it with
  `replaceState`, so a reload is a plain `/admin`) and `Salir`.

Both mouse buttons reach it: `MENU_ON_ACTIVATE` publishes `ItemIsMenu`, which is
what every host reads to send a left click to the menu, and it also withdraws the
`Activate` method so hosts that ignore the property stop waiting for a
double click. A left click that called `Activate` would leave the pads reachable
only with the right button.

No row changes the item it is drawn from. A row sends a `Command` down an
unbounded channel — the callbacks may not `await` — and one task writes it with a
`POST /api/clients/{playerId}/settings` carrying only the field the click touched
(the server treats a missing key as "leave it alone", so turning sound off cannot
clear the layout), reads `/api/clients` and `/api/layouts` again and redraws from
that answer. A change the server refuses therefore shows as unchanged, which is
the truth; the two-second refresh is what makes a change requested from the panel
appear in the menu.

**The icon is the helmet, and it follows the bar.** `scripts/generate-tray-icons.sh`
renders `web/logo.svg` once, off line, with `rsvg-convert`: it writes
`crates/mando-app/assets/mando-symbolic.svg` and two raw ARGB buffers per size,
white for a dark bar and black for a light one, at 16, 22, 24, 32, 48 and 64 pixels
(a thin bar's slot, GNOME's and Plasma's panel, and those slots at 2x). Everything
is `include_bytes!`d, so neither an SVG rasteriser nor an image decoder joins the
binary and the build stays hermetic.

`org.kde.StatusNotifierItem` has no light/dark switch, so both mechanisms a host
can use are provided:

- `IconName` is `mando-symbolic`, and the drawing is published to
  `$XDG_DATA_HOME/icons/hicolor/scalable/apps/` — but only once the session has
  accepted the item, so a machine with no bus leaves nothing in the user's home —
  the user icon-theme directory every theme inherits from. A host that resolves
  names looks it up in the theme and, when the name ends in `-symbolic`, paints
  *its own* foreground through the icon's alpha — the helmet then has the bar's
  exact colour, and a theme swap needs nothing from the server. Measured on this
  machine, in Omarchy's bar (`Quickshell`'s `SystemTray`,
  `/usr/share/omarchy/shell/plugins/bar/widgets/Tray.qml`): the item arrives as
  `image://icon/mando-symbolic` and the icon loads. `IconThemePath` and its
  `?path=` query are **not** honoured by the Quickshell installed here — it logs
  `Could not load icon "mando-symbolic?path=…"` and draws nothing — which is why the
  drawing goes into the theme instead of riding on the item.
- `IconPixmap` is always present, coloured for the bar's tint. A host that ignores
  names, or whose theme lookup fails, draws one of those. In Omarchy's bar the name
  wins whenever it is set (`image://icon/…` over `image://qspixmap/…`), so the
  pixel maps are the floor, not the ceiling.

The tint comes from the bar's own answer when the desktop publishes one: Omarchy
generates `~/.local/state/omarchy/current/theme/colors.toml`, which is what its
`Commons/Color.qml` reads for `foreground`, so `mode` — or the brightness of
`foreground` when there is no `mode` — decides which pixel map is shipped. It is
re-read on every refresh, so swapping theme moves the icon. Everywhere else the
answer is a dark bar, the usual case, and hosts that tint the name cover the rest.
A home that refuses the file turns `IconName` off and leaves the pixel maps doing
the work: an unresolvable name is worse than no name, because a host that prefers
names would then draw nothing at all.

Absence is detected twice, because it has two shapes. A session with no bus makes
`spawn()` fail (headless run, `ssh` without a session): one `WARN`, and the server
starts anyway. A bus without `org.kde.StatusNotifierWatcher` (bare WM, GNOME
without the AppIndicator extension) is reported through the tray's own
`watcher_offline` callback: one `INFO`, and the item waits for the watcher to
appear instead of dying. `crates/mando-app/tests/second_instance.rs` starts a real
server on a session with no bus and requires `/health` to answer, so a tray that
stops the server is a test failure, not a missing icon.

The quit path is a notification rather than a channel on purpose: dropping a
channel's sender resolves its receiver, so a tray that could not start would stop
the server it failed to decorate. `Notify` keeps the wait alive with no permit.

**The Omarchy panel.** `packaging/omarchy-plugin/mando-panel/` is a Quickshell
plugin for Omarchy's bar (id `mando.panel`, a `bar-widget` whose entry point is
`Panel.qml`), and it is a client of the running server like the tray is: it holds
no crate, reads the same HTTP routes and writes the same
`POST /api/clients/{playerId}/settings`. A left click opens a panel with one block
per pad — its number in the pad's own colour, its name, the layout it draws, a
sound switch, a vibration switch and the layout selector — and then the two rows
that open `/admin` and `/demo` in a browser. A right click opens the menu the
tray's menu became: the version and whether the server answers, `Salir`, `Abrir
el panel web` and `Abrir la demo`, in `qs.Ui`'s `PopupCard` and `PopupMenuRow`s
(the shell's own context menu, not a menu protocol). The pads stay in the panel:
a native menu row cannot paint a pad's colour or hold the layout catalogue without
a submenu, and the panel already draws both with a poll behind them and a keyboard
walk over them. `Salir` is the one command that needs the server itself, so it
calls `POST /api/shutdown` through the helper; the menu says `Parando Mando…`
while the request is out and `Mando se ha detenido.` afterwards, until a server
answers again. `omarchy-shell mando.panel toggle` opens and closes the panel from
a keybinding, run on every bar surface so it appears on the monitor in front of
the person.

The mark is the tray's artwork, shipped and drawn: `mando-symbolic.svg` beside the
panel is a copy of `crates/mando-app/assets/mando-symbolic.svg`, and `Helmet.qml`
draws it with an `Image` instead of carrying a second copy of its paths. It is the
same file `scripts/generate-tray-icons.sh` writes beside the pixel maps, having
rasterised the same drawing out of `web/logo.svg`, so the bar shows the silhouette
and the proportions it showed before; `tests/status_contract.py` pins the copy
byte for byte against the original, its three paths against `web/logo.svg`, and
its square viewBox against the canvas the generator derives from that file's box.
The artwork ships in black ink, so the file is drawn as it is while the bar's
`foreground` is dark and painted through a mask when it is light — the trick
Omarchy's own `Tray.qml` uses on a symbolic icon, and not `MultiEffect`'s
colorization, which keeps the source's lightness and would leave a dark fill dark.
The same drawing is dimmed when no pad is connected.

The data path is one helper process per snapshot — `mando_status.py`, started as
`python3 -I` — rather than QML fetching the API itself. The port is not stored
anywhere a plugin could read it (`--port`, `MANDO_PORT` or the widget's own
setting, and `config.toml` has no field for it), a `Process` carries a deadline
QML cannot talk it out of, and the helper is testable with `python3` alone. It
bounds every read at 1.5 s and every answer at 64 KiB, keeps each string under
sixty characters and drops control characters, so a device name cannot become a
novel or a markup sink. The panel asks once when it loads, so the mark's dim state
is true before it has been opened, and then nothing until it opens: no timer and
no process while it is closed, one read on opening, one after each change and one
every three seconds while it stays open. A pad that arrives appears on the next
snapshot; a pad that leaves closes the layout page that was about it.

A change is drawn at once and held until an answer that started **after** the
write lands, so a snapshot already on its way with the old value cannot throw a
switch back — the same rule the tray's menu follows by redrawing from the answer.
Every way the server can be missing is a sentence rather than an empty box: absent,
no pad connected, an older server without the route (a `404` on `/api/clients`), an
answer that is not the contract, and a `python3` that never ran.

**Installing it, and one icon by construction.** `install.sh` owns this the same
way it owns the autostart entry. When Omarchy is present — its plugin directory and
the `omarchy` command, both — it symlinks a plugin into
`~/.config/omarchy/plugins/mando-panel`, asks the shell to rescan its plugins and
runs `omarchy plugin enable mando.panel --before omarchy.clock`; without Omarchy it
says one line, downloads nothing and installs nothing of the panel, because the
server and its tray work without it.

Which plugin it links depends on which installer is running. From a checkout the
plugin is the tree's own `packaging/omarchy-plugin/mando-panel` (or
`MANDO_PANEL_SOURCE`), and the link is what keeps it in step with the checkout.
The published `mando-installer.sh` is a single file and cannot carry a folder of
QML, Python and JSON, so the release publishes it as its own asset,
`mando-panel.tar.gz`, built by `scripts/build-panel-package.sh`; a downloaded
installer fetches that from the release it is installing from and verifies it
against the same `SHA256SUMS` the binary comes with, before unpacking anything.
The unpacked copy is installed at `~/.local/share/mando/mando-panel` (under
`--prefix`, `DIR/share/mando/mando-panel`) and the config link points there: an
unpacked copy inside the installer's temporary directory would be deleted on the
way out and the bar would be left drawing a plugin that no longer exists. On a
machine without Omarchy nothing is downloaded at all; a release without the asset,
and an asset whose SHA-256 does not match, are each one sentence with the panel
skipped and the tray kept, and neither is a failed installation. What nothing
verifies is that a real shell on a second machine loads the plugin after the
rescan, or that a real dispatch publishes the asset.

That leaves one question the plugin and the server cannot answer between them:
two icons. The panel draws a helmet, the tray draws the same helmet, and each one
answers only its own button, which reads as a broken tray. The decision lives in
`install.sh` and is written into the autostart entry's `Exec`:
`... serve --no-tray` when the shell accepted the plugin, plain `serve` otherwise.
The installer is the only actor that knows both facts that decide it — whether
Omarchy is installed *and* whether the shell took the plugin. A server that probed
for the link at start would turn its tray off on the machine where the shell
refused the plugin (or where an old link survived) and leave that machine with no
icon at all, which is worse than two; and the panel cannot decide either, because
it is a client of a server that has already chosen by the time the panel loads.
What the user gets is a file they can read and edit, and `--no-tray` stays the
explicit override it always was.

Python and QML are outside `cargo xtask ci`, so the plugin carries its own two
checks: `tests/status_contract.py` (the helper against a stub server, including a
refusal,
an old server, an unreadable answer, a hostile name and every answer a stop can
get) and `tests/qml_logic.py` (the real `Panel.qml` in an offscreen Quickshell,
driving a toggle to a stub and back, a layout write, a pad leaving, a pad arriving,
the menu's four rows and the sentence a missing server becomes there, `Salir`
reaching the stub as one `POST /api/shutdown`, and the promise that a closed panel
asks for nothing).

**One autostart mechanism.** `install.sh` writes the XDG entry
`~/.config/autostart/mando.desktop` and nothing else. It carries `--no-tray`
exactly when the bar panel was installed and enabled, which is the one-icon rule
described above; the entry is the only place it is written. It used to write a
`systemd --user` unit beside it, which the installer did not enable — so the
machine that looked double-armed was in fact single-armed, and any user who did
enable the unit got two servers at login. The XDG entry is canonical because:

- every desktop honours it and every distro has it, while a `systemd --user`
  session is not universal (S7: the script installs on Ubuntu, Debian, Arch);
- it needs no `enable` step, so there is no half-installed state;
- it inherits the login session's environment, which is exactly what the tray icon
  needs, and a user unit's environment is a second thing to get right.

What was given up is `Restart=on-failure`. `doctor`'s `autostart` check reports a
leftover unit from an older installer rather than deleting it, and the second
instance's sentence means a double start is harmless even then: the second one
cannot bind the port and leaves instead of crashing.

**A second instance that explains itself.** Before binding, `serve` asks the
wildcard bind it is about to use. `AddrInUse` means somebody else holds the port,
and only then is `/health` requested on `127.0.0.1:<port>` with a 900 ms deadline
(no HTTP client crate: one `Connection: close`, one read, `serde_json` on the
body). The answer must say `status: ok` **and** the protocol revision this build
speaks, in which case Mando prints

```
Mando ya está en marcha en http://localhost:7355/: no hace falta arrancarlo otra vez.
```

and exits `0` — nothing failed, the thing the user asked for is running. A foreign
program, a different protocol revision, a non-200 answer or no answer at all keeps
the `no se pudo servir en 0.0.0.0:<port>: Address already in use` error, because
there the port really is somebody else's.

## Packaging

Two user artifacts, both built by `.github/workflows/release-rust.yml` on a `v*`
tag: `mando-installer.sh` and `mando.AppImage`. The same release also publishes
`mando-x86_64` (the static binary), `mando-panel.tar.gz` (the Omarchy bar panel,
because the installer is a single file and cannot carry a folder of QML and
Python) and `SHA256SUMS`, because the installer downloads and verifies them, plus
a build-provenance attestation over those five published files — `SHA256SUMS`
included, since it is what the installer checks the binary and the panel against.

`mando-panel.tar.gz` is one top-level `mando-panel/` folder, built by
`scripts/build-panel-package.sh` from `packaging/omarchy-plugin/mando-panel` with
fixed metadata (two builds of one commit are byte-identical) and without the
`__pycache__`/`*.pyc` that running the plugin's Python tests leaves behind. The
name is one string in three places — the workflow, `readonly PANEL_ASSET` in
`install.sh`, and `SHA256SUMS` — and `crates/mando-app/tests/release.rs` fails if
any two of them drift; it also runs the script and reads the tarball, so the
recipe is tested where it is used.

The workflow also runs on demand (`workflow_dispatch`, with the tag as an input).
A manual run does everything a tag run does — toolchain, `/dev/uinput` plumbing,
checks, static build, AppImage, baked installer, panel package, checksums — and
stops before the attestation and the upload, leaving the five files as a
workflow-run artifact. The release is therefore never the first execution of the
release path.

Two scripts belong to that path and are tested by
`crates/mando-app/tests/release.rs`:

- `scripts/check-release-version.sh` compares the tag with the version the built
  binary reports and stops the release when they differ. The tag is what the
  installer puts in the download path and what the AppImage stamps; the version
  comes from `[workspace.package] version`, which is what `mando --version` and
  the panel print.
- `scripts/bake-installer.sh` writes `dist/mando-installer.sh` and rewrites only
  the `readonly BAKED_VERSION=` line of `install.sh`. It compares that line with a
  placeholder inside `resolve_version`, so a substitution over the whole file
  rewrites both and the published installer stops saying it does not know which
  version to install; the script refuses a tag that is not `v<semver>`, refuses
  to leave the placeholder behind and checks the result parses.

`sha256sum --check --strict` runs over the generated `SHA256SUMS` before anything
is uploaded, so a truncated or renamed artifact fails the release instead of
publishing the rest of it.

`install.sh` (published as `mando-installer.sh` with its version baked in) does,
in order:

1. Refuses to run as root — the autostart entry would land in root's home. It
   then checks Linux x86_64, resolves the version, and requires `udevadm` plus one
   of `pkexec`/`sudo` (except in staged mode).
2. Downloads `mando-x86_64` and `SHA256SUMS` with bounded timeouts, or takes
   `--binary` plus `--sums`, and verifies the SHA-256 before installing anything.
3. Installs the binary, the udev rule and the module file, all through **one**
   elevation request.
4. Runs `modprobe uinput`, `udevadm control --reload-rules` and
   `udevadm trigger --name-match=uinput`.
5. Runs `mando doctor --probe-pad`. A failure aborts the installation with the
   binary's own Spanish diagnosis.
6. Only if the probe passed, links and enables the Omarchy bar panel when Omarchy
   is installed (see *Desktop presence* above) — downloading `mando-panel.tar.gz`
   from the release and verifying it against `SHA256SUMS` first when the plugin is
   not beside the script, and never downloading it on a machine with no Omarchy —
   and then writes the XDG autostart entry, so a failed gate never leaves a
   machine armed to start a pad-less server. The entry carries `--no-tray`
   exactly when the shell accepted the panel: one icon, decided where both facts
   are known. No systemd unit is written: see *Desktop presence* above for why the
   entry is the only mechanism.

Paths: `/usr/local/bin/mando`, `/etc/udev/rules.d/60-mando-uinput.rules`,
`/etc/modules-load.d/mando-uinput.conf`, `~/.config/autostart/mando.desktop` and,
on an Omarchy machine, `~/.config/omarchy/plugins/mando-panel`. `--prefix DIR`
writes the same under `DIR` (the panel link included, under `DIR/etc/omarchy`,
never in the caller's home) and runs none of `modprobe`, `udevadm` or
`systemctl`; `--dry-run` prints the plan. Re-running is safe: `~/.config/mando` is
never touched.

### Undoing it: `mando uninstall`

ADR 0004, decision 5, promises it in the binary, and that is where it lives
(`crates/mando-app/src/uninstall.rs`): `mando uninstall` removes exactly the six
paths above and nothing else — no wildcard, no remembered path, and exactly one
recursive delete, the panel's unpacked copy. `--prefix DIR` takes the six from
`DIR`, which is the only way a test can run it without touching the machine's
`/etc` and `/usr/local`.

- **A running server is asked to stop first.** The processes whose
  `/proc/<pid>/exe` is this exact binary — `mando uninstall` itself excluded —
  receive `SIGTERM` through the system's `kill` (the workspace forbids `unsafe`,
  so there is no `kill(2)` of its own and a dependency for one signal is a worse
  trade than the program every Linux carries). `SIGTERM` is the signal `serve`
  already handles: it withdraws `mando.local` and exits `0`. Nothing is `SIGKILL`ed; a server that ignores the
  request is named in the summary and the run continues, because unlinking a
  running binary is harmless on Linux.
- **Privileges once, and only where they are needed.** Each target is removed
  directly first, so an uninstall run as root asks for nothing and a staged
  install in the user's own tree asks for nothing. The paths that answer `EACCES`
  are collected into **one** `pkexec` (preferred) or `sudo` invocation of
  `rm -f` — the same wrapper and the same single request `install.sh` makes.
- **The panel leaves through the shell's own command.** Omarchy records which
  plugins are in the bar in a file this repository does not own, so `mando
  uninstall` asks it to drop `mando.panel` and then removes the link — only when
  the link is really there, only through `PATH`, and never failing the run when
  the shell refuses or is not installed: the link is what this command owns.
- **The panel's unpacked copy is the one directory it removes, and the fence is
the point.** A download from the release unpacks the plugin at
  `$XDG_DATA_HOME/mando/mando-panel` (or `DIR/share/mando/mando-panel`), so undoing
  it means a recursive delete. It runs only when the target is byte-equal to the
  copy this run resolved, named `mando-panel` inside a directory named `mando`, and
  `symlink_metadata` says it is a real directory — a symlink in that position is
  refused and left alone, because `remove_dir_all` behind a link deletes the tree
  it points at. `~/.local/share/mando` itself and `…/mando/layouts` beside the copy
  are unreachable by construction and are listed as kept; every other directory
  still gets the plain refusal, and a copy this user may not delete is reported
  rather than escalated, because the one escalation here is `rm -f`.
- **The user's data is not the installer's.** `~/.config/mando` and
  `$XDG_DATA_HOME/mando/layouts` are kept, and listed as kept. `--purge` removes
  them together with the tray icon the server published, after printing what that
  costs: the device names, the remembered layouts, the language, sound, vibration,
  the layout default and the layouts the user created.
- **Idempotent, and honest about a machine with nothing installed.** A missing
  target is not an error, and a run where nothing existed says so and exits `0`.
  Anything that is still there afterwards — a directory where a file should be, a
  path that needed privileges no wrapper could ask for — is reported and makes the
  command exit non-zero.

What it does not do: `udevadm control --reload-rules`. The rule stops applying at
the next reload or reboot, and the summary says so; the command's contract is the
files the installer wrote, and one `rm` per file is the whole of it.

`scripts/build-appimage.sh` assembles an AppDir (binary in `usr/bin/mando`,
`AppRun`, `.desktop`, icon rendered from `assets/icon.svg` with `rsvg-convert` or
ImageMagick) and calls `appimagetool`. It refuses a binary that is not
statically linked unless `--allow-dynamic` is passed for a local smoke test.
`AppRun` checks `/dev/uinput` on every start; with a terminal it offers
`mando doctor --fix-udev`, without one it warns and serves the webapp anyway. It
forwards `serve`/`doctor` as the first argument and prepends `serve` otherwise,
so `mando.AppImage --port 7400` works.

The static `x86_64-unknown-linux-musl` binary is what makes a single script
valid on Ubuntu, Debian, Arch and Fedora: no shared libraries, nothing for the
distribution to resolve.

**Not verified on CI yet.** Neither `release-rust.yml` nor the new `ci.yml` has
been executed on GitHub's runners, CI has never produced the static musl build,
no tag has ever been released and no artifact has ever been published. What was
proven on a development machine (task log L58, L61, L62, L63, L75) is every part
that does not need the musl toolchain, plus the static build itself: the AppDir and AppImage assembly
from a debug binary with `--allow-dynamic`, the `AppRun` forwarding both a
subcommand and the inserted `serve`, the baked installer resolving its tag, a
staged install from a local `--binary`/`--sums` with the real probe, the checksum
refusing a tampered binary and an incomplete `SHA256SUMS`, the panel asset being
packaged, published, downloaded from a stub release, verified and unpacked, and a
`x86_64-unknown-linux-musl` binary that `file` calls `static-pie linked` and that
serves.
There has been no install on a clean machine, and no `workflow_dispatch` run that
published or failed to publish the panel asset.
The installer's tray and panel download is only ever exercised against a stub
`curl` and a stub release: a real download from a real GitHub release has not
been tried, because no such release exists yet.

## Data flow

```
[phone webapp in web/]
   │ pointer events over the WebSocket at /ws
   ▼
[axum server (mando-server)] ──► [session: player id, held inputs, layout]
   │                                        │
   │                                        ▼
   │                              [VirtualPad actor thread]
   │                                        │ writes events
   │                                        ▼
   │                              [/dev/uinput] ──► kernel ──► SDL / game
   │                                        │
   │        ◄── EV_FF (upload, play, stop) ─┘
   ▼
[{type:"rumble", value}] ──► navigator.vibrate

[Avahi over D-Bus: mando.local]  (convenience; the IP and QR code are primary)
```

## Legacy Bun implementation (frozen)

`src/server.ts` is a single Bun file that serves the webapp from `src/public/`,
speaks the same JSON protocol over `/ws`, publishes `mando.local` with
`bonjour-service` (falling back to the LAN IP when no responder exists), exposes
a similar API (`/health`, `/api/status`, `/api/clients`, `/api/qr`,
`/api/layouts`) and creates one `X360Controller` per connected device through
`vigemclient` + ViGEmBus on Windows. `src/gamepad.ts` wraps that client,
`src/vigem-installer.ts` installs the driver from the copy embedded in the
executable, and `src/tray.ts` adds a tray icon. `scripts/*.ts` produce
`dist/mando.exe`, which is what GitHub Releases ships today.

It is kept as the released line and gains no features. The Rust line does not
share its code, its platform assumptions or its persistence: the Bun server keeps
state in memory, its layouts live under `%APPDATA%/Mando/layouts`, and its
frontend copy in `src/public/` is frozen rather than maintained.

## Known friction

- Without the udev rule the server still runs, with no pads: `gamepadClient` is
  `false` and nothing creates a device. `mando doctor` says so and
  `--fix-udev` fixes it.
- `TAG+="uaccess"` relies on a logind seat. Over SSH, or on a machine booted
  without a graphical session, the ACL never lands and `--fix-udev` says so,
  pointing at the `input` group instead.
- The force-feedback loop costs 250 wakeups per second per idle pad, by design.
- Tailwind's source detection stays automatic on purpose, so it scans the whole
  repository. `source(none)` plus an explicit file list was measured in this tree
  and dropped fifteen utilities the frontend really generates, because
  `web/layout-builder.js` builds elements and classes through strings and those
  never appear literally in a scanned file. The accepted consequence is the other
  direction: a new word in a comment, a document or a test can add a utility, so
  regenerating `web/styles.css` after such an edit is part of the change, and
  `git diff --stat web/styles.css` is the check.
- The AppImage reuses `mando doctor --fix-udev` for privileges, so the AppImage
  and the installer share one code path for permissions.
- Installing does not add automatic updates: re-running the installer is the
  update mechanism.

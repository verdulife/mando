# Mando panel for Omarchy

A Quickshell bar widget for [Omarchy](https://omarchy.org): the helmet in the
bar, behind a left click the pads Mando has connected — their number, their
colour, their name, sound and vibration, and the layout each one draws — plus the
two rows that open the web panel and the demo in a browser, and behind a right
click the menu the tray icon used to carry: which Mando this is, whether it
answers, and **Salir**, which stops the server.

The plugin is a client of a running Mando, which is a separate program in this
repository. Everything it shows is read from Mando's own HTTP API, so it holds no
copy of the layout catalogue and no list of devices.

## Requirements

- Omarchy's Quickshell desktop (`omarchy-shell`, the `quattro` line): the plugin
  imports its `qs.Commons` and `qs.Ui` modules.
- `python3` for `mando_status.py` — the same interpreter Omarchy already uses for
  `~/.config/omarchy/bar_sysinfo.py`.
- A running Mando for live data. Its address is `http://localhost:7355` unless it
  was started with another port.

## Install

**The installer does it.** `install.sh` links the plugin into
`~/.config/omarchy/plugins/mando-panel`, asks the shell to rescan its plugins and
enables it through the shell's own command — the same three steps below, run for
you:

```bash
ln -sfn "$PWD/packaging/omarchy-plugin/mando-panel" ~/.config/omarchy/plugins/mando-panel
omarchy-shell shell rescanPlugins
omarchy plugin enable mando.panel --before omarchy.clock
```

Where the plugin comes from depends on which installer is running. From a copy of
this checkout the installer finds it beside itself
(`packaging/omarchy-plugin/mando-panel`, or `MANDO_PANEL_SOURCE`), links it, and
the link is what keeps the plugin in step with the checkout: saving a file under
the plugin's own folder reloads it on the bar. The published
`mando-installer.sh` is a single file and cannot carry a folder of QML, Python and
JSON, so the release also publishes `mando-panel.tar.gz`, built from this folder
by `scripts/build-panel-package.sh`; a downloaded installer fetches it from the
release it is installing from and verifies it against that release's
`SHA256SUMS` before unpacking a byte, then installs the unpacked copy at
`~/.local/share/mando/mando-panel` (under `--prefix`, `DIR/share/mando/mando-panel`)
and links that. The copy is outside the installer's temporary directory on
purpose: that directory is deleted on exit, and a link to a deleted plugin leaves
the bar drawing a broken one.

The installer only does any of this when Omarchy is really there — its plugin
directory *and* the `omarchy` command. On a machine without Omarchy it says one
line, downloads nothing at all and installs nothing of this; the server and its
tray work without the panel. A release without the asset, or an asset whose
SHA-256 does not match the sums, is not a failed installation either: it is one
sentence, no panel, and the tray as the only icon. Nothing unverified ever reaches
the shell.

If the shell does not accept the enable, the installation is not a failure: the
plugin stays linked and the tray icon stays on, so the bar is never left with no
icon at all. The same command above puts it in the bar once the shell agrees.

`omarchy plugin validate packaging/omarchy-plugin/mando-panel` is the check the
shell runs at load time, and `omarchy plugin disable mando.panel` takes it out of
the bar.

## Uninstall

`mando uninstall` asks the shell to stop drawing the plugin (`omarchy plugin
disable mando.panel`, run only when the link is really there) and then removes
`~/.config/omarchy/plugins/mando-panel` and, when the installer unpacked the
plugin from the release, the copy it left at
`~/.local/share/mando/mando-panel` — with its contents, because it is a folder. It
touches no other plugin, and on a machine where this one was never installed it
says so and continues. An install from a checkout leaves nothing behind beyond
the link, because the plugin is one link into it. The copy is the only directory
this command ever removes: the fence is that exact path, so `~/.local/share/mando`
and the layouts catalogue inside it are never touched, and a symlink where the
copy should be is refused rather than followed.

## One icon, and why the installer decides it

The bar draws a helmet for this panel and the server's `StatusNotifierItem` draws
the same helmet. With both, the bar shows two Mando icons, each answering one
button — which is exactly the "broken tray" report that reached this plugin. So
an installation whose panel the shell accepted writes `Exec="<mando>" serve
--no-tray` into `~/.config/autostart/mando.desktop`, and the server it starts at
login has no tray to duplicate.

The decision lives in `install.sh` because it is the only actor that knows both
facts it depends on: whether Omarchy is installed and whether the shell accepted
the plugin. A server that looked for this link at start would turn its tray off on
a machine where the shell refused the plugin — or where a link survived an older
install — and leave it with no icon at all; and the panel cannot decide, because
it is a client of a server that has already chosen by the time the panel loads.
`serve --no-tray` (or `MANDO_NO_TRAY=1`) is still the explicit override, for a
shell the installer does not manage.

The plugin id is `mando.panel`. Omarchy reserves the `omarchy.` prefix for its own
plugins, so this one is namespaced under the product, and the folder is named
after the plugin rather than after the id — the catalogue reads the id out of
`manifest.json`.

## What it does

| | |
|---|---|
| Left click | Opens the panel |
| Right click | Opens the menu: the version, whether the server answers, `Salir`, `Abrir el panel web` and `Abrir la demo` |
| Panel rows | One block per pad, then `Abrir el panel web` and `Abrir la demo` |
| Pad block | Its number in the pad's colour, its name, the layout it draws, a sound switch, a vibration switch and the layout selector |
| Keyboard | ↑/↓ walks the rows, →/← opens and leaves a layout page, Return activates, Escape closes |
| IPC | `omarchy-shell mando.panel toggle` (also `open`, `close`, `refresh`), run on every bar surface so a keybinding lands on the screen in front of you |

Each pad's number takes one of the eight tones the admin panel and the tray use,
in the same order, so the second phone is the same colour everywhere; a ninth pad
starts the cycle again. `tests/status_contract.py` keeps that copy equal to
`web/styles-input.css`.

## The mark is the tray's artwork

`mando-symbolic.svg` beside the panel is a copy of
`crates/mando-app/assets/mando-symbolic.svg` — the file the tray embeds and
publishes to the icon theme, and the one `scripts/generate-tray-icons.sh` writes
beside the pixel maps, having rasterised the very same drawing out of
`web/logo.svg`. The panel draws **that file** (`Image`, `PreserveAspectFit`,
decoded at physical pixels) instead of a second drawing of its three paths, so the
bar shows exactly the silhouette and proportions the tray showed before. There is
one copy more than strictly needed and no way for it to drift quietly:
`tests/status_contract.py` pins the copy against the original byte for byte, its
three paths against `web/logo.svg`, and its square viewBox against the canvas the
generator derives from that file's box.

The artwork ships in **black ink**, which is right on a light bar and invisible on
a dark one, so `Helmet.qml` decides once: a dark `foreground` draws the file as it
is, and a light one paints the colour through the shape — a rectangle of the
colour masked by the image, which is what Omarchy's own `Tray.qml` does with a
symbolic icon. Not `MultiEffect`'s colorization: it keeps the source's lightness,
so a dark fill would stay dark on a dark bar.

The mark is dimmed (`Qt.darker(foreground, 1.55)`, the shell's own way of saying
"nothing here") when there is nothing to control: no server answering, or no pad
connected.

## Where the numbers come from

The panel asks `mando_status.py` for one snapshot, and the helper asks Mando:

| Route | What it is for |
|---|---|
| `GET /health` | `version` — what the menu's first row names — and the cheapest proof that the server is there |
| `GET /api/clients` | The pads: `playerId`, `number`, `name`, `layout`, `soundEnabled`, `vibrationEnabled` |
| `GET /api/layouts` | The catalogue the selector offers |
| `GET /api/settings` | `defaultLayout`, only to caption the default in the selector |
| `POST /api/clients/{playerId}/settings` | The three changes: sound, vibration, layout — one field each, so a switch cannot clear a layout |
| `POST /api/shutdown` | `Salir`: the server's own graceful stop, which withdraws `mando.local` |

**Why `POST /api/shutdown` exists, and what it does not protect.** The tray could
stop Mando because it owned the process; a widget cannot, and killing `mando` from
a bar would skip the shutdown that withdraws the published name. So the server
grew one route, and it answers only a client of **its own machine**: the peer has
to be loopback, the method has to be `POST`, the request has to carry a JSON
content type, and it must not carry an `Origin`. A phone on the Wi-Fi is refused
(403), a navigation and a bookmark are refused (405), and a form — the one
cross-origin request a browser sends without asking the server first — is refused
(415). What it cannot do is keep out another process or another local user of the
same machine: there is no token to keep and no safe place to keep one, so this is
a convenience for local clients, not a security boundary. The plugin calls it
through the helper, which is the only process in the widget's world that speaks
HTTP.

**A helper process rather than QML fetching the API itself.** Three reasons, and
the third is the one that decided it. The port is not stored anywhere a plugin
could read — it comes from `--port`, `MANDO_PORT` or the widget's own setting,
and `config.toml` has no field for it — so something has to resolve those three.
A `Process` carries a deadline the QML side cannot talk it out of, and the helper
bounds every read at 1.5 s and every answer at 64 KiB, which is the rule for
drawing data a network sent. And the helper is testable with `python3` alone
against a stub server, so every answer the panel has to survive is a case in
`tests/status_contract.py` rather than a story. What it costs is one `python3`
start (a few tens of milliseconds) per snapshot — only while the panel is open.

**When it asks.** Once when the widget loads, so the mark's dim-or-lit is true
before the panel has ever been opened; then nothing at all until the panel opens;
then once on opening, once after every change, and every three seconds while it
stays open. A closed panel runs no timer and starts no process.

A pad that arrives while the panel is open appears on the next snapshot, three
seconds at most, with its rows. A pad that leaves takes its block with it — and
if its layout page was open, the page closes with it rather than sitting over a
pad that is gone.

## When something is missing

Each of these is a sentence in the panel, never an empty box and never a crash:

| Case | What the panel says |
|---|---|
| Mando is not running, or nothing answers on the port | `No se pudo contactar con Mando en el puerto 7355.` plus a `Reintentar` row |
| Mando is there and no pad is connected | `Ningún mando conectado.` plus the two browser rows |
| The server is older than this plugin and has no `/api/clients` | `Este Mando es más antiguo que este panel…` |
| The server answers something that is not the contract | `Mando contestó algo que este panel no pudo leer.` |
| `python3` is missing, so the helper never ran | `El ayudante del panel no llegó a ejecutarse.` |
| A change the server refused | The meta line says so for four seconds; the next answer shows the truth |
| The server did not stop (older than the route, refused the stop, or gone) | The menu's state row says which, for four seconds |
| The stop was accepted | The menu says `Parando Mando…` and then `Mando se ha detenido.` until a server answers again |

A change is drawn the moment it is asked for, and then held until an answer that
started **after** the write lands: a snapshot already on its way with the old
value cannot throw the switch back. A change the server refuses is not kept — the
next snapshot shows what the server really holds.

## Settings

| Key | Default | What it is |
|---|---|---|
| `port` | `7355` | The port Mando serves on. `MANDO_PORT` is used when the setting is absent, and 7355 when neither says anything |
| `iconSize` | `16` | Fallback mark size on an Omarchy that sets no bar icon size; on a current one the bar's own size wins |

## Languages

The panel's words follow the language Omarchy is set to, read live: `i18n/es.json`
and `i18n/en.json` through `Commons.Translations`. A Spanish regional code
(`es-MX`) falls back to `es.json`, which is why only the base language is shipped.
Pad names come from Mando and are drawn as text with `textFormat: Text.PlainText`
on every `Text` in the panel, so a device called `<img src=…>` is a device with a
funny name. Tooltips and section headers only ever carry the plugin's own strings.

Mando's *server* answers errors in the language stored in its own `config.toml`;
the panel keeps its user-facing sentences in the shell's language and leaves the
server's words in the shell's log, which is why a refusal reads as the plugin's
own sentence rather than the server's.

## Tests

```bash
python3 -m py_compile mando_status.py tools/stub_server.py tests/*.py
python3 tests/status_contract.py      # the helper, against a stub server
python3 tests/qml_logic.py            # the panel, in a headless Quickshell
omarchy plugin validate .             # the manifest checks the shell runs
omarchy agent look plugin .           # the mark, on a strip of bar
```

`tests/status_contract.py` needs only Python. It starts a stub server, checks the
snapshot (version included), a toggle there and back, a connection refused, a
server too old to have the routes, an answer that is not JSON, a name full of
control characters and markup, every answer a stop can get (`stopping`, a server
that only answers a local client, one older than the route, one that says `ok`
without stopping, and one that is not there), and that the pad palette and the
mark still match the files they were copied from.

`tests/qml_logic.py` runs the real `Panel.qml` in an offscreen Quickshell against
four stub servers (one pad, no pads, an older server, an unreadable answer) and a
closed port, and fails on anything but `ALL OK`. It needs `quickshell` and
Omarchy's `shell/` directory (`OMARCHY_SHELL`, `/usr/share/omarchy/shell` by
default). What it proves, in the words of its checks: the pads and their rows, the
colour of the mark, a toggle that reaches the server and comes back, a stale
answer that cannot undo it, the layout page and the layout write, a pad that
leaves closing its own page, the four ways a server can be missing, a pad that
arrives while the panel is open, the right click menu (its four rows, the sentence
a missing server becomes there, «Salir» disabled when there is nothing to stop,
the click outside that closes it and the panel that takes its place), «Salir»
asking the server to stop and the menu reporting it, a server that answers again
clearing that report, and that nothing at all is asked for while the panel is
closed. The stub's own record of what arrived is asserted too: the panel's side of
the round-trip is the answer it draws, the server's side is the request that
landed — three settings writes and one `POST /api/shutdown` carrying a JSON body.

## Layout

| | |
|---|---|
| `manifest.json` | Plugin id, the bar-widget entry point, and the port setting |
| `Panel.qml` | The mark in the bar, the panel behind a left click and the menu behind a right one |
| `Service.qml` | The snapshot, the three writes and the queue that carries them, and the one stop |
| `Model.js` | No QML: what an answer means, which colour a number takes, which sentence a missing server is |
| `mando-symbolic.svg` | The tray's own artwork, shipped and drawn by `Helmet.qml` |
| `Helmet.qml` | The mark: the file, tinted only when the bar's foreground needs it |
| `mando_status.py` | One snapshot, one change or one stop, over loopback, with deadlines and ceilings |
| `i18n/` | `en.json` and `es.json` |
| `tools/stub_server.py` | A stand-in for Mando's API: one pad, none, too old, or unreadable |
| `tests/` | The helper's contract and the headless panel harness (`tests/qml/PopupCard.qml` stands in for the menu's popup window) |

## What is not verified here

The panel has been exercised headlessly (above) and rendered on a strip of bar
with `omarchy agent look plugin` — the mark from the shipped file, in the bar's
foreground, with no `WARN` or `ERROR` from the plugin. Its right click **has not
been clicked on a live bar**: the menu's rows and what they ask for are covered by
the harness, but the popup window's own anchoring, its outside-click grab and the
way it sits next to the panel were not seen by a person. Nothing checks it against
a real phone either.

The install path is covered where it can be without a second machine:
`crates/mando-app/tests/installer.rs` stubs `omarchy`, Omarchy's plugin
directory, `curl` and a release of its own, and asserts the link, the enable, the
`--no-tray` entry, a refused enable, the absence of Omarchy (and of any download
on such a machine), a release that does not carry the asset, and an asset whose
checksum does not match; `crates/mando-app/tests/uninstall.rs` asserts that the
link goes, the shell is asked to drop it, that the unpacked copy goes with its
contents while the layouts catalogue beside it survives, and that a symlink in the
copy's place is refused and never followed; and
`crates/mando-app/tests/release.rs` pins the asset's name across the workflow, the
packaging script, `SHA256SUMS` and `install.sh`, and checks that the tarball really
carries this folder. What no test can see is a real Omarchy bar picking the plugin
up after the rescan, or a real `workflow_dispatch` run publishing the asset.

# Mando panel for Omarchy

A Quickshell bar widget for [Omarchy](https://omarchy.org): the helmet in the
bar, and behind a left click, the pads Mando has connected — their number, their
colour, their name, sound and vibration, and the layout each one draws — plus the
two rows that open the web panel and the demo in a browser.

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

**This is a manual step for now.** Mando's installer writes four paths, and
`mando uninstall` removes exactly those; the plugin is not one of them yet, so
linking it is done by hand and nothing here depends on the installer:

```bash
ln -sfn "$PWD/packaging/omarchy-plugin/mando-panel" ~/.config/omarchy/plugins/mando-panel
omarchy-shell shell rescanPlugins
omarchy plugin enable mando.panel --before omarchy.clock
```

The link is what keeps the plugin in step with this checkout: saving a file under
the plugin's own folder reloads it on the bar. `omarchy plugin validate
packaging/omarchy-plugin/mando-panel` is the check the shell runs at load time, and
`omarchy plugin disable mando.panel` undoes the enable.

The plugin id is `mando.panel`. Omarchy reserves the `omarchy.` prefix for its own
plugins, so this one is namespaced under the product, and the folder is named
after the plugin rather than after the id — the catalogue reads the id out of
`manifest.json`.

## What it does

| | |
|---|---|
| Left click | Opens the panel |
| Right click | Opens Mando's web panel in the browser and closes the panel |
| Panel rows | One block per pad, then `Abrir el panel web` and `Abrir la demo` |
| Pad block | Its number in the pad's colour, its name, the layout it draws, a sound switch, a vibration switch and the layout selector |
| Keyboard | ↑/↓ walks the rows, →/← opens and leaves a layout page, Return activates, Escape closes |
| IPC | `omarchy-shell mando.panel toggle` (also `open`, `close`, `refresh`), run on every bar surface so a keybinding lands on the screen in front of you |

Each pad's number takes one of the eight tones the admin panel and the tray use,
in the same order, so the second phone is the same colour everywhere; a ninth pad
starts the cycle again. `tests/status_contract.py` keeps that copy equal to
`web/styles-input.css`.

## The helmet takes the bar's colour

The bar paints a `-symbolic` icon as a mask in its own `foreground`, which is why
the tray ships white and black pixel maps for the two kinds of bar. A bar widget
does not need to guess: it knows `bar.foreground`. So the mark is drawn, not
decoded — `Helmet.qml` is the three paths of `mando-symbolic.svg` (the same
drawing the tray publishes, generated from `web/logo.svg`) filled with
`bar.foreground`, the way Omarchy's own `TailscaleIcon.qml` and `DropboxIcon.qml`
draw theirs. A theme swap recolours it with no file to regenerate, and nothing
is rasterised at twenty pixels.

The mark is dimmed (`Qt.darker(foreground, 1.55)`, the shell's own way of saying
"nothing here") when there is nothing to control: no server answering, or no pad
connected.

## Where the numbers come from

The panel asks `mando_status.py` for one snapshot, and the helper asks Mando:

| Route | What it is for |
|---|---|
| `GET /api/clients` | The pads: `playerId`, `number`, `name`, `layout`, `soundEnabled`, `vibrationEnabled` |
| `GET /api/layouts` | The catalogue the selector offers |
| `GET /api/settings` | `defaultLayout`, only to caption the default in the selector |
| `POST /api/clients/{playerId}/settings` | The three changes: sound, vibration, layout — one field each, so a switch cannot clear a layout |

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
snapshot, a toggle there and back, a connection refused, a server too old to have
the routes, an answer that is not JSON, a name full of control characters and
markup, and that the pad palette and the helmet still match the files they were
copied from.

`tests/qml_logic.py` runs the real `Panel.qml` in an offscreen Quickshell against
four stub servers (one pad, no pads, an older server, an unreadable answer) and a
closed port, and fails on anything but `ALL OK`. It needs `quickshell` and
Omarchy's `shell/` directory (`OMARCHY_SHELL`, `/usr/share/omarchy/shell` by
default). What it proves, in the words of its checks: the pads and their rows, the
colour of the mark, a toggle that reaches the server and comes back, a stale
answer that cannot undo it, the layout page and the layout write, a pad that
leaves closing its own page, the four ways a server can be missing, a pad that
arrives while the panel is open, and that nothing at all is asked for while the
panel is closed. The stub's own record of what arrived is asserted too: the
panel's side of the round-trip is the answer it draws, the server's side is the
request that landed.

## Layout

| | |
|---|---|
| `manifest.json` | Plugin id, the bar-widget entry point, and the port setting |
| `Panel.qml` | The mark in the bar and the panel behind it |
| `Service.qml` | The snapshot, the three writes and the queue that carries them |
| `Model.js` | No QML: what an answer means, which colour a number takes, which sentence a missing server is |
| `Helmet.qml` | The helmet, drawn as paths in a colour the caller gives it |
| `mando_status.py` | One snapshot or one change, over loopback, with deadlines and ceilings |
| `i18n/` | `en.json` and `es.json` |
| `tools/stub_server.py` | A stand-in for Mando's API: one pad, none, too old, or unreadable |
| `tests/` | The helper's contract and the headless panel harness |

## What is not verified here

The panel has been exercised headlessly (above) and rendered once on a strip of
bar with `omarchy agent look plugin`, but it has not been clicked on a live
Omarchy bar next to a real phone, and it has not been through an install: nothing
in `install.sh` or `mando uninstall` knows about it, and it is not in any release
artifact.

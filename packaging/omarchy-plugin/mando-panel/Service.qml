import QtQuick
import Quickshell.Io
import "Model.js" as Model

// Mando's state as the panel draws it, and the three changes the panel can ask
// for.
//
// The data comes from `mando_status.py`, one process per snapshot, rather than
// from QML fetching the API itself. Three reasons, and the third is the one that
// decided it: the port is not stored anywhere the plug-in could read (it comes
// from `--port`, `MANDO_PORT` or the setting below, and `config.toml` has no
// field for it), so the address has to be resolved by something that understands
// those three; a `Process` carries a hard deadline the QML side cannot talk it
// out of; and the helper is tested with `python3` alone against a stub server, so
// every answer the panel must survive — a refusal, an absence, a server too old
// to have the route — is a case in a test rather than a story.
//
// Nothing here runs while the panel is closed. The timer that asks again lives in
// `Panel.qml` and runs only while it is open; this file only answers when asked.
Item {
  id: root

  // A third-party plugin has no OMARCHY_PATH-style root; resolve its own folder.
  readonly property string pluginDir: decodeURIComponent(String(Qt.resolvedUrl(".")).replace(/^file:\/\//, "")).replace(/\/$/, "")
  readonly property string helperPath: pluginDir + "/mando_status.py"

  // The port Mando serves on. The panel's setting decides; `MANDO_PORT` is what
  // Mando itself honours, and 7355 is the default neither of them named.
  property int port: 7355

  // The last snapshot. `reason` is empty while everything is fine, and one of
  // `unreachable`, `timeout`, `no-route`, `bad-answer`, `error`, `helper` when it
  // is not — see `Model.stateKey` for the sentence each becomes.
  property bool ok: false
  property string reason: ""
  property string detail: ""
  property string baseUrl: ""
  // The version the server answers on `/health`, which is what the menu names.
  property string version: ""
  property var pads: []
  property var layouts: []
  property string defaultLayout: ""
  // How many answers have arrived. The harness reads it to prove the panel is not
  // polling while it is closed.
  property int answers: 0
  // Translated by the panel, so a language switch re-renders it.
  property string flashKey: ""
  // A stop the user asked for and the server has not answered yet, and one it did.
  // Two flags, because «I asked» and «it is going» are different things to draw.
  property bool stopping: false
  property bool stopped: false

  readonly property bool loading: statusProcess.running
  readonly property bool writing: writeProcess.running || _queue.length > 0

  function command_for(arguments) {
    return ["python3", "-I", helperPath].concat(arguments)
  }

  // ---- Reading --------------------------------------------------------------

  // Snapshots are numbered as they start. One numbered at or below
  // `_settledAfter` began before the last write finished, so what it says about
  // anything editable is older than what the panel is already showing.
  property int _snapshotSeq: 0
  property int _inFlightSnapshot: 0
  property int _settledAfter: 0
  property bool _refreshAgain: false
  // Pads a write has touched since the last settled snapshot: their drawn values
  // are the requested ones until an answer that started after the write lands.
  property var _pendingPads: ({})

  function refresh() {
    if (pluginDir === "") return
    // A change can land while a snapshot is in flight; read again afterwards.
    if (statusProcess.running) { _refreshAgain = true; return }
    _inFlightSnapshot = ++_snapshotSeq
    statusProcess.command = command_for(["snapshot", "--port", String(port)])
    statusProcess.running = true
  }

  function apply(raw, snapshot) {
    answers++
    var parsed = Model.parseSnapshot(raw)
    if (!parsed.ok) {
      // A server that stopped answering leaves no pads behind: what the last
      // snapshot said is no longer true, and a panel showing it would be lying.
      console.log("mando-panel: no snapshot (" + parsed.reason + "): " + parsed.detail)
      ok = false
      reason = parsed.reason
      detail = parsed.detail
      if (pads.length > 0) pads = []
      return
    }
    ok = true
    reason = ""
    detail = ""
    // A server answered again, so whatever stop was reported has happened and this
    // is a new one: the menu says it is running rather than «se ha detenido».
    stopped = false
    if (parsed.baseUrl !== "") baseUrl = parsed.baseUrl
    version = parsed.version
    if (!Model.same(layouts, parsed.layouts)) layouts = parsed.layouts
    defaultLayout = parsed.defaultLayout

    var settled = !writing && snapshot > _settledAfter
    var next = []
    for (var i = 0; i < parsed.pads.length; i++) {
      var pad = parsed.pads[i]
      var previous = Model.padById(pads, pad.playerId)
      // Asked for but not yet confirmed: draw the request, not the old answer.
      if (!settled && previous && _pendingPads[pad.playerId] === true) {
        pad.soundEnabled = previous.soundEnabled
        pad.vibrationEnabled = previous.vibrationEnabled
        pad.layout = previous.layout
      }
      next.push(pad)
    }
    // Reassigning a list rebuilds every delegate drawn from it, so a snapshot
    // that says nothing new must leave it alone.
    if (!Model.same(pads, next)) pads = next
    if (settled) _pendingPads = ({})
  }

  // ---- Writing --------------------------------------------------------------

  // Commands run one at a time, in the order they were asked for. One asked for
  // while another runs waits its turn rather than being dropped — a second click
  // that vanished read as a control that did not respond — and a newer value for
  // the same setting replaces the one still waiting.
  property var _queue: []

  function change(playerId, patch, key) {
    _queue = _queue.filter(function (entry) { return entry.key !== key })
      .concat([{ playerId: playerId, patch: patch, key: key }])
    _next()
  }

  function _next() {
    if (writeProcess.running || _queue.length === 0) return
    var entry = _queue[0]
    _queue = _queue.slice(1)
    var arguments = ["set", "--port", String(port), "--player-id", String(entry.playerId)]
    if (entry.patch.soundEnabled !== undefined) arguments.push("--sound", entry.patch.soundEnabled ? "true" : "false")
    if (entry.patch.vibrationEnabled !== undefined) arguments.push("--vibration", entry.patch.vibrationEnabled ? "true" : "false")
    if (entry.patch.layout !== undefined) arguments.push("--layout", entry.patch.layout)
    writeProcess.command = command_for(arguments)
    writeProcess.running = true
  }

  function setSound(pad, on) {
    if (!pad || pad.soundEnabled === on) return
    pad.soundEnabled = on
    pending(pad)
    change(pad.playerId, { soundEnabled: on }, pad.playerId + ":sound")
  }

  function setVibration(pad, on) {
    if (!pad || pad.vibrationEnabled === on) return
    pad.vibrationEnabled = on
    pending(pad)
    change(pad.playerId, { vibrationEnabled: on }, pad.playerId + ":vibration")
  }

  function setLayout(pad, layout) {
    if (!pad || pad.layout === layout) return
    pad.layout = layout
    pending(pad)
    change(pad.playerId, { layout: layout }, pad.playerId + ":layout")
  }

  // Drawn at once, and held until an answer that started after the write lands.
  function pending(pad) {
    _pendingPads[pad.playerId] = true
    pads = pads.slice()
  }

  function flash(key) {
    flashKey = key
    flashTimer.restart()
  }

  // ---- Stopping ------------------------------------------------------------

  // Stops the server the way the tray's «Salir» did, through the one route that
  // accepts a stop from outside the process. Nothing here kills anything: the
  // request reaches the server's own graceful shutdown, which withdraws
  // `mando.local` instead of leaving a stale record on the network.
  function shutdown() {
    if (stopping || pluginDir === "") return
    stopping = true
    stopped = false
    shutdownProcess.command = command_for(["shutdown", "--port", String(port)])
    shutdownProcess.running = true
  }

  Timer {
    id: flashTimer
    interval: 4000
    onTriggered: root.flashKey = ""
  }

  Process {
    id: statusProcess
    stdout: StdioCollector {
      id: statusStdout
      waitForEnd: true
    }
    onExited: function (exitCode) {
      if (root.pluginDir === "") return
      // An empty answer is never a snapshot: the helper itself did not run (no
      // python3, or a copy that was removed). `apply` says so rather than leaving
      // the panel waiting for something that will not arrive.
      if (exitCode === 0 && String(statusStdout.text || "").trim() !== "") {
        root.apply(statusStdout.text, root._inFlightSnapshot)
      } else {
        root.apply("", 0)
      }
      if (root._refreshAgain) { root._refreshAgain = false; root.refresh() }
    }
  }

  Process {
    id: writeProcess
    stdout: StdioCollector {
      id: writeStdout
      waitForEnd: true
    }
    onExited: function (exitCode) {
      // Any snapshot already running began before this write landed.
      root._settledAfter = root._snapshotSeq
      var answer = Model.parseWrite(writeStdout.text)
      if (!answer.ok) {
        console.log("mando-panel: the change was not accepted (" + answer.reason + ")")
        root.flash(Model.flashKeyFor(answer.reason))
      }
      if (root._queue.length > 0) root._next()
      else root.refresh()
    }
  }

  // One process per stop, and only one at a time: a second click on «Salir» while
  // the first is in flight would ask a server that is already going down.
  Process {
    id: shutdownProcess
    stdout: StdioCollector {
      id: shutdownStdout
      waitForEnd: true
    }
    onExited: function (exitCode) {
      root.stopping = false
      var answer = Model.parseShutdown(shutdownStdout.text)
      if (exitCode !== 0 || !answer.ok) {
        console.log("mando-panel: the stop was not accepted (" + answer.reason + ")")
        root.flash(Model.stopFlashFor(answer.reason))
        return
      }
      root.stopped = true
      // Nothing is read after this: a server that is going down has no answer
      // worth drawing, and the next read (a panel opening, a fresh signature) is
      // what finds it gone.
    }
  }
}

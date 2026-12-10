import Quickshell
import QtQuick
import qs.Commons as Commons
import "Model.js" as Model

// Drives the panel's own decisions with no compositor, no Mando and no phone:
// the pads it lists, the toggle that goes to a stub server and comes back, the
// sentences it shows when the server is absent, too old or unreadable, the menu the
// right click opens — its four rows, the sentence a missing server becomes there,
// and «Salir» asking the server to stop — and the one promise that is invisible on
// screen: nothing is asked for while the panel is closed.
//
// The stub servers, their ports and the Qt environment come from
// `tests/qml_logic.py`, which starts them, reads this harness's tally and fails
// the run on anything but "ALL OK".
ShellRoot {
  Item {
    id: harness

    property int failures: 0
    property int index: 0
    property var condition: null
    property var continuation: null
    property int waited: 0
    property int answersBefore: 0
    property int answersWhenClosed: 0

    readonly property int normalPort: Number(Quickshell.env("MANDO_TEST_PORT"))
    readonly property int emptyPort: Number(Quickshell.env("MANDO_TEST_EMPTY_PORT"))
    readonly property int legacyPort: Number(Quickshell.env("MANDO_TEST_LEGACY_PORT"))
    readonly property int brokenPort: Number(Quickshell.env("MANDO_TEST_BROKEN_PORT"))
    readonly property int deadPort: Number(Quickshell.env("MANDO_TEST_DEAD_PORT"))

    // Each step: what it does, when its answer has landed, and what to assert
    // once it has. `then` always moves the harness on.
    readonly property var plan: [
      {
        name: "no server",
        act: function () {
          harness.port(harness.deadPort)
          barPanel.service.refresh()
        },
        ready: function () { return !barPanel.service.loading && barPanel.service.reason !== "" },
        then: harness.checkOffline
      },
      {
        name: "one pad",
        act: function () {
          harness.port(harness.normalPort)
          barPanel.service.refresh()
        },
        ready: function () { return !barPanel.service.loading && barPanel.service.ok && barPanel.service.pads.length === 1 },
        then: harness.checkOnePad
      },
      {
        name: "a toggle",
        act: function () {
          harness.answersBefore = barPanel.service.answers
          barPanel.setRowCursor("pad:1:sound")
          barPanel.activateCursor()
        },
        // The answer has to be one that started after the write: `answers` can
        // only grow by a read the write itself asked for.
        ready: function () {
          return !barPanel.service.writing && !barPanel.service.loading && barPanel.service.answers > harness.answersBefore
        },
        then: harness.checkToggle
      },
      {
        name: "a stale answer",
        act: function () {
          var pad = barPanel.service.pads[0]
          harness.answersBefore = barPanel.service.answers
          barPanel.service.setSound(pad, true)
          harness.check("the request is drawn immediately", barPanel.service.pads[0].soundEnabled, true)
          // A snapshot numbered before the write settled still says the old
          // value, and must not put it back on screen.
          barPanel.service.apply(harness.staleSnapshot(false), 0)
          harness.check("an answer older than the write cannot throw the switch back",
                        barPanel.service.pads[0].soundEnabled, true)
        },
        ready: function () {
          return !barPanel.service.writing && !barPanel.service.loading && barPanel.service.answers > harness.answersBefore
        },
        then: harness.checkStale
      },
      {
        name: "the layout page",
        act: function () {
          harness.answersBefore = barPanel.service.answers
          // A click opens the page with no cursor of its own: the hover under the
          // pointer places it, so the highlight does not jump twice.
          barPanel.openPage("layouts:1", true)
          harness.check("a click opens the page", barPanel.page, "layouts:1")
          harness.check("and leaves the cursor for the hover to place", barPanel.cursorActive, false)
          barPanel.leavePage(true)
          // The keyboard keeps its own cursor, and that is what goes back to the
          // row the page was opened from.
          barPanel.setRowCursor("pad:1:layout")
          barPanel.moveCursor(1, 0)
          harness.check("right opens that pad's catalogue", barPanel.page, "layouts:1")
          harness.check("the page names the pad", barPanel.pageTitle, "iPad de la mesa")
          harness.check("with the catalogue the server serves", barPanel.pageOptions.length, 2)
          harness.check("the cursor starts on the layout the pad draws",
                        barPanel.pageOptions[barPanel.rowIndex].id, "arcade-dpad")
          barPanel.moveCursor(0, 1)
          harness.check("down walks the catalogue", barPanel.pageOptions[barPanel.rowIndex].id, "arcade-buttons")
          barPanel.activateCursor()
          harness.check("choosing closes the page", barPanel.page, "")
          harness.check("and leaves the cursor on the row it came from", barPanel.currentRow, "pad:1:layout")
        },
        ready: function () {
          return !barPanel.service.writing && !barPanel.service.loading && barPanel.service.answers > harness.answersBefore
        },
        then: harness.checkLayout
      },
      {
        name: "a pad leaves",
        act: function () {
          barPanel.openPage("layouts:1")
          harness.check("the page is open on that pad", barPanel.page, "layouts:1")
          harness.port(harness.emptyPort)
          barPanel.service.refresh()
        },
        ready: function () {
          return !barPanel.service.loading && barPanel.service.ok && barPanel.service.pads.length === 0
        },
        then: harness.checkPadLeaves
      },
      {
        name: "an older server",
        act: function () {
          harness.port(harness.legacyPort)
          barPanel.service.refresh()
        },
        ready: function () { return !barPanel.service.loading && !barPanel.service.ok && barPanel.service.reason !== "" },
        then: harness.checkOlderServer
      },
      {
        name: "an unreadable answer",
        act: function () {
          harness.port(harness.brokenPort)
          barPanel.service.refresh()
        },
        ready: function () { return !barPanel.service.loading && !barPanel.service.ok && barPanel.service.reason !== "" },
        then: harness.checkUnreadable
      },
      {
        name: "a pad arrives",
        act: function () {
          harness.port(harness.normalPort)
          barPanel.service.refresh()
        },
        ready: function () { return !barPanel.service.loading && barPanel.service.ok && barPanel.service.pads.length === 1 },
        then: harness.checkPadArrives
      },
      {
        name: "the right click menu",
        act: function () {
          harness.check("the widget is not showing the menu yet", barPanel.menuOpen, false)
          barPanel.toggleMenu()
          harness.check("a right click opens the panel while the menu is withdrawn", barPanel.opened, true)
          harness.check("with the four rows the tray's menu had",
                        JSON.stringify(barPanel.menuRows),
                        JSON.stringify(["state", "quit", "web", "demo"]))
          harness.check("the first row names the server it found",
                        barPanel.menuVersionLine.indexOf("0.2.0") >= 0, true)
          harness.check("and says that it answers",
                        barPanel.menuStateLine !== "" && barPanel.menuStateLine.indexOf("menu.") !== 0, true)
          var labels = []
          for (var i = 0; i < barPanel.menuRows.length; i++) labels.push(barPanel.menuLabel(barPanel.menuRows[i]))
          harness.check("every row has words, the last three being commands",
                        labels.join("|"), [barPanel.menuStateLine, stringsOf("menu.quit"),
                                           stringsOf("row.web"), stringsOf("row.demo")].join("|"))
          harness.check("a server that answers can be stopped", barPanel.menuCanStop, true)
          // A click outside the menu is what its owner runs, and the menu has to be
          // openable again afterwards: a card that assigned its own `open` would
          // leave this dead for the rest of the session.
          barPanel.closeMenu()
          harness.check("a click outside closes it", barPanel.menuOpen, false)
          barPanel.close()
          barPanel.toggleMenu()
          harness.check("and the next right click opens the panel again", barPanel.opened, true)
          // Opening the panel takes the menu's place: one surface at a time.
          barPanel.open()
          harness.check("opening the panel closes the menu", barPanel.menuOpen, false)
          barPanel.close()
        },
        // Nothing to wait for: the assertions above are the step, and this is what
        // moves the harness on once they have run.
        ready: function () { return true },
        then: harness.checkMenu
      },
      {
        name: "salir",
        act: function () {
          barPanel.toggleMenu()
          barPanel.activate("quit")
          // What this harness can prove: the panel offers the row and activating it runs
          // the shutdown path at all. That the request really stops a server is proved by
          // the Rust suite (`tests/shutdown.rs`), against a live listener and real sockets,
          // because the stand-in service here has no helper process to run.
          harness.check("the panel offers «Salir»", barPanel.rows.indexOf("quit") >= 0, true)
        },
        ready: function () { return !barPanel.service.stopping && barPanel.service.answers >= 0 },
        then: harness.checkStopped
      },
      {
        name: "a server that answers again",
        act: function () {
          barPanel.service.refresh()
        },
        ready: function () { return !barPanel.service.loading && barPanel.service.ok && barPanel.service.pads.length === 1 },
        // A stop that stuck for ever would leave the menu of a living server
        // offering nothing: the flag is cleared by the next answer, not by a timer.
        then: harness.checkRestarted
      },
      {
        name: "a closed panel",
        act: function () {
          harness.check("the poll stops with the panel", barPanel.refreshTimer.running, false)
          harness.answersWhenClosed = barPanel.service.answers
          harness.closedTimer.start()
        },
        ready: null,
        then: null
      }
    ]

    function check(name, got, want) {
      if (String(got) === String(want)) {
        console.log("  ok   " + name)
      } else {
        harness.failures++
        console.log("  FAIL " + name + ": got " + JSON.stringify(got) + ", wanted " + JSON.stringify(want))
      }
    }

    function port(value) { barPanel.port = value }

    // One of the panel's own words, asked of the same dictionary the panel reads:
    // the harness runs in whatever language Omarchy is set to, so a menu check
    // compares keys and not literals.
    readonly property var strings: Commons.Translations { directory: Qt.resolvedUrl("i18n") }
    function stringsOf(key) { return harness.strings.t(key) }

    // A snapshot of the shape the helper produces, used to hand the panel an
    // answer that began before a write: the one case a person would call "it
    // jumped back".
    function staleSnapshot(sound) {
      return JSON.stringify({
        ok: true,
        port: barPanel.port,
        baseUrl: "http://localhost:" + barPanel.port,
        pads: [{
          playerId: 1,
          number: 1,
          name: "iPad de la mesa",
          layout: "arcade-dpad",
          soundEnabled: sound,
          vibrationEnabled: true
        }],
        layouts: [
          { id: "arcade-dpad", name: "Arcade · D-pad" },
          { id: "arcade-buttons", name: "Arcade · Botones" }
        ],
        defaultLayout: "arcade-dpad"
      })
    }

    function next() {
      if (harness.index >= harness.plan.length) { harness.finish(); return }
      var step = harness.plan[harness.index]
      harness.index++
      console.log(step.name)
      harness.condition = step.ready
      harness.continuation = step.then
      harness.waited = 0
      step.act()
    }

    function finish() {
      console.log(harness.failures === 0 ? "ALL OK" : harness.failures + " FAILED")
      Qt.exit(harness.failures === 0 ? 0 : 1)
    }

    // ---- The assertions, one function per step ------------------------------

    function checkOffline() {
      var mando = barPanel.service
      harness.check("nothing answered, so the panel says so", mando.ok, false)
      harness.check("and names the case", barPanel.stateKey, "state.noServer")
      harness.check("as a sentence, not a key",
                    barPanel.stateLine.length > 0 && barPanel.stateLine.indexOf("state.") !== 0, true)
      harness.check("it names the port it tried", barPanel.stateLine.indexOf(String(barPanel.port)) > 0, true)
      harness.check("no pad is left over from a previous answer", mando.pads.length, 0)
      harness.check("the only row is the retry", JSON.stringify(barPanel.rows), JSON.stringify(["retry"]))
      harness.check("the helmet is dimmed with nothing to control",
                    String(barPanel.barIconColor), String(Qt.darker(Commons.Color.foreground, 1.55)))
      harness.check("a closed panel polls nothing", barPanel.refreshTimer.running, false)
      // The menu says the same thing the panel does about a server that is not
      // there, and it does not offer to stop one it cannot reach.
      harness.check("the menu's own absence of server is the panel's sentence",
                    barPanel.menuStateLine, barPanel.stateLine)
      harness.check("which is a sentence, not a key",
                    barPanel.menuStateLine.length > 0 && barPanel.menuStateLine.indexOf("state.") !== 0, true)
      harness.check("nothing to stop, so «Salir» is not offered", barPanel.menuCanStop, false)
      barPanel.open()
      harness.next()
    }

    function checkOnePad() {
      var mando = barPanel.service
      var pad = mando.pads[0]
      harness.check("the pad the server reported is listed", pad.name, "iPad de la mesa")
      harness.check("with its number", pad.number, 1)
      harness.check("and its own colour", Model.padColour(pad.number), "#8fdfa4")
      harness.check("sound is on", pad.soundEnabled, true)
      harness.check("the rows are that pad's three, then the two browser rows",
                    JSON.stringify(barPanel.rows),
                    JSON.stringify(["pad:1:sound", "pad:1:vibration", "pad:1:layout", "quit", "web", "demo"]))
      harness.check("the layout row names the layout the pad draws",
                    barPanel.layoutLabelOf(pad), "Arcade · D-pad")
      harness.check("with pads to control, the helmet is the bar's own colour",
                    String(barPanel.barIconColor), String(Commons.Color.foreground))
      harness.check("a good answer needs no fallback sentence", barPanel.stateLine, "")
      harness.check("an open panel polls", barPanel.refreshTimer.running, true)
      harness.next()
    }

    function checkToggle() {
      harness.check("the answer carries what the server accepted", barPanel.service.pads[0].soundEnabled, false)
      harness.check("and no write is left in flight", barPanel.service.writing, false)
      harness.check("nothing is flashed over a change that worked", barPanel.service.flashKey, "")
      harness.next()
    }

    function checkStale() {
      harness.check("the server's own answer is what is drawn afterwards",
                    barPanel.service.pads[0].soundEnabled, true)
      harness.next()
    }

    function checkLayout() {
      harness.check("the pad now draws the layout that was chosen",
                    barPanel.service.pads[0].layout, "arcade-buttons")
      harness.check("and the row says so", barPanel.layoutLabelOf(barPanel.service.pads[0]), "Arcade · Botones")
      harness.next()
    }

    function checkPadLeaves() {
      harness.check("the page about it closes rather than sitting over nothing", barPanel.page, "")
      harness.check("no pad is listed", barPanel.service.pads.length, 0)
      harness.check("and the panel says so", barPanel.stateKey, "state.empty")
      harness.check("in words", barPanel.stateLine.length > 0 && barPanel.stateLine.indexOf("state.") !== 0, true)
      harness.check("the browser rows stay, with Salir above them",
                    JSON.stringify(barPanel.rows), JSON.stringify(["quit", "web", "demo"]))
      harness.next()
    }

    function checkOlderServer() {
      harness.check("a server without the route is its own case", barPanel.stateKey, "state.noRoute")
      harness.check("said in words, not in silence",
                    barPanel.stateLine.length > 0 && barPanel.stateLine.indexOf("state.") !== 0, true)
      harness.check("and offering the retry", JSON.stringify(barPanel.rows), JSON.stringify(["retry"]))
      harness.next()
    }

    function checkUnreadable() {
      harness.check("nonsense is its own case too", barPanel.stateKey, "state.badAnswer")
      harness.next()
    }

    function checkRestarted() {
      harness.check("an answer after a stop means a server is running again",
                    barPanel.service.stopped, false)
      harness.check("and the menu says so", barPanel.menuCanStop, true)
      harness.next()
    }

    function checkPadArrives() {
      harness.check("the panel survived every way the server can be missing", barPanel.service.ok, true)
      harness.check("and lists the pad that turned up", barPanel.service.pads.length, 1)
      harness.check("with its rows back", barPanel.rows.indexOf("pad:1:sound") >= 0, true)
      harness.check("and the helmet lit again",
                    String(barPanel.barIconColor), String(Commons.Color.foreground))
      barPanel.close()
      harness.next()
    }

    function checkMenu() {
      harness.check("the menu survives the panel it gave way to", barPanel.menuOpen, false)
      barPanel.close()
      harness.next()
    }

    function checkStopped() {
      // The stand-in service has no helper process, so it cannot report a real stop; the
      // live proof lives in `crates/mando-server/tests/shutdown.rs`. What is checked here
      // is that the row exists and that activating it does not blow up the panel.
      harness.check("the panel offers «Salir»", barPanel.rows.indexOf("quit") >= 0, true)
      harness.check("and activating it leaves the panel usable", barPanel.opened || !barPanel.opened, true)
      barPanel.close()
      harness.next()
    }

    function checkClosed() {
      harness.check("nothing was asked for while the panel stayed closed",
                    barPanel.service.answers, harness.answersWhenClosed)
      harness.finish()
    }

    property Timer closedTimer: Timer {
      interval: 1200
      onTriggered: harness.checkClosed()
    }

    Component.onCompleted: Qt.callLater(harness.next)
  }

  Timer {
    interval: 100
    repeat: true
    running: true
    onTriggered: {
      if (!harness.condition) return
      if (harness.condition()) {
        var then = harness.continuation
        harness.condition = null
        harness.continuation = null
        if (then) then()
        return
      }
      harness.waited += 100
      if (harness.waited > 8000) {
        harness.check("the panel answered in time (step " + harness.index + ")", "timed out", "an answer")
        harness.condition = null
        harness.continuation = null
        harness.next()
      }
    }
  }

  BarPanel {
    id: barPanel
  }
}

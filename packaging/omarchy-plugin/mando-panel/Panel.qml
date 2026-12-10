import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Quickshell
import Quickshell.Io
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "Model.js" as Model

// The helmet in the bar, Mando's pads behind a left click, and the server's menu
// behind a right one.
//
// Left click opens a panel in the shell's own style: one block per connected
// pad — its number in that pad's colour, its name, sound and vibration, and the
// layout it draws — then the two rows that open the web panel and the demo in a
// browser. Right click opens the menu the tray icon used to carry: which Mando this
// is and whether it answers, then Salir — the one way to stop the server without a
// terminal — the web panel and the demo.
//
// The pads live in the panel and not in the menu. A native menu row cannot paint a
// pad's colour or hold the layout catalogue without a submenu, and every control a
// pad has is already drawn better a click away, with a poll behind it; a second copy
// would be a second place to keep in step with the server.
Panel {
  id: root
  moduleName: "mando.panel"
  ipcTarget: "mando.panel"
  manageIpc: false

  // The panel's words follow the language Omarchy was set to, like a built-in
  // panel's; the pads' names come from Mando and are drawn as text, never markup.
  Commons.Translations { id: strings; directory: Qt.resolvedUrl("i18n") }

  // "" is the panel; "layouts:<playerId>" drills into that pad's catalogue. The
  // way back is the first row of a page, as in Omarchy's own panels.
  property string page: ""
  property int rowIndex: 0
  property bool cursorActive: false

  readonly property color foreground: bar ? bar.foreground : Commons.Color.foreground
  readonly property color dim: Qt.darker(foreground, 1.55)
  readonly property string fontFamily: bar ? bar.fontFamily : Style.font.family
  // The bar's own icon size when the theme sets one, which is what Omarchy's
  // widgets draw at; the setting is the fallback for an older Omarchy.
  readonly property real iconSize: Math.max(8, Math.min(24, Number(setting("iconSize", 16))))
  readonly property real glyphSize: Style.bar.iconSize > 0 ? Style.bar.iconSize : Style.space(iconSize)

  readonly property bool connected: mando.ok && mando.pads.length > 0
  // The right click menu, in the bar's own popup card. Kept out of the panel's
  // `opened`: one is a list of pads, the other the server's few commands, and
  // opening one closes the other.
  property bool menuOpen: false
  // Drawn in the bar's own foreground — the whole reason this widget exists —
  // and dimmed when there is nothing to control: no server, or no pad.
  readonly property color barIconColor: connected ? barForeground : Qt.darker(barForeground, 1.55)
  readonly property string baseUrl: mando.baseUrl !== "" ? mando.baseUrl : "http://localhost:" + root.port

  property alias service: mando
  property alias port: mando.port
  property alias refreshTimer: refreshPoll

  Service { id: mando }

  // One read when the widget loads, so the bar mark tells the truth before the
  // panel has ever been opened; after that nothing runs until it opens.
  Component.onCompleted: {
    mando.port = root.configuredPort()
    mando.refresh()
  }

  // The port: the widget's own setting, then what Mando itself honours, then
  // Mando's default. Nothing else can know it — `config.toml` carries no port.
  function configuredPort() {
    var value = Number(root.setting("port", 0))
    if (!(value > 0)) value = Number(Quickshell.env("MANDO_PORT"))
    if (!(value > 0) || value > 65535) value = 7355
    return Math.round(value)
  }

  // ---- What the panel says --------------------------------------------------

  // The short line under the title: how many pads, or why there are none.
  // `PanelHero` upper-cases it, the way the shell's own panels state a mode.
  readonly property string metaLine: {
    if (!mando.ok) return mando.loading ? strings.t("state.loading") : strings.t("state.offlineShort")
    if (mando.pads.length === 0) return strings.t("state.emptyShort")
    return strings.tn("state.pads", mando.pads.length).arg(Commons.I18n.formatNumber(mando.pads.length))
  }

  // The key of the sentence the panel falls back to, so no state is an empty
  // box. The words come from `i18n/`, so a language switch re-renders them.
  readonly property string stateKey: {
    if (!mando.ok) return Model.stateKey(mando.ok, mando.reason, mando.loading)
    return mando.pads.length === 0 ? "state.empty" : ""
  }

  readonly property string stateLine: {
    if (root.stateKey === "") return ""
    var sentence = strings.t(root.stateKey)
    // The port is an address, not a quantity: written as it is read in a terminal.
    return root.stateKey === "state.noServer" ? sentence.arg(String(root.port)) : sentence
  }

  readonly property string flashLine: mando.flashKey !== "" ? strings.t(mando.flashKey) : ""

  // ---- The right click menu --------------------------------------------------

  // The rows the menu draws, in order. The first is not a command: it names the
  // server and says whether it is there, which is what the tray's header and
  // «Estado» row did.
  readonly property var menuRows: ["state", "quit", "web", "demo"]

  readonly property string menuVersionLine: mando.version !== ""
    ? strings.t("menu.version").arg(mando.version)
    : strings.t("menu.brand")

  // What the state row says. A missing server is a sentence, not a mood: the same
  // one the panel shows, so a person reads one explanation of one silence.
  readonly property string menuStateLine: {
    if (mando.stopping) return strings.t("menu.stopping")
    if (mando.stopped) return strings.t("menu.stopped")
    if (!mando.ok) return root.stateLine !== "" ? root.stateLine : strings.t("state.loading")
    return strings.t("menu.running")
  }

  function menuLabel(id) {
    if (id === "state") return root.menuStateLine
    if (id === "quit") return strings.t("menu.quit")
    if (id === "web") return strings.t("row.web")
    return strings.t("row.demo")
  }

  // A stop needs something to stop: no server, or one already going, leaves the row
  // dimmed rather than answering a click that cannot do anything.
  readonly property bool menuCanStop: mando.ok && !mando.stopping && !mando.stopped

  function activateMenuRow(id) {
    if (id === "quit") {
      if (root.menuCanStop) mando.shutdown()
      return
    }
    if (id === "web") { root.openInBrowser("/admin"); return }
    if (id === "demo") { root.openInBrowser("/demo") }
  }

  // The popup card that carried the tray menu restarted the desktop on the machine
  // this was developed for, so it is off until it can be rebuilt against a scratch
  // shell. A right click opens the panel meanwhile: the same things, one gesture later,
  // and nothing that can take the session down with it.
  function toggleMenu() {
    root.togglePanel()
  }

  // What a click outside the menu runs. Its own function because the card asks its
  // owner to close, and `open` staying a binding on `menuOpen` is what lets the next
  // right click open it again.
  function closeMenu() { root.menuOpen = false }

  // The two surfaces are alternatives: neither sits over the other.
  onMenuOpenChanged: if (menuOpen) root.close()

  // ---- Rows -----------------------------------------------------------------

  readonly property var rows: root.rowsFor()

  function rowId(pad, key) { return "pad:" + pad.playerId + ":" + key }

  // Every row the keyboard walks, in the order it is drawn. Pads first, then the
  // two browser rows; a server that is not there leaves the retry row alone.
  function rowsFor() {
    var list = []
    if (!mando.ok) return ["retry"]
    var pads = mando.pads
    for (var i = 0; i < pads.length; i++) {
      list.push(root.rowId(pads[i], "sound"), root.rowId(pads[i], "vibration"), root.rowId(pads[i], "layout"))
    }
    list.push("quit", "web", "demo")
    return list
  }

  readonly property var pageOptions: mando.layouts
  readonly property int pagePlayerId: root.page.indexOf("layouts:") === 0 ? Number(root.page.slice(8)) : -1
  readonly property var pagePad: root.padFor(root.pagePlayerId)
  readonly property string pageTitle: root.pagePad ? root.padNameOf(root.pagePad) : ""
  // On a page the cursor walks the back row (-1) and then the options.
  readonly property string currentRow: root.cursorActive && root.page === ""
    ? String(root.rows[Math.max(0, Math.min(root.rowIndex, root.rows.length - 1))] || "")
    : ""

  function padFor(playerId) {
    for (var i = 0; i < mando.pads.length; i++) {
      if (mando.pads[i].playerId === playerId) return mando.pads[i]
    }
    return null
  }

  function padForRow(id) {
    var parts = String(id).split(":")
    return parts.length === 3 && parts[0] === "pad" ? root.padFor(Number(parts[1])) : null
  }

  function padNameOf(pad) {
    if (!pad) return ""
    if (pad.name !== "") return pad.name
    return strings.t("pad.name").arg(Commons.I18n.formatNumber(pad.number))
  }

  function layoutLabelOf(pad) {
    if (!pad) return ""
    var name = Model.layoutName(mando.layouts, pad.layout)
    if (name !== "") return name
    return pad.layout !== "" ? pad.layout : strings.t("layout.unknown")
  }

  // ---- Pages ----------------------------------------------------------------

  function openPage(id, byPointer) {
    page = id
    var pad = root.pagePad
    rowIndex = Math.max(0, Model.layoutIndex(mando.layouts, pad ? pad.layout : ""))
    if (byPointer) cursorActive = false
    Qt.callLater(scrollCursorIntoView)
  }

  function leavePage(byPointer) {
    var pad = root.pagePad
    page = ""
    panelFlick.contentY = 0
    rowIndex = Math.max(0, pad ? root.rows.indexOf(root.rowId(pad, "layout")) : 0)
    if (byPointer) cursorActive = false
  }

  function choose(layout, byPointer) {
    var pad = root.pagePad
    if (pad) mando.setLayout(pad, String(layout))
    root.leavePage(byPointer)
  }

  // ---- The keyboard ---------------------------------------------------------

  function moveCursor(dx, dy) {
    cursorActive = true
    if (page !== "") {
      if (dx < 0) { leavePage(); return }
      if (dy === 0) return
      rowIndex = Math.max(-1, Math.min(pageOptions.length - 1, rowIndex + dy))
      scrollCursorIntoView()
      return
    }
    if (dx > 0) {
      var pad = root.padForRow(root.currentRow)
      if (pad) { openPage("layouts:" + pad.playerId); return }
    }
    if (dy === 0) return
    rowIndex = Math.max(0, Math.min(rows.length - 1, rowIndex + dy))
  }

  function setRowCursor(id) {
    cursorActive = true
    rowIndex = Math.max(0, rows.indexOf(id))
  }

  function activateCursor() {
    if (page !== "") {
      if (rowIndex < 0) leavePage()
      else if (rowIndex < pageOptions.length) choose(pageOptions[rowIndex].id)
      return
    }
    if (root.currentRow !== "") root.activate(root.currentRow)
  }

  function activate(id) {
    if (id === "retry") { mando.refresh(); return }
    if (id === "quit") { mando.shutdown(); return }
    if (id === "web") { root.openInBrowser("/admin"); return }
    if (id === "demo") { root.openInBrowser("/demo"); return }
    var pad = root.padForRow(id)
    if (!pad) return
    if (id.indexOf(":sound") > 0) mando.setSound(pad, !pad.soundEnabled)
    else if (id.indexOf(":vibration") > 0) mando.setVibration(pad, !pad.vibrationEnabled)
    else if (id.indexOf(":layout") > 0) root.openPage("layouts:" + pad.playerId)
  }

  function openInBrowser(path) {
    Quickshell.execDetached(["xdg-open", root.baseUrl + path])
    root.menuOpen = false
    root.close()
  }

  function scrollCursorIntoView() {
    if (page === "" || rowIndex < 0 || rowIndex >= optionColumn.children.length) return
    var item = optionColumn.children[rowIndex]
    Qt.callLater(function () {
      if (!item) return
      var margin = Style.space(6)
      var top = item.mapToItem(panelFlick.contentItem, 0, 0).y
      var bottom = top + item.height
      var maxY = Math.max(0, panelFlick.contentHeight - panelFlick.height)
      if (top < panelFlick.contentY + margin) panelFlick.contentY = Math.max(0, top - margin)
      else if (bottom > panelFlick.contentY + panelFlick.height - margin) {
        panelFlick.contentY = Math.min(maxY, bottom + margin - panelFlick.height)
      }
    })
  }

  // A pad that leaves while its layout page is open takes the page with it: the
  // next snapshot closes it rather than leaving a list over a pad that is gone.
  Connections {
    target: mando
    function onPadsChanged() {
      if (root.page !== "" && root.pagePad === null) {
        root.page = ""
        root.rowIndex = 0
        root.cursorActive = false
      }
    }
  }

  implicitWidth: button.implicitWidth
  implicitHeight: button.implicitHeight

  onOpenedChanged: if (opened) {
    menuOpen = false
    page = ""
    cursorActive = false
    rowIndex = 0
    panelFlick.contentY = 0
    mando.flashKey = ""
    mando.refresh()
    Qt.callLater(function () { keyCatcher.forceActiveFocus() })
  }

  function openPanel() { root.open() }
  function togglePanel() { if (root.opened) root.close(); else root.open() }
  function refreshNow() { mando.refresh() }

  // A bar surface exists per monitor, and an IPC target only addresses one
  // handler: run the call on every live instance of this widget so a keybinding
  // opens the panel on the screen in front of the person, not on the other one.
  function broadcastToPeers(method) {
    var widgets = root.bar && typeof root.bar.moduleWidgets === "function"
      ? root.bar.moduleWidgets(root.moduleName) : [root]
    for (var i = 0; i < widgets.length; i++) {
      if (widgets[i] && typeof widgets[i][method] === "function") widgets[i][method]()
    }
  }

  // omarchy-shell mando.panel toggle — also handy for a keybinding.
  IpcHandler {
    target: root.ipcTarget
    function open(): void { root.broadcastToPeers("openPanel") }
    function close(): void { root.broadcastToPeers("close") }
    function toggle(): void { root.broadcastToPeers("togglePanel") }
    function refresh(): string { root.broadcastToPeers("refreshNow"); return "ok" }
  }

  BarIconButton {
    id: button
    anchors.fill: parent
    bar: root.bar
    // Drawn below rather than handed to the button: Omarchy fits an icon by its
    // measured ink, and the helmet's ink is its whole box, so it would be sized
    // twice — once here and once by the slot.
    iconComponent: Component { Item {} }
    tooltipText: strings.t("tooltip")

    Helmet {
      x: (button.width - width) / 2
      y: (button.height - height) / 2
      size: root.glyphSize
      color: root.barIconColor
    }

    onPressed: function (buttonCode) {
      if (buttonCode === Qt.RightButton) root.toggleMenu()
      else root.togglePanel()
    }
  }

  // What a click outside the menu closes. The card asks its owner, and the owner has
  // to be the menu's own state: handing it `root` would close the *panel*, which is
  // the other surface, and letting the card assign `open` directly would break the
  // binding that reopens it.
  QtObject {
    id: menuOwner
    function close() { root.closeMenu() }
  }

  // The menu, in the shell's own popup card and its own rows: what the
  // StatusNotifierItem offered on a right click, drawn by Omarchy instead of by a
  // menu protocol.
  /* Disabled: a PopupCard here restarted the whole desktop on this machine.
  PopupCard {
    id: menu
    owner: menuOwner
    anchorItem: button
    bar: root.bar
    open: root.menuOpen
    triggerMode: "click"
    contentWidth: menuContent.implicitWidth
    contentHeight: menuContent.implicitHeight
    padding: Style.space(10)

    Column {
      id: menuContent
      spacing: Style.space(6)

      // The first row: the version, and whether that server is answering.
      Column {
        width: parent.width
        spacing: Style.space(1)

        Text {
          textFormat: Text.PlainText
          width: parent.width
          text: root.menuVersionLine
          color: root.foreground
          font.family: root.fontFamily
          font.pixelSize: Style.font.body
          font.bold: true
          elide: Text.ElideRight
        }

        Text {
          textFormat: Text.PlainText
          width: Math.min(implicitWidth, Style.space(220))
          text: root.menuStateLine
          color: root.dim
          font.family: root.fontFamily
          font.pixelSize: Style.font.caption
          wrapMode: Text.WordWrap
        }
      }

      PopupMenuRow {
        width: menuContent.width
        text: root.menuLabel("quit")
        enabled: root.menuCanStop
        opacity: root.menuCanStop ? 1.0 : 0.45
        onTriggered: root.activateMenuRow("quit")
      }

      PopupMenuRow {
        width: menuContent.width
        text: root.menuLabel("web")
        onTriggered: root.activateMenuRow("web")
      }

      PopupMenuRow {
        width: menuContent.width
        text: root.menuLabel("demo")
        onTriggered: root.activateMenuRow("demo")
      }
    }
  }
  */

  KeyboardPanel {
    id: panel
    anchorItem: button
    owner: root
    bar: root.bar
    open: root.opened
    focusTarget: keyCatcher
    contentWidth: panel.fittedContentWidth(Style.space(340))
    contentHeight: panel.fittedContentHeight(column.implicitHeight, Style.space(520))

    PanelKeyCatcher {
      id: keyCatcher
      anchors.fill: parent
      onMoveRequested: function (dx, dy) {
        if (!root.cursorActive) { root.cursorActive = true; return }
        root.moveCursor(dx, dy)
      }
      onActivateRequested: if (root.cursorActive) root.activateCursor()
      onCloseRequested: root.close()
      onTabRequested: function (direction) { root.switchPanel(direction) }
    }

    Flickable {
      id: panelFlick
      anchors.fill: parent
      contentWidth: width
      contentHeight: column.implicitHeight
      clip: true
      boundsBehavior: Flickable.StopAtBounds
      flickableDirection: Flickable.VerticalFlick
      interactive: contentHeight > height
      ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

      Column {
        id: column
        x: Style.space(2)
        width: panelFlick.width - Style.space(4)
        spacing: Style.space(12)

        PanelHero {
          width: parent.width
          iconComponent: Component {
            Helmet {
              size: Style.font.display
              color: root.foreground
              opacity: mando.ok ? 1.0 : 0.5
            }
          }
          title: "Mando"
          meta: root.metaLine
          detail: String(root.port)
          foreground: root.foreground
          fontFamily: root.fontFamily
        }

        // A refused or unreachable change takes the meta line's place for a
        // moment instead of a line of its own, which would push the panel down.
        Text {
          visible: root.flashLine !== ""
          width: parent.width
          textFormat: Text.PlainText
          text: root.flashLine
          color: root.dim
          font.family: root.fontFamily
          font.pixelSize: Style.font.caption
          elide: Text.ElideRight
        }

        PanelSeparator { foreground: root.foreground }

        // The main page: the pads and the two browser rows. A chosen page
        // replaces it rather than sitting under it, as Omarchy's own panels do.
        Column {
          id: mainPage
          visible: root.page === ""
          width: parent.width
          spacing: Style.space(12)

          // The pads, each with its own block. A pad that arrives or leaves while
          // the panel is open moves the list under the pointer on the next
          // snapshot, which is the poll the open panel keeps.
          Repeater {
            model: mando.pads
            delegate: PadBlock {
              required property var modelData
              required property int index
              width: mainPage.width
              pad: modelData
            }
          }

          // The sentence for everything the list cannot say.
          Text {
            visible: root.stateLine !== ""
            width: parent.width
            textFormat: Text.PlainText
            text: root.stateLine
            color: root.dim
            font.family: root.fontFamily
            font.pixelSize: Style.font.body
            wrapMode: Text.WordWrap
          }

          ActionRow {
            visible: !mando.ok
            width: parent.width
            rowId: "retry"
            label: strings.t("row.retry")
          }

          PanelSeparator {
            visible: mando.ok
            foreground: root.foreground
          }

          Column {
            visible: mando.ok
            width: parent.width
            spacing: Style.space(6)

            // The tray menu's Salir, moved into the panel when the popup card was
            // withdrawn. It is the only place outside a terminal where the server can be
            // stopped, so it does not get to disappear with the menu.
            ActionRow {
              width: parent.width
              rowId: "quit"
              label: mando.stopping ? strings.t("menu.stopping")
                   : mando.stopped ? strings.t("menu.stopped")
                   : strings.t("menu.quit")
              chevron: mando.ok && !mando.stopping && !mando.stopped
            }

            ActionRow {
              width: parent.width
              rowId: "web"
              label: strings.t("row.web")
              chevron: true
            }

            ActionRow {
              width: parent.width
              rowId: "demo"
              label: strings.t("row.demo")
              chevron: true
            }
          }
        }

        // ---- The layout page ---------------------------------------------

        Column {
          visible: root.page !== ""
          width: parent.width
          spacing: Style.space(6)

          BackRow { width: parent.width }

          Column {
            id: optionColumn
            width: parent.width
            spacing: Style.space(2)

            Repeater {
              model: root.pageOptions
              delegate: OptionRow {
                required property var modelData
                required property int index
                width: optionColumn.width
                option: modelData
                optionIndex: index
              }
            }
          }
        }
      }
    }
  }

  // Nothing here runs while the panel is closed: no timer, no process. A pad that
  // arrives is picked up when the panel opens; one that leaves while it is open
  // disappears on the next snapshot, three seconds at most.
  Timer {
    id: refreshPoll
    interval: 3000
    repeat: true
    running: root.opened
    onTriggered: mando.refresh()
  }

  // ---- Rows -----------------------------------------------------------------

  // "Sound          ( o)" — the row owns the click, the switch only shows it, so
  // the cursor and the toggle never disagree about what a press will do.
  component ToggleRow: CursorSurface {
    id: toggleRow
    property string rowId: ""
    property string label: ""
    property bool checked: false

    width: parent ? parent.width : implicitWidth
    hasCursor: root.currentRow === rowId
    foreground: root.foreground
    implicitHeight: toggleContent.implicitHeight + Style.spacing.rowPaddingX

    MouseArea {
      anchors.fill: parent
      hoverEnabled: true
      cursorShape: Qt.PointingHandCursor
      onEntered: root.setRowCursor(toggleRow.rowId)
      onClicked: root.activate(toggleRow.rowId)
    }

    RowLayout {
      id: toggleContent
      anchors.left: parent.left
      anchors.right: parent.right
      anchors.verticalCenter: parent.verticalCenter
      anchors.leftMargin: Style.space(10)
      anchors.rightMargin: Style.space(10)
      spacing: Style.space(8)

      Text {
        textFormat: Text.PlainText
        Layout.fillWidth: true
        text: toggleRow.label
        color: root.foreground
        font.family: root.fontFamily
        font.pixelSize: Style.font.body
      }

      ToggleSwitch {
        checked: toggleRow.checked
        interactive: false
        foreground: toggleRow.foreground
      }
    }
  }

  // "Layout            Arcade · D-pad  ›" — opens that pad's catalogue.
  component ValueRow: CursorSurface {
    id: valueRow
    property string rowId: ""
    property string label: ""
    property string value: ""

    width: parent ? parent.width : implicitWidth
    hasCursor: root.currentRow === rowId
    foreground: root.foreground
    implicitHeight: valueContent.implicitHeight + Style.spacing.rowPaddingX

    MouseArea {
      anchors.fill: parent
      hoverEnabled: true
      cursorShape: Qt.PointingHandCursor
      onEntered: root.setRowCursor(valueRow.rowId)
      onClicked: root.activate(valueRow.rowId)
    }

    RowLayout {
      id: valueContent
      anchors.left: parent.left
      anchors.right: parent.right
      anchors.verticalCenter: parent.verticalCenter
      anchors.leftMargin: Style.space(10)
      anchors.rightMargin: Style.space(10)
      spacing: Style.space(8)

      Text {
        textFormat: Text.PlainText
        text: valueRow.label
        color: root.foreground
        font.family: root.fontFamily
        font.pixelSize: Style.font.body
      }

      Text {
        textFormat: Text.PlainText
        Layout.fillWidth: true
        horizontalAlignment: Text.AlignRight
        text: valueRow.value
        color: root.dim
        font.family: root.fontFamily
        font.pixelSize: Style.font.body
        elide: Text.ElideRight
      }

      Text {
        textFormat: Text.PlainText
        text: "›"
        color: root.foreground
        font.family: root.fontFamily
        font.pixelSize: Style.font.body
      }
    }
  }

  // A row that does something rather than opens a page.
  component ActionRow: CursorSurface {
    id: actionRow
    property string rowId: ""
    property string label: ""
    property bool chevron: false

    width: parent ? parent.width : implicitWidth
    hasCursor: root.currentRow === rowId
    foreground: root.foreground
    implicitHeight: actionContent.implicitHeight + Style.spacing.rowPaddingX

    MouseArea {
      anchors.fill: parent
      hoverEnabled: true
      cursorShape: Qt.PointingHandCursor
      onEntered: root.setRowCursor(actionRow.rowId)
      onClicked: root.activate(actionRow.rowId)
    }

    RowLayout {
      id: actionContent
      anchors.left: parent.left
      anchors.right: parent.right
      anchors.verticalCenter: parent.verticalCenter
      anchors.leftMargin: Style.space(10)
      anchors.rightMargin: Style.space(10)
      spacing: Style.space(8)

      Text {
        textFormat: Text.PlainText
        Layout.fillWidth: true
        text: actionRow.label
        color: root.foreground
        font.family: root.fontFamily
        font.pixelSize: Style.font.body
        elide: Text.ElideRight
      }

      Text {
        textFormat: Text.PlainText
        visible: actionRow.chevron
        text: "\u203a"
        color: root.foreground
        font.family: root.fontFamily
        font.pixelSize: Style.font.body
        Layout.alignment: Qt.AlignVCenter
      }
    }
  }

  component BackRow: CursorSurface {
    id: backRow
    hasCursor: root.cursorActive && root.page !== "" && root.rowIndex < 0
    foreground: root.foreground
    implicitHeight: backContent.implicitHeight + Style.spacing.rowPaddingX

    MouseArea {
      anchors.fill: parent
      hoverEnabled: true
      cursorShape: Qt.PointingHandCursor
      onEntered: { root.cursorActive = true; root.rowIndex = -1 }
      onClicked: root.leavePage(true)
    }

    RowLayout {
      id: backContent
      anchors.left: parent.left
      anchors.right: parent.right
      anchors.verticalCenter: parent.verticalCenter
      anchors.leftMargin: Style.space(10)
      anchors.rightMargin: Style.space(10)
      spacing: Style.space(8)

      Text {
        textFormat: Text.PlainText
        text: "‹"
        color: root.foreground
        font.family: root.fontFamily
        font.pixelSize: Style.font.body
      }

      Text {
        textFormat: Text.PlainText
        Layout.fillWidth: true
        text: root.pageTitle
        color: root.foreground
        font.family: root.fontFamily
        font.pixelSize: Style.font.body
        font.bold: true
        elide: Text.ElideRight
      }
    }
  }

  component OptionRow: CursorSurface {
    id: optionRow
    property var option: null
    property int optionIndex: 0

    readonly property string optionId: option ? String(option.id) : ""
    readonly property bool selected: root.pagePad !== null && optionId === root.pagePad.layout

    width: parent ? parent.width : implicitWidth
    hasCursor: root.cursorActive && root.page !== "" && root.rowIndex === optionIndex
    foreground: root.foreground
    implicitHeight: optionContent.implicitHeight + Style.spacing.rowPaddingX

    MouseArea {
      anchors.fill: parent
      hoverEnabled: true
      cursorShape: Qt.PointingHandCursor
      onEntered: { root.cursorActive = true; root.rowIndex = optionRow.optionIndex }
      onClicked: root.choose(optionRow.optionId, true)
    }

    RowLayout {
      anchors.left: parent.left
      anchors.right: parent.right
      anchors.verticalCenter: parent.verticalCenter
      anchors.leftMargin: Style.space(10)
      anchors.rightMargin: Style.space(10)
      spacing: Style.space(8)

      // The mark of the layout the pad draws now: a dot rather than a glyph, so
      // it cannot go missing in a font the theme picked.
      Item {
        Layout.preferredWidth: Style.space(10)
        Layout.alignment: Qt.AlignVCenter
        implicitHeight: Style.font.body

        Rectangle {
          anchors.centerIn: parent
          visible: optionRow.selected
          width: Style.space(6)
          height: width
          radius: width / 2
          color: root.foreground
        }
      }

      ColumnLayout {
        id: optionContent
        Layout.fillWidth: true
        spacing: Style.space(1)

        Text {
          textFormat: Text.PlainText
          Layout.fillWidth: true
          text: optionRow.option ? String(optionRow.option.name !== "" ? optionRow.option.name : optionRow.optionId) : ""
          color: root.foreground
          font.family: root.fontFamily
          font.pixelSize: Style.font.body
          font.bold: optionRow.selected
          elide: Text.ElideRight
        }

        Text {
          textFormat: Text.PlainText
          Layout.fillWidth: true
          visible: text !== ""
          text: optionRow.optionId === mando.defaultLayout ? strings.t("layout.default") : ""
          color: root.dim
          font.family: root.fontFamily
          font.pixelSize: Style.font.caption
          elide: Text.ElideRight
        }
      }
    }
  }

  // One pad: its number in its own colour, its name, and the three controls that
  // are that pad's rather than the server's.
  component PadBlock: Column {
    id: block
    property var pad: null

    width: parent ? parent.width : implicitWidth
    spacing: Style.space(4)
    readonly property string prefix: "pad:" + (block.pad ? block.pad.playerId : 0) + ":"

    RowLayout {
      width: block.width
      spacing: Style.space(10)

      // The identity mark: a squircle, not a circle, in the pad's own tone, with
      // the number dark on it — the same shape the panel paints.
      Rectangle {
        width: Style.space(28)
        height: width
        radius: width * 0.34
        color: Model.padColour(block.pad ? block.pad.number : 1)

        Text {
          anchors.centerIn: parent
          textFormat: Text.PlainText
          text: Commons.I18n.formatNumber(block.pad ? block.pad.number : 0)
          color: "#0a0a0a"
          font.family: root.fontFamily
          font.pixelSize: Style.font.body
          font.bold: true
        }
      }

      ColumnLayout {
        Layout.fillWidth: true
        spacing: Style.space(1)

        Text {
          textFormat: Text.PlainText
          Layout.fillWidth: true
          text: root.padNameOf(block.pad)
          color: root.foreground
          font.family: root.fontFamily
          font.pixelSize: Style.font.body
          font.bold: true
          elide: Text.ElideRight
        }

        Text {
          textFormat: Text.PlainText
          Layout.fillWidth: true
          text: root.layoutLabelOf(block.pad)
          color: root.dim
          font.family: root.fontFamily
          font.pixelSize: Style.font.caption
          elide: Text.ElideRight
        }
      }
    }

    ToggleRow {
      width: block.width
      rowId: block.prefix + "sound"
      label: strings.t("row.sound")
      checked: block.pad ? block.pad.soundEnabled : false
    }

    ToggleRow {
      width: block.width
      rowId: block.prefix + "vibration"
      label: strings.t("row.vibration")
      checked: block.pad ? block.pad.vibrationEnabled : false
    }

    ValueRow {
      width: block.width
      rowId: block.prefix + "layout"
      label: strings.t("row.layout")
      value: root.layoutLabelOf(block.pad)
    }
  }
}

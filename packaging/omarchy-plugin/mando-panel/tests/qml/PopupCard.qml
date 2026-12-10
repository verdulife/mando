import QtQuick

// Stands in for qs.Ui's PopupCard in the harness. The real one is a Quickshell
// `PopupWindow` with a Hyprland focus grab, and neither exists without a
// compositor: the menu's rows, its sentences and what a click on them asks for do
// not need one, so the harness gives the content a plain Item instead. Same
// properties the menu uses, nothing else.
Item {
  id: root
  required property Item anchorItem
  required property QtObject bar
  property var owner: null
  property bool open: false
  property string triggerMode: "click"
  property int contentWidth: 280
  property int contentHeight: 200
  property int padding: 8
  width: contentWidth
  height: contentHeight
  default property alias contentItem: contentHolder.children

  // The real card asks its owner to close rather than assigning `open` itself, so
  // the owner's binding on the caller's state survives; the shim does the same.
  function close() {
    if (root.owner && "close" in root.owner) root.owner.close()
    else root.open = false
  }

  Item {
    id: contentHolder
    anchors.fill: parent
  }
}

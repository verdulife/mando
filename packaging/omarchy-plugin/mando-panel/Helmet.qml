import QtQuick
import QtQuick.Effects
import qs.Commons
import qs.Commons as Commons

// The helmet in the bar, drawn from the artwork the tray publishes.
//
// `mando-symbolic.svg` beside this file is a copy of
// `crates/mando-app/assets/mando-symbolic.svg` — the file `tray.rs` embeds and
// publishes to the icon theme, and the one `scripts/generate-tray-icons.sh` writes
// beside the pixel maps it rasterises from `web/logo.svg`. So the bar shows the same
// silhouette and the same proportions it showed before, from the file rather than
// from a second drawing of its three paths; `tests/status_contract.py` pins the copy
// against the original, byte for byte, and against the drawing the maps come from.
//
// The artwork ships in black ink: right on a light bar, invisible on a dark one. So
// it is drawn as it is when the bar's `foreground` is dark, and when it is light the
// bar's own trick paints the colour through the shape — a rectangle of `color`
// masked by the artwork. Not `MultiEffect`'s colorization, which keeps the source's
// lightness and would leave a dark fill dark: this is what Omarchy's own
// `Tray.qml` does with a symbolic icon.
Item {
  id: root

  property real size: Style.font.icon
  // The colour the ink has to become, which the caller decides: the bar's
  // foreground, dimmed when there is nothing to control.
  property color color: Commons.Color.foreground

  // A foreground light enough to disappear under black ink means the file has to
  // give way to `color`; a dark one means the shipped ink already is the mark.
  // `hslLightness` is the property a QML `color` has — a plain `lightness` reads as
  // `undefined`, and the comparison would quietly be false on every theme.
  readonly property bool masked: root.color.hslLightness > 0.5

  implicitWidth: size
  implicitHeight: size

  Image {
    id: artwork
    anchors.fill: parent
    source: Qt.resolvedUrl("mando-symbolic.svg")
    // Decoded at physical pixels, as the bar's own tray icons are: a bar slot is
    // twenty logical pixels and two or three times that on a HiDPI panel.
    sourceSize.width: Math.round(root.size * Screen.devicePixelRatio)
    sourceSize.height: Math.round(root.size * Screen.devicePixelRatio)
    fillMode: Image.PreserveAspectFit
    smooth: true
    mipmap: true
    visible: !root.masked
    // Kept as a hidden layer while it is only a mask, so the effect can sample it.
    layer.enabled: root.masked
  }

  Rectangle {
    anchors.fill: artwork
    color: root.color
    visible: root.masked
    layer.enabled: root.masked
    layer.effect: MultiEffect {
      maskEnabled: true
      maskSource: artwork
      maskThresholdMin: 0.5
      maskSpreadAtMin: 1.0
    }
  }
}

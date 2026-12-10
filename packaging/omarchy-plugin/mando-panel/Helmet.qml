import QtQuick
import QtQuick.Shapes
import qs.Commons
import qs.Commons as Commons

// The helmet, drawn in whatever colour the caller gives it.
//
// The bar has to paint the mark in its own `foreground`, the way it paints a
// `-symbolic` icon, and a bitmap cannot: the tray ships white and black pixel
// maps because `StatusNotifierItem` has no tint, but a bar widget knows its own
// colour and this is the one place that can use it. So the drawing is the paths
// from `mando-symbolic.svg` — the same three the tray publishes, generated from
// `web/logo.svg` — filled in `color`.
//
// Shapes rather than an SVG `Image` with an effect: the shell's own icons
// (`TailscaleIcon.qml`, `DropboxIcon.qml`) draw this way because SVG decoding and
// effect layers go wrong in a bar slot's twenty pixels, and a vector fill does
// not. `tests/status_contract.py` keeps these paths equal to the tray's.
Item {
  id: root

  property real size: Style.font.icon
  property color color: Commons.Color.foreground

  // The artwork's own box, as the file states it.
  readonly property real artworkLeft: 2754
  readonly property real artworkTop: 252
  readonly property real artworkWidth: 8891
  readonly property real artworkHeight: 8891
  readonly property real artworkScale: root.size / root.artworkWidth

  implicitWidth: size
  implicitHeight: size

  Item {
    // Scaled about its own top-left corner and then moved, so the artwork's box
    // lands on this item: no transform list to reason about, and a Shape that
    // tessellates in the coordinates the file already uses.
    width: root.artworkWidth
    height: root.artworkHeight
    x: -root.artworkLeft * root.artworkScale
    y: -root.artworkTop * root.artworkScale
    scale: root.artworkScale
    transformOrigin: Item.TopLeft

    Shape {
      anchors.fill: parent
      antialiasing: true
      ShapePath {
        fillColor: root.color
        strokeWidth: 0
        PathSvg {
          path: "M6180 8599 c-80 -33 -162 -67 -182 -76 -22 -8 -35 -20 -31 -26 3 -6 1 -7 -6 -3 -23 15 -402 -187 " +
            "-693 -370 -366 -229 -858 -582 -858 -616 0 -4 93 -279 206 -610 113 -332 224 -657 246 -723 22 -66 " +
            "44 -124 48 -128 3 -4 47 6 96 24 640 225 1015 891 1278 2269 56 297 60 320 49 320 -4 0 -73 -28 " +
            "-153 -61z"
        }
      }

      ShapePath {
        fillColor: root.color
        strokeWidth: 0
        PathSvg {
          path: "M7883 8607 c-24 -23 -83 -78 -132 -122 l-90 -80 0 -67 c-1 -61 8 -284 39 -973 6 -126 22 -486 35 " +
            "-800 14 -313 36 -814 50 -1112 14 -298 25 -563 25 -588 0 -44 2 -47 38 -62 157 -67 984 -316 1122 " +
            "-338 14 -3 41 -9 60 -14 140 -39 400 -103 654 -161 173 -39 302 -74 307 -82 12 -17 11 -259 0 -277 " +
            "-9 -14 -84 -17 -121 -6 -22 7 -478 62 -660 80 -1447 141 -3194 117 -4599 -64 -268 -35 -251 -44 " +
            "-251 132 0 143 2 147 90 167 740 166 2103 543 2115 584 2 6 13 272 25 591 11 319 39 1026 60 1570 " +
            "22 545 42 1064 45 1155 3 91 8 185 11 210 l4 45 -122 117 c-68 65 -126 118 -130 118 -5 0 -8 -35 -8 " +
            "-77 0 -221 -36 -675 -76 -953 -130 -915 -429 -1660 -873 -2180 -315 -368 -702 -637 -1153 -800 -119 " +
            "-43 -112 -64 -110 358 2 335 3 348 23 364 16 14 25 15 45 6 l24 -11 0 -226 c0 -127 4 -221 9 -215 " +
            "18 19 471 1056 466 1065 -4 5 -1 9 4 9 6 0 11 8 11 17 0 9 -101 312 -224 672 -123 361 -233 682 " +
            "-244 714 -10 31 -22 60 -25 63 -15 16 -90 -67 -151 -166 l-66 -109 0 -872 0 -872 -39 -71 c-37 -70 " +
            "-39 -77 -80 -366 l-41 -295 0 -508 0 -507 70 -139 c42 -85 76 -141 87 -144 10 -3 72 -17 138 -32 " +
            "160 -35 160 -35 168 -196 23 -487 212 -969 544 -1389 92 -117 348 -371 463 -459 351 -271 700 -443 " +
            "1110 -547 74 -19 140 -34 147 -34 10 0 13 279 13 1412 l0 1411 -362 -7 c-800 -14 -1289 -55 -1841 " +
            "-153 -97 -17 -99 -17 -113 2 -20 27 -17 53 9 69 21 13 293 60 527 91 374 48 914 84 1320 86 107 1 " +
            "255 4 328 8 l133 6 19 55 c23 67 80 124 140 140 28 8 143 10 353 8 293 -3 315 -4 358 -24 61 -28 " +
            "118 -89 131 -140 l11 -41 195 -6 c107 -4 265 -7 351 -7 294 0 727 -30 1081 -75 282 -36 621 -94 648 " +
            "-111 26 -17 29 -46 6 -68 -20 -20 -6 -21 -202 14 -552 98 -988 136 -1674 147 l-408 6 0 -1411 c0 " +
            "-1014 3 -1412 11 -1412 27 0 255 63 359 99 1059 366 1876 1357 1927 2336 8 152 7 151 168 189 66 16 " +
            "126 33 133 39 8 6 24 31 36 57 12 25 43 84 69 131 l47 87 0 512 0 512 -46 261 c-57 331 -58 336 -94 " +
            "407 l-30 59 0 871 0 871 -61 108 c-39 70 -74 120 -99 140 -34 27 -60 39 -60 27 0 -4 -73 -222 -101 " +
            "-301 -111 -316 -389 -1137 -389 -1148 0 -8 24 -68 53 -133 30 -65 136 -306 237 -534 101 -228 187 " +
            "-419 192 -425 4 -5 8 90 8 212 0 241 2 248 57 241 l28 -3 3 -363 2 -362 -23 -11 c-19 -9 -42 -4 " +
            "-123 26 -540 202 -1000 573 -1331 1075 -446 676 -689 1588 -729 2743 -4 108 -10 197 -13 196 -3 0 " +
            "-25 -19 -48 -42z"
        }
      }

      ShapePath {
        fillColor: root.color
        strokeWidth: 0
        PathSvg {
          path: "M8050 8646 c0 -19 90 -480 121 -621 253 -1151 624 -1748 1213 -1954 49 -18 93 -28 97 -24 4 4 89 " +
            "249 189 543 100 294 206 607 237 695 30 88 60 175 67 194 10 31 9 35 -14 50 -13 9 -171 117 -350 " +
            "241 -385 267 -512 351 -680 452 -266 159 -499 276 -758 383 -109 44 -122 49 -122 41z"
        }
      }
    }
  }
}

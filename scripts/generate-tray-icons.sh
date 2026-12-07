#!/usr/bin/env bash
#
# Regenerates the tray icon the StatusNotifierItem embeds.
#
# The source of truth is `web/logo.svg`: the helmet is drawn once, for the panel,
# and the tray scales it instead of carrying a second drawing that would drift.
# Rendering happens here, never at runtime, so the binary needs no SVG rasteriser
# and no image decoder: it embeds the raw ARGB buffers this script writes.
#
# Two outputs, one per mechanism a bar can use (see `crates/mando-app/src/tray.rs`):
#
#   assets/mando-symbolic.svg     a monochrome copy, published to an icon theme
#                                 directory at startup so a host that resolves
#                                 icon *names* can tint it with its own colour
#                                 (`org.kde.StatusNotifierItem.IconName`)
#   assets/tray/NN-on-dark.argb   a white helmet, for a bar that draws pixmaps as
#   assets/tray/NN-on-light.argb  they come; the pair covers both bar tints
#
# Requirements: `rsvg-convert` (librsvg) and `python3` (stdlib only, it decodes
# the PNG librsvg emits so no Pillow is needed). Both are build-machine tools;
# neither ends up in the binary.
#
# Usage: scripts/generate-tray-icons.sh        (rewrites the committed assets)
# The output is deterministic: same SVG, same sizes, same bytes.

set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
source_svg="$root/web/logo.svg"
assets="$root/crates/mando-app/assets"
tray="$assets/tray"

# The sizes the bar can ask for, ascending, in physical pixels.
#
# `ksni` hands the host a list and the host picks the nearest entry, so the list
# is the price of sharpness. 16 and 22 are the icon slot of a thin bar (22 is the
# size the old flat fallback used), 24 is GNOME's and Plasma's panel, 32 is a
# 16 px slot at 2x, 48 is a 24 px slot at 2x and 64 is a 32 px slot at 2x. Past
# 64 the helmet is drawn larger than any bar slot and only costs bytes.
sizes=(16 22 24 32 48 64)

for tool in rsvg-convert python3; do
  command -v "$tool" >/dev/null || {
    echo "falta $tool: instala librsvg o python3 para generar el icono" >&2
    exit 1
  }
done

[ -f "$source_svg" ] || {
  echo "no existe $source_svg" >&2
  exit 1
}

mkdir -p "$tray"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# The square canvas the helmet is centred on, with a margin, so the icon keeps its
# proportions whatever the bar's slot shape is. The numbers are the viewBox of
# `web/logo.svg` (3947 728 6505 7938) grown to a square plus 12 % of breathing
# room: a helmet drawn edge to edge reads as a blob at 16 px.
read -r vx vy vw vh <<<"$(
  python3 - "$source_svg" <<'PY'
import re, sys

text = open(sys.argv[1], encoding="utf-8").read()
view = re.search(r'viewBox="([-\d.]+) ([-\d.]+) ([-\d.]+) ([-\d.]+)"', text)
if not view:
    sys.exit("web/logo.svg has no numeric viewBox")
x, y, w, h = (float(value) for value in view.groups())
side = round(max(w, h) * 1.12)
print(
    round(x - (side - w) / 2),
    round(y - (side - h) / 2),
    side,
    side,
)
PY
)"

inner=$(
  python3 - "$source_svg" <<'PY'
import sys

text = open(sys.argv[1], encoding="utf-8").read()
start = text.index(">") + 1
end = text.rindex("</svg>")
print(text[start:end].strip())
PY
)

# The monochrome copy: same paths, one flat fill. A host that tints by alpha
# (Omarchy does) reads the shape and paints its own foreground through it.
{
  echo '<svg xmlns="http://www.w3.org/2000/svg" viewBox="'"$vx $vy $vw $vh"'">'
  printf '%s\n' "$inner" | sed 's/fill="url(#helmet)"/fill="#000000"/g'
  echo '</svg>'
} >"$assets/mando-symbolic.svg"

# The very same drawing, rendered once and rasterised into the two pixmaps.
printf '<svg xmlns="http://www.w3.org/2000/svg" viewBox="%s %s %s %s">%s</svg>\n' \
  "$vx" "$vy" "$vw" "$vh" \
  "$(printf '%s\n' "$inner" | sed 's/fill="url(#helmet)"/fill="#000000"/g')" \
  >"$work/icon.svg"

for size in "${sizes[@]}"; do
  rsvg-convert --format=png --width "$size" --height "$size" \
    --output "$work/$size.png" "$work/icon.svg"
  python3 - "$work/$size.png" "$tray/$size-on-dark.argb" "$tray/$size-on-light.argb" <<'PY'
import struct
import sys
import zlib

png, dark, light = sys.argv[1], sys.argv[2], sys.argv[3]
raw = open(png, "rb").read()
if raw[:8] != b"\x89PNG\r\n\x1a\n":
    sys.exit(f"{png} is not a PNG")

# Decoding a PNG that librsvg wrote, and nothing else: 8-bit RGB or RGBA,
# non-interlaced, what cairo emits for an SVG with transparency.
width = height = 0
depth = colour = interlace = 0
idat = bytearray()
pos = 8
while pos < len(raw):
    (length,) = struct.unpack(">I", raw[pos : pos + 4])
    kind = raw[pos + 4 : pos + 8]
    body = raw[pos + 8 : pos + 8 + length]
    if kind == b"IHDR":
        width, height, depth, colour, _, _, interlace = struct.unpack(">IIBBBBB", body)
    elif kind == b"IDAT":
        idat += body
    elif kind == b"IEND":
        break
    pos += 12 + length

if depth != 8 or interlace != 0 or colour not in (2, 6):
    sys.exit(f"{png}: unsupported PNG (depth {depth}, colour {colour}, interlace {interlace})")

channels = 4 if colour == 6 else 3
stride = width * channels
pixels = zlib.decompress(bytes(idat))
rows = []
previous = bytearray(stride)
pos = 0
for _ in range(height):
    filter_type = pixels[pos]
    line = bytearray(pixels[pos + 1 : pos + 1 + stride])
    pos += stride + 1
    for i in range(stride):
        left = line[i - channels] if i >= channels else 0
        up = previous[i]
        up_left = previous[i - channels] if i >= channels else 0
        if filter_type == 1:
            line[i] = (line[i] + left) & 0xFF
        elif filter_type == 2:
            line[i] = (line[i] + up) & 0xFF
        elif filter_type == 3:
            line[i] = (line[i] + (left + up) // 2) & 0xFF
        elif filter_type == 4:
            p = left + up - up_left
            pa, pb, pc = abs(p - left), abs(p - up), abs(p - up_left)
            predictor = left if pa <= pb and pa <= pc else (up if pb <= pc else up_left)
            line[i] = (line[i] + predictor) & 0xFF
        elif filter_type != 0:
            sys.exit(f"{png}: unknown row filter {filter_type}")
    rows.append(line)
    previous = line

# The mask is the rendered alpha; the two files differ only in the colour behind
# it. ARGB32, network byte order, non-premultiplied, which is what
# org.kde.StatusNotifierItem carries.
masks = []
for line in rows:
    for x in range(width):
        offset = x * channels
        masks.append(line[offset + 3] if channels == 4 else 0xFF)

for path, tone in ((dark, 0xFF), (light, 0x00)):
    out = bytearray()
    for alpha in masks:
        out += bytes((alpha, tone, tone, tone))
    with open(path, "wb") as handle:
        handle.write(out)
PY
done

echo "icono de la bandeja regenerado en $assets"
ls -l "$assets/mando-symbolic.svg" "$tray" | sed 's/^/  /'

#!/usr/bin/env bash
#
# Build mando.AppImage from the static musl binary.
#
# The AppImage is the second and last published artifact (ADR 0004): the same
# static binary the installer writes to /usr/local/bin, wrapped in an AppDir with
# an AppRun that checks `/dev/uinput` and offers `mando doctor --fix-udev` on
# start. No bundler, no Tauri, no `dist`: just an AppDir and appimagetool.
#
# Toolchain (all of it is on the GitHub runner; locally only if installed):
#   - a statically linked x86_64-unknown-linux-musl `mando` binary
#   - appimagetool, from the appimagetool release, on PATH or in $APPIMAGETOOL.
#     On CI it is extracted first, because the runner has no FUSE:
#       appimagetool-x86_64.AppImage --appimage-extract
#       export APPIMAGETOOL=$PWD/squashfs-root/AppRun
#   - rsvg-convert (librsvg2-bin) or ImageMagick, to render assets/icon.svg
#   - coreutils (install, mktemp) and `file`
#
# The release workflow runs this script. It must run in CI because the musl
# binary can only be built there (no rustup or musl toolchain on a dev machine
# with a distro Rust).
#
# Usage:
#   scripts/build-appimage.sh --binary target/x86_64-unknown-linux-musl/release/mando \
#       --version v0.2.0 --output dist/mando.AppImage
#
# `--allow-dynamic` exists only for a local smoke test of the AppDir assembly;
# a release must never pass it.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

BINARY=""
VERSION="${VERSION:-0.0.0}"
OUTPUT="$ROOT_DIR/dist/mando.AppImage"
ICON="$ROOT_DIR/assets/icon.svg"
ALLOW_DYNAMIC=0

die() {
    printf 'build-appimage: error: %s\n' "$1" >&2
    exit 1
}

note() {
    printf 'build-appimage: %s\n' "$1"
}

usage() {
    # Only the leading comment block: stop at the first line that is not a
    # comment, so the script body is never printed as documentation.
    awk 'NR == 1 { next } /^#/ { sub(/^# ?/, ""); print; next } { exit }' \
        "${BASH_SOURCE[0]}"
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --binary)
            [ "$#" -ge 2 ] || die "--binary needs a path"
            BINARY="$2"
            shift 2
            ;;
        --binary=*)
            BINARY="${1#--binary=}"
            shift
            ;;
        --version)
            [ "$#" -ge 2 ] || die "--version needs a value"
            VERSION="$2"
            shift 2
            ;;
        --version=*)
            VERSION="${1#--version=}"
            shift
            ;;
        --output)
            [ "$#" -ge 2 ] || die "--output needs a path"
            OUTPUT="$2"
            shift 2
            ;;
        --output=*)
            OUTPUT="${1#--output=}"
            shift
            ;;
        --icon)
            [ "$#" -ge 2 ] || die "--icon needs a path"
            ICON="$2"
            shift 2
            ;;
        --icon=*)
            ICON="${1#--icon=}"
            shift
            ;;
        --allow-dynamic)
            ALLOW_DYNAMIC=1
            shift
            ;;
        -h | --help)
            usage
            exit 0
            ;;
        *)
            die "unknown option: $1"
            ;;
    esac
done

[ -n "$BINARY" ] || die "--binary is required"
[ -f "$BINARY" ] || die "binary not found: $BINARY"
[ -x "$BINARY" ] || die "binary is not executable: $BINARY"
[ -f "$ICON" ] || die "icon not found: $ICON"

if [ "$ALLOW_DYNAMIC" -eq 0 ]; then
    command -v file >/dev/null 2>&1 ||
        die "file not found: it is needed to prove the binary is statically linked (install file)"
    # Rust's musl target produces a *static-pie* executable: `file` then says
    # "static-pie linked", which does not contain "statically linked". Matching only
    # the older string rejected the very binary the release builds and shipped an
    # AppImage step that could never pass. Both spellings, or an `ldd` that refuses
    # the file, count as static.
    if ! file -b "$BINARY" | grep -Eq 'statically linked|static-pie linked'; then
        die "$BINARY is not statically linked: build it with --target x86_64-unknown-linux-musl (ADR 0004); --allow-dynamic is for local smoke tests only"
    fi
else
    note "WARNING: --allow-dynamic given; this AppImage must not be published"
fi

APPIMAGETOOL="${APPIMAGETOOL:-appimagetool}"
command -v "$APPIMAGETOOL" >/dev/null 2>&1 ||
    die "appimagetool not found: install it and put it in \$APPIMAGETOOL or on PATH"

WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/mando-appimage.XXXXXXXX")"
cleanup() {
    rm -rf -- "$WORK_DIR"
}
trap cleanup EXIT

APPDIR="$WORK_DIR/mando.AppDir"
mkdir -p "$APPDIR/usr/bin"

install -m 0755 "$BINARY" "$APPDIR/usr/bin/mando"
install -m 0755 "$SCRIPT_DIR/appimage/AppRun" "$APPDIR/AppRun"

# The icon has to be a square PNG at the AppDir root, named after `Icon=`.
if printf '%s' "$ICON" | grep -qi '\.png$'; then
    install -m 0644 "$ICON" "$APPDIR/mando.png"
elif command -v rsvg-convert >/dev/null 2>&1; then
    rsvg-convert --width 256 --height 256 --output "$APPDIR/mando.png" "$ICON"
elif command -v magick >/dev/null 2>&1; then
    magick -background none "$ICON" -resize 256x256 "$APPDIR/mando.png"
elif command -v convert >/dev/null 2>&1; then
    convert -background none "$ICON" -resize 256x256 "$APPDIR/mando.png"
else
    die "no SVG renderer found: install librsvg2-bin (rsvg-convert) or ImageMagick"
fi
ln -sf mando.png "$APPDIR/.DirIcon"

cat >"$APPDIR/mando.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Mando
GenericName=Virtual gamepad
Comment=Xbox 360 controllers over Wi-Fi
Exec=mando serve
Icon=mando
Terminal=false
Categories=Utility;Game;
X-AppImage-Version=$VERSION
DESKTOP

mkdir -p "$(dirname "$OUTPUT")"
note "building $OUTPUT ($VERSION) from $BINARY"
ARCH=x86_64 VERSION="$VERSION" "$APPIMAGETOOL" --no-appstream "$APPDIR" "$OUTPUT"

[ -f "$OUTPUT" ] || die "appimagetool finished but produced no file at $OUTPUT"
note "done: $OUTPUT"

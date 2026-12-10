#!/usr/bin/env bash
#
# Package the Omarchy bar panel as the release asset `mando-panel.tar.gz`.
#
# The published installer is a single file: `install.sh` carries the udev rule and
# the module inline, but it cannot carry a folder of QML, Python and JSON. So the
# plugin travels as its own asset, and `install.sh` downloads it from the release
# it is installing from, verifies it against the release's `SHA256SUMS`, and only
# then unpacks it.
#
# The recipe lives here, once: the release workflow calls this script and
# `crates/mando-app/tests/release.rs` runs the same script, so what a test inspects
# is what the release publishes.
#
# The tarball holds exactly one top-level folder, `mando-panel/`, with the plugin's
# contents inside: that is what `install.sh` extracts, and what a person gets by
# unpacking it by hand. Byte code from whoever ran the plugin's Python tests
# (`__pycache__`, `*.pyc`) is left out — it is not source and it does not belong to
# a published artifact.
#
# Usage:
#   scripts/build-panel-package.sh
#   scripts/build-panel-package.sh --output dist/mando-panel.tar.gz
#   scripts/build-panel-package.sh --source DIR --output FILE

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

# The name the release publishes and the installer asks for: `readonly
# PANEL_ASSET` in `install.sh`, and the release suite fails when the two drift.
readonly PANEL_ASSET="mando-panel.tar.gz"
readonly PANEL_NAME="mando-panel"

SOURCE="$ROOT_DIR/packaging/omarchy-plugin/$PANEL_NAME"
OUTPUT="$ROOT_DIR/dist/$PANEL_ASSET"
WORK=""

die() {
    printf 'build-panel-package: error: %s\n' "$1" >&2
    exit 1
}

note() {
    printf 'build-panel-package: %s\n' "$1"
}

usage() {
    awk 'NR == 1 { next } /^#/ { sub(/^# ?/, ""); print; next } { exit }' \
        "${BASH_SOURCE[0]}"
}

cleanup() {
    if [ -n "$WORK" ] && [ -d "$WORK" ]; then
        rm -rf -- "$WORK" || true
    fi
}

trap cleanup EXIT

while [ "$#" -gt 0 ]; do
    case "$1" in
        --source)
            [ "$#" -ge 2 ] || die "--source needs a path"
            SOURCE="$2"
            shift 2
            ;;
        --source=*)
            SOURCE="${1#--source=}"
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
        -h | --help)
            usage
            exit 0
            ;;
        *)
            die "unknown option: $1"
            ;;
    esac
done

# The manifest is what makes the folder a plugin the shell can load, and it is the
# same file `install.sh` checks for after extracting: a tarball without it would be
# published, verified, unpacked and refused, which is a whole release too late.
[ -d "$SOURCE" ] || die "the plugin to package is not a directory: $SOURCE"
[ -f "$SOURCE/manifest.json" ] ||
    die "$SOURCE has no manifest.json: that is not an Omarchy plugin"

# Staged under the plugin's own name, so the source folder may be called anything
# (a scratch copy in a test) and the artifact's layout is always the same.
WORK="$(mktemp -d "${TMPDIR:-/tmp}/mando-panel-package.XXXXXXXX")"
mkdir -p -- "$WORK/$PANEL_NAME"
cp -R -- "$SOURCE/." "$WORK/$PANEL_NAME/"

mkdir -p -- "$(dirname -- "$OUTPUT")"
# Fixed metadata and sorted entries: the same source produces the same bytes, so
# two builds of one commit can be compared (and `--mtime=@0` keeps the tarball from
# recording when it happened to be built).
tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner \
    --exclude='__pycache__' --exclude='*.pyc' \
    -czf "$OUTPUT" -C "$WORK" "$PANEL_NAME"

note "packaged $PANEL_NAME into $OUTPUT ($(wc -c <"$OUTPUT" | tr -d ' ') bytes)"

#!/usr/bin/env bash
#
# Publish `install.sh` as the release asset `mando-installer.sh`, with the tag
# baked in.
#
# The published installer carries its own version, so `bash mando-installer.sh`
# needs no arguments and downloads `…/releases/download/<tag>/mando-x86_64`.
#
# Only the `readonly BAKED_VERSION=` assignment is rewritten, on purpose: the
# same placeholder also appears inside `resolve_version`, where it is the value
# that assignment is compared with. A substitution over the whole file rewrites
# both, so the installer decides it has no version and stops with «no sé qué
# versión instalar» — every other asset of the release being perfectly fine.
# The emitted script is checked for that: it must carry the tag, must not carry
# the placeholder, and must parse.
#
# Usage:
#   scripts/bake-installer.sh --version v0.2.0 --output dist/mando-installer.sh

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

VERSION=""
SOURCE="$ROOT_DIR/install.sh"
OUTPUT=""

die() {
    printf 'bake-installer: error: %s\n' "$1" >&2
    exit 1
}

note() {
    printf 'bake-installer: %s\n' "$1"
}

usage() {
    awk 'NR == 1 { next } /^#/ { sub(/^# ?/, ""); print; next } { exit }' \
        "${BASH_SOURCE[0]}"
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --version)
            [ "$#" -ge 2 ] || die "--version needs a value"
            VERSION="$2"
            shift 2
            ;;
        --version=*)
            VERSION="${1#--version=}"
            shift
            ;;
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

[ -n "$VERSION" ] || die "--version is required"
[ -n "$OUTPUT" ] || die "--output is required"
# The tag is part of a URL and of the release name: anything that is not a
# release tag would publish an installer whose every download 404s.
[[ "$VERSION" =~ ^v[0-9]+\.[0-9]+\.[0-9]+([-+][0-9A-Za-z.+-]+)?$ ]] ||
    die "«$VERSION» is not a release tag: expected v<major>.<minor>.<patch> (for example v0.2.0)"
[ -f "$SOURCE" ] || die "installer source not found: $SOURCE"
grep -q '^readonly BAKED_VERSION=' "$SOURCE" ||
    die "$SOURCE has no «readonly BAKED_VERSION=» line to bake the version into"

WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/mando-bake.XXXXXXXX")"
cleanup() {
    rm -rf -- "$WORK_DIR"
}
trap cleanup EXIT

BAKED="$WORK_DIR/mando-installer.sh"
# Line-scoped on purpose: see the header.
sed "s|^readonly BAKED_VERSION=.*|readonly BAKED_VERSION=\"$VERSION\"|" \
    "$SOURCE" >"$BAKED"

if grep -q '@MANDO_VERSION@' "$BAKED"; then
    die "the baked installer still carries the version placeholder: the substitution did not land on the assignment line"
fi
grep -qF "readonly BAKED_VERSION=\"$VERSION\"" "$BAKED" ||
    die "the baked installer does not carry «$VERSION»"
bash -n "$BAKED" || die "the baked installer does not parse (bash -n failed)"

install -D -m 0755 "$BAKED" "$OUTPUT"
note "wrote $OUTPUT with version $VERSION"

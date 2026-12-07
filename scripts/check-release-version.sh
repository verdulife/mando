#!/usr/bin/env bash
#
# Refuse to publish a tag whose version the binary does not report.
#
# The tag names the release, so it is what `install.sh` puts in the download path
# and what the AppImage stamps as `X-AppImage-Version`. The version the binary
# reports comes from `[workspace.package] version` in `Cargo.toml`
# (`env!("CARGO_PKG_VERSION")`) and is what the panel shows and `mando --version`
# prints. When the two drift, `v0.2.0` publishes an installer that downloads a
# `v0.2.0` binary reporting `0.1.0`, and nothing else in the pipeline notices.
#
# Usage:
#   scripts/check-release-version.sh --tag v0.2.0 --binary dist/mando-x86_64
#
# It runs the binary, so it needs a binary this machine can execute: the static
# musl build runs on the glibc runner that produced it.

set -euo pipefail

TAG=""
BINARY=""

die() {
    printf 'check-release-version: error: %s\n' "$1" >&2
    exit 1
}

usage() {
    awk 'NR == 1 { next } /^#/ { sub(/^# ?/, ""); print; next } { exit }' \
        "${BASH_SOURCE[0]}"
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --tag)
            [ "$#" -ge 2 ] || die "--tag needs a value"
            TAG="$2"
            shift 2
            ;;
        --tag=*)
            TAG="${1#--tag=}"
            shift
            ;;
        --binary)
            [ "$#" -ge 2 ] || die "--binary needs a path"
            BINARY="$2"
            shift 2
            ;;
        --binary=*)
            BINARY="${1#--binary=}"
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

[ -n "$TAG" ] || die "--tag is required"
[ -n "$BINARY" ] || die "--binary is required"
[[ "$TAG" =~ ^v[0-9]+\.[0-9]+\.[0-9]+([-+][0-9A-Za-z.+-]+)?$ ]] ||
    die "«$TAG» is not a release tag: expected v<major>.<minor>.<patch> (for example v0.2.0)"
[ -x "$BINARY" ] || die "binary not found or not executable: $BINARY"

reported="$("$BINARY" --version 2>&1)" ||
    die "«$BINARY --version» failed: $reported"
# `mando --version` prints «mando 0.1.0»: the version is the last field.
version="$(printf '%s\n' "$reported" | awk 'NR == 1 { print $NF }')"
[ -n "$version" ] || die "«$BINARY --version» printed no version: $reported"

released="${TAG#v}"
if [ "$version" != "$released" ]; then
    die "tag $TAG but $BINARY reports $version: set [workspace.package] version in Cargo.toml to $released and rebuild, or tag v$version"
fi

printf 'check-release-version: %s matches the binary (%s)\n' "$TAG" "$version"

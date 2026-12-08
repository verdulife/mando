#!/usr/bin/env bash
# Falla si el binario no es estático.
#
# Existe porque la comprobación se escribió dos veces y las dos veces buscó la cadena
# «statically linked», que Rust no emite: el target musl produce un `static-pie`, y
# `file` lo llama «static-pie linked». El AppImage se negó a empaquetar el binario del
# release, y el workflow se negó a publicarlo, por la misma errata duplicada.
#
# Una sola comprobación, un solo sitio que arreglar.
set -euo pipefail

if [ "$#" -ne 1 ]; then
    echo "uso: $0 <binario>" >&2
    exit 2
fi

binary=$1
if [ ! -f "$binary" ]; then
    echo "error: $binary no existe" >&2
    exit 1
fi

description=$(file -b "$binary")
case "$description" in
    *"statically linked"* | *"static-pie linked"*) ;;
    *)
        echo "error: $binary no es estático: $description" >&2
        echo "       compílalo con --target x86_64-unknown-linux-musl (ADR 0004)." >&2
        exit 1
        ;;
esac

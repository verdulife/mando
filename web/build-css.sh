#!/usr/bin/env bash
# Regenerates `web/styles.css` with the Tailwind v4 CLI: no Bun, no PostCSS.
set -euo pipefail
cd "$(dirname "$0")/.."

# `rust-embed` compiles the whole `web/` tree into the binary, so the engine must
# never be installed there: anything under `web/node_modules` would be shipped
# inside the release binary and would be readable in a debug build. The CLI
# resolves `@import "tailwindcss"` upwards from the stylesheet, so the
# repository root works just as well.
# Pinned: the stylesheet is a build artifact committed to the tree, so the
# engine version must not drift between regenerations.
TAILWIND_VERSION="4.3.5"

# Only the engine is installed, unpacked from its own tarball: `npm install` in
# this directory would also pull the Bun app's dependencies, which have nothing
# to do with the stylesheet.
SCRATCH="$(mktemp -d)"
trap 'rm -rf "$SCRATCH"' EXIT
npm pack --silent --pack-destination "$SCRATCH" "tailwindcss@${TAILWIND_VERSION}" >/dev/null
rm -rf node_modules/tailwindcss
mkdir -p node_modules/tailwindcss
tar -xzf "$SCRATCH/tailwindcss-${TAILWIND_VERSION}.tgz" \
  -C node_modules/tailwindcss --strip-components=1

npx --yes "@tailwindcss/cli@${TAILWIND_VERSION}" -i web/styles-input.css -o web/styles.css --minify

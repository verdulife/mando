#!/usr/bin/env bash
# Regenerates `web/styles.css` with the Tailwind v4 CLI: no Bun, no PostCSS.
set -euo pipefail
cd "$(dirname "$0")/.."

# The CLI resolves `@import "tailwindcss"` upwards from the stylesheet, so the
# engine has to live in the tree; `web/node_modules` is gitignored.
# Pinned: the stylesheet is a build artifact committed to the tree, so the
# engine version must not drift between regenerations.
TAILWIND_VERSION="4.3.5"
npm install --prefix web --no-save --no-package-lock "tailwindcss@${TAILWIND_VERSION}" >/dev/null
npx --yes "@tailwindcss/cli@${TAILWIND_VERSION}" -i web/styles-input.css -o web/styles.css --minify

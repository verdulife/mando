#!/usr/bin/env bash
# Regenerates `web/styles.css` with the Tailwind v4 CLI: no Bun, no PostCSS.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"

# The engine lives in a directory of its own. It cannot live under `web/`:
# `rust-embed` compiles that tree into the binary, and
# `crates/mando-server/build.rs` fails the build if `web/node_modules` reappears.
# It cannot live in the repository-root `node_modules` either: that is the frozen
# Bun app's dependency tree, and this script has no business installing into it.
ENGINE_DIR="$ROOT/.css-engine"
ENGINE_MODULES="$ENGINE_DIR/node_modules"
ENGINE_CLI="$ENGINE_MODULES/.bin/tailwindcss"
PINNED_ENGINE="$ENGINE_MODULES/tailwindcss/package.json"

# Pinned: `web/styles.css` is a build artifact committed to the tree, so the
# engine version must not drift between regenerations.
TAILWIND_VERSION="4.3.5"

# `npm --prefix` writes only inside the engine directory: no `package.json`, no
# lockfile, nothing at the root and nothing under `web/`. `--ignore-scripts` skips
# the optional file watcher, which only `--watch` uses.
npm install --prefix "$ENGINE_DIR" \
  --no-save --no-package-lock --no-audit --no-fund --ignore-scripts \
  "tailwindcss@$TAILWIND_VERSION" "@tailwindcss/cli@$TAILWIND_VERSION"

# The CLI resolves `@import "tailwindcss"` with enhanced-resolve, which walks the
# ancestors of the stylesheet and tries `<dir>/node_modules` before the entries
# listed in `NODE_PATH`; `NODE_PATH` is the fallback, not the winner. Node's own
# lookup order is the same, so it can name the winner before anything is written:
# a copy of the engine in `web/node_modules` or in the Bun tree would win over
# the pinned one and the committed sheet would quietly come from another version.
RESOLVED_ENGINE="$(cd web && NODE_PATH="$ENGINE_MODULES" node -p 'require.resolve("tailwindcss/package.json")')"
if [ "$RESOLVED_ENGINE" != "$PINNED_ENGINE" ]; then
  echo "error: Tailwind se resuelve desde $RESOLVED_ENGINE, no desde $PINNED_ENGINE." >&2
  echo "       El motor está fijado en $TAILWIND_VERSION y vive en $ENGINE_DIR/." >&2
  echo "       Tailwind mira <dir>/node_modules antes que NODE_PATH, así que una copia" >&2
  echo "       vieja en web/node_modules o en el node_modules de la raíz (el árbol de la" >&2
  echo "       app Bun) tapa al motor. Borra la copia y vuelve a ejecutar:" >&2
  echo "       rm -rf node_modules/tailwindcss web/node_modules" >&2
  exit 1
fi

NODE_PATH="$ENGINE_MODULES" "$ENGINE_CLI" \
  -i web/styles-input.css -o web/styles.css --minify

# The sheet is committed, so its digest is the quickest way to see that a
# regeneration changed nothing.
if command -v sha256sum >/dev/null 2>&1; then
  sha256sum web/styles.css
fi

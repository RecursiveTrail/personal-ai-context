#!/usr/bin/env bash
# Deprecated: Chit was renamed to Paiku. This wrapper forwards to install-paiku.sh.
# Repo stays RecursiveTrail/personal-ai-context — only the app brand changed.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")" && pwd)"
# When curled from GitHub raw main, dirname tricks fail — fetch paiku installer instead.
if [[ -f "$ROOT/install-paiku.sh" ]]; then
  exec bash "$ROOT/install-paiku.sh" "$@"
fi
exec curl -fsSL https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/install-paiku.sh | bash

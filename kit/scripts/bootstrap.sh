#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="$ROOT/upstreams"
ZED_REPO="${ZED_REPO:-https://github.com/zed-industries/zed.git}"
CODEGRAPH_REPO="${CODEGRAPH_REPO:-https://github.com/codegraph-ai/CodeGraph.git}"

if [[ "${1:-}" != "--clone" ]]; then
  cat <<'HELP'
Usage: ./scripts/bootstrap.sh --clone
Clones Zed and CodeGraph locally into ./upstreams/ without overwriting existing folders.
For own GitHub forks, pass ZED_REPO=... CODEGRAPH_REPO=... .
This script does NOT create GitHub forks or install system dependencies.
HELP
  exit 0
fi

command -v git >/dev/null || { echo 'git is required' >&2; exit 1; }
mkdir -p "$DEST"

clone_if_missing() {
  local repo="$1" name="$2"
  if [[ -e "$DEST/$name" ]]; then
    echo "Skipping existing $DEST/$name"
  else
    git clone --filter=blob:none --depth=1 "$repo" "$DEST/$name"
  fi
}

clone_if_missing "$ZED_REPO" zed
clone_if_missing "$CODEGRAPH_REPO" codegraph
{
  echo "Captured at: $(date -u +'%Y-%m-%dT%H:%M:%SZ')"
  git -C "$DEST/zed" rev-parse HEAD | sed 's/^/Zed commit: /'
  git -C "$DEST/codegraph" rev-parse HEAD | sed 's/^/CodeGraph commit: /'
  echo "Zed origin: $(git -C "$DEST/zed" remote get-url origin)"
  echo "CodeGraph origin: $(git -C "$DEST/codegraph" remote get-url origin)"
} > "$DEST/SOURCE_REVISIONS.txt"
cat "$DEST/SOURCE_REVISIONS.txt"
echo 'Review licenses, checkout/build requirements and decide persistence before editing code.'

#!/usr/bin/env bash
set -euo pipefail
root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
store=${BUD_AGENT_SOURCE_DIR:-"${XDG_DATA_HOME:-$HOME/.local/share}/bud/runtime-sources"}
tree=$(git -C "$root" rev-parse HEAD:vendor/bud-agent)
mkdir -p "$store"
git -C "$root" archive --format=tar.gz --prefix=runtime/ "$tree" > "$store/runtime-$tree.tar.gz"
(cd "$store"; sha256sum "runtime-$tree.tar.gz" > "runtime-$tree.tar.gz.sha256")
printf 'Archived vendored runtime tree %s in %s\n' "$tree" "$store"

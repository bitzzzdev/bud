#!/usr/bin/env bash
set -euo pipefail
root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
store=${BUD_OPENCODE_SOURCE_DIR:-"${XDG_DATA_HOME:-$HOME/.local/share}/bud/opencode-sources"}
tree=$(git -C "$root" rev-parse HEAD:vendor/opencode)
mkdir -p "$store"
git -C "$root" archive --format=tar.gz --prefix=opencode/ "$tree" > "$store/opencode-$tree.tar.gz"
(cd "$store"; sha256sum "opencode-$tree.tar.gz" > "opencode-$tree.tar.gz.sha256")
printf 'Archived vendored runtime tree %s in %s\n' "$tree" "$store"

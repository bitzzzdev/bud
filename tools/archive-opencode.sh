#!/usr/bin/env bash
set -euo pipefail
umask 077
root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
mapfile -t pin < "$root/opencode.lock"
tag=${pin[0]}
[[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Invalid OpenCode pin" >&2; exit 1; }
[[ "${pin[2]:-}" =~ ^[0-9a-f]{40}$ ]] || { echo "Missing BUD-maintained source commit" >&2; exit 1; }
store=${BUD_OPENCODE_SOURCE_DIR:-"${XDG_DATA_HOME:-$HOME/.local/share}/bud/opencode-sources"}
mkdir -p -- "$store"
store=$(cd -- "$store" && pwd)
temp=$(mktemp -d "$store/.fetch.XXXXXX")
trap 'rm -rf -- "$temp"' EXIT
git init --bare -q "$temp/upstream.git"
git -C "$temp/upstream.git" fetch --quiet --no-tags --depth=1 https://github.com/bitzzzdev/bud.git "${pin[2]}"
commit=$(git -C "$temp/upstream.git" rev-parse FETCH_HEAD)
test "$commit" = "${pin[2]}"
output="$store/$tag-$commit"
archive="opencode-$tag-source.tar.gz"
mkdir "$temp/files"
cp "$root/opencode.lock" "$temp/files/opencode.lock"
if [[ -d "$output" ]]; then
  cmp "$temp/files/opencode.lock" "$output/opencode.lock"
  (cd "$output"; sha256sum -c SOURCE-SHA256SUMS)
else
  git -C "$temp/upstream.git" archive --format=tar.gz --prefix="opencode-$tag/" "$commit" > "$temp/files/$archive"
  (cd "$temp/files"; sha256sum "$archive" opencode.lock > SOURCE-SHA256SUMS)
  mv -T -- "$temp/files" "$output"
fi
printf 'Archived OpenCode %s (%s) in %s\n' "$tag" "$commit" "$output"

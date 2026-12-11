#!/usr/bin/env bash
set -euo pipefail
umask 077
root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
mapfile -t pin < "$root/opencode.lock"
tag=${1:-"${pin[0]}"}
[[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Use a stable OpenCode tag such as v2.5.1" >&2; exit 1; }
mode=${2:-archive}
[[ "$mode" == archive || "$mode" == prepare ]] || { echo "Use archive or prepare" >&2; exit 1; }
if [[ "$mode" == archive && "$tag" != "${pin[0]}" ]]; then
  echo "Use prepare to archive a candidate version before changing the lock." >&2
  exit 1
fi
store=${BUD_OPENCODE_SOURCE_DIR:-"${XDG_DATA_HOME:-$HOME/.local/share}/bud/opencode-sources"}
mkdir -p -- "$store"
store=$(cd -- "$store" && pwd)
temp=$(mktemp -d "$store/.fetch.XXXXXX")
trap 'rm -rf -- "$temp"' EXIT
git init --bare -q "$temp/upstream.git"
git -C "$temp/upstream.git" fetch --quiet --no-tags --depth=1 https://github.com/anomalyco/opencode.git "refs/tags/$tag:refs/tags/$tag"
commit=$(git -C "$temp/upstream.git" rev-parse "refs/tags/$tag^{commit}")
if [[ "$tag" == "${pin[0]}" && "$commit" != "${pin[1]}" ]]; then
  echo "Upstream tag $tag no longer points to the pinned commit." >&2
  exit 1
fi
output="$store/$tag"
archive="opencode-$tag-source.tar.gz"
mkdir "$temp/files"
printf '%s\n' "$tag" "$commit" > "$temp/files/opencode.lock"
if [[ -d "$output" ]]; then
  cmp "$temp/files/opencode.lock" "$output/opencode.lock"
  (cd "$output"; sha256sum -c SOURCE-SHA256SUMS)
else
  git -C "$temp/upstream.git" archive --format=tar.gz --prefix="opencode-$tag/" "$commit" > "$temp/files/$archive"
  (cd "$temp/files"; sha256sum "$archive" opencode.lock > SOURCE-SHA256SUMS)
  mv -T -- "$temp/files" "$output"
fi
if [[ "$mode" == prepare && "$tag" != "${pin[0]}" ]]; then
  lock=$(mktemp "$root/.opencode-lock.XXXXXX")
  cp -- "$output/opencode.lock" "$lock"
  chmod 644 "$lock"
  mv -- "$lock" "$root/opencode.lock"
fi
printf 'Archived OpenCode %s (%s) in %s\n' "$tag" "$commit" "$output"

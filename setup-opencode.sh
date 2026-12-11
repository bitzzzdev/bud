#!/usr/bin/env bash
set -euo pipefail
umask 077
root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
IFS= read -r version < "$root/opencode.lock"
[[ "$version" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Invalid OpenCode version lock" >&2; exit 1; }
if [[ ${1:-} == --source && $# == 2 ]]; then
  exec bash "$root/tools/build-opencode.sh" "$2" "${BUD_OPENCODE_BIN:-$HOME/.local/bin/opencode}"
fi
if [[ $# != 0 ]]; then
  echo "Usage: setup-opencode.sh [--source SOURCE_CHECKOUT]" >&2
  exit 2
fi
case "$(uname -m)" in
  x86_64) platform=x64-baseline ;;
  aarch64|arm64) platform=arm64 ;;
  *) printf 'The pinned OpenCode release has no Linux archive for this architecture.\n' >&2; exit 1 ;;
esac
asset="opencode-linux-$platform.tar.gz"
archive_url="https://github.com/anomalyco/opencode/releases/download/$version"
destination=${BUD_OPENCODE_BIN:-"$HOME/.local/bin/opencode"}
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
download() {
    curl --proto '=https' --fail --silent --show-error --location "$archive_url/$1" -o "$scratch/$1"
}
download "$asset"
download SHA256SUMS
(
  cd "$scratch"
  awk -v asset="$asset" '$2 == asset || $2 == "*" asset {print}' SHA256SUMS | sha256sum -c -
  tar -xOf "$asset" opencode > opencode
  chmod 700 opencode
  actual_version=$(./opencode --version)
  if [[ "$actual_version" != "opencode $version" ]]; then
      printf 'Expected OpenCode %s. The executable reported %s.\n' "$version" "$actual_version" >&2
      exit 1
  fi
)
install -d "$(dirname "$destination")"
install -m 755 "$scratch/opencode" "$destination.new"
mv -- "$destination.new" "$destination"
printf 'Installed OpenCode %s at %s\n' "$version" "$destination"

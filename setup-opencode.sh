#!/usr/bin/env bash
set -euo pipefail
umask 077
root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
IFS= read -r version < "$root/opencode.lock"
[[ "$version" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Invalid OpenCode version lock" >&2; exit 1; }
if [[ ${1:-} == --source && $# == 1 ]]; then
  exec bash "$root/tools/build-opencode.sh" "${BUD_OPENCODE_BIN:-$HOME/.local/bin/bud-opencode}"
fi
release=
if [[ ${1:-} == --release && $# == 2 && $2 =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-[A-Za-z0-9]+([.-][A-Za-z0-9]+)*)?$ ]]; then
  release=$2
elif [[ $# != 0 ]]; then
  echo "Usage: setup-opencode.sh [--source | --release BUD_TAG]" >&2
  exit 2
fi
case "$(uname -m)" in
  x86_64) platform=x64-baseline; arch=x86_64 ;;
  aarch64|arm64) platform=arm64; arch=aarch64 ;;
  *) printf 'The pinned OpenCode release has no Linux archive for this architecture.\n' >&2; exit 1 ;;
esac
asset="opencode-linux-$platform.tar.gz"
archive_url="https://github.com/anomalyco/opencode/releases/download/$version"
checksum=SHA256SUMS
member=opencode
if [[ -n "$release" ]]; then
  asset="bud-opencode-linux-$arch.tar.gz"
  archive_url="https://github.com/bitzzzdev/bud/releases/download/$release"
  checksum="$asset.sha256"
  member=bud-opencode
fi
destination=${BUD_OPENCODE_BIN:-"$HOME/.local/bin/bud-opencode"}
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
download() {
    curl --proto '=https' --fail --silent --show-error --location "$archive_url/$1" -o "$scratch/$1"
}
download "$asset"
download "$checksum"
(
  cd "$scratch"
  awk -v asset="$asset" '$2 == asset || $2 == "*" asset {print}' "$checksum" | sha256sum -c -
  tar -xOf "$asset" "$member" > opencode
  chmod 700 opencode
  actual_version=$(./opencode --version)
  if [[ "${actual_version##* }" != "$version" ]]; then
      printf 'Expected OpenCode %s. The executable reported %s.\n' "$version" "$actual_version" >&2
      exit 1
  fi
  if [[ -n "$release" ]]; then
      ./opencode --help | grep -F 'BUD runtime command line interface' >/dev/null
  fi
)
install -d "$(dirname "$destination")"
install -m 755 "$scratch/opencode" "$destination.new"
mv -- "$destination.new" "$destination"
printf 'Installed BUD runtime %s at %s\n' "${release:-$version}" "$destination"

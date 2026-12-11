#!/usr/bin/env bash
set -euo pipefail
root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
mapfile -t pin < "$root/opencode.lock"
if [[ $# != 2 || ! "${pin[0]:-}" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ || ! "${pin[2]:-}" =~ ^[0-9a-f]{40}$ ]]; then
  echo "Usage: tools/build-opencode.sh SOURCE_CHECKOUT OUTPUT_BINARY" >&2
  exit 2
fi
source=$(cd -- "$1" && pwd)
output=$(realpath -m -- "$2")
actual=$(git -C "$source" rev-parse HEAD)
if [[ "$actual" != "${pin[2]}" ]]; then
  printf 'Expected BUD OpenCode source commit %s, found %s.\n' "${pin[2]}" "$actual" >&2
  exit 1
fi
if [[ -n $(git -C "$source" status --porcelain) ]]; then
  echo "Use a clean OpenCode source checkout." >&2
  exit 1
fi
bun_version=$(sed -n 's/^[[:space:]]*"packageManager": "bun@\([^"]*\)".*/\1/p' "$source/package.json")
if [[ -z "$bun_version" || "$(bun --version)" != "$bun_version" ]]; then
  printf 'The pinned OpenCode source requires Bun %s.\n' "$bun_version" >&2
  exit 1
fi
case "$(uname -m)" in
  x86_64) target=linux-x64-baseline ;;
  aarch64|arm64) target=linux-arm64 ;;
  *) echo "The source build supports Linux x86_64 and ARM64." >&2; exit 1 ;;
esac
[[ "$(uname -s)" == Linux ]] || { echo "Use a Linux build host." >&2; exit 1; }
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
(
  cd "$source"
  bun install --frozen-lockfile
  cd packages/cli
  OPENCODE_VERSION="${pin[0]#v}" OPENCODE_TARGET="$target" \
    bun run script/build.ts --skip-install "--outdir=$scratch/dist"
)
binary="$scratch/dist/opencode-$target/bin/opencode"
[[ "$("$binary" --version)" == "opencode ${pin[0]}" ]]
install -D -m 755 "$binary" "$output"
printf 'Built OpenCode %s from BUD source %s\n' "${pin[0]}" "${pin[2]}"

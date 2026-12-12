#!/usr/bin/env bash
set -euo pipefail
root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
mapfile -t pin < "$root/agent.lock"
if [[ $# != 1 || ! "${pin[0]:-}" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "Usage: tools/build-agent.sh OUTPUT_BINARY" >&2
  exit 2
fi
source="$root/vendor/bud-agent"
output=$(realpath -m -- "$1")
tree=$(git -C "$root" rev-parse HEAD:vendor/bud-agent)
if [[ -n $(git -C "$root" status --porcelain -- vendor/bud-agent) ]]; then
  echo "Commit BUD Agent source changes before building." >&2
  exit 1
fi
bun_version=$(sed -n 's/^[[:space:]]*"packageManager": "bun@\([^"]*\)".*/\1/p' "$source/package.json")
if [[ -z "$bun_version" || "$(bun --version)" != "$bun_version" ]]; then
  printf 'The pinned BUD Agent source requires Bun %s.\n' "$bun_version" >&2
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
binary="$scratch/dist/cli-$target/bin/opencode"
actual_version=$("$binary" --version)
[[ "$actual_version" == "bud-agent ${pin[0]}" ]]
"$binary" --help | grep -F "BUD runtime command line interface"
install -D -m 755 "$binary" "$output.new"
mv -- "$output.new" "$output"
printf 'Built BUD Agent %s from BUD source %s\n' "${pin[0]}" "$tree"

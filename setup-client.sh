#!/usr/bin/env bash
set -euo pipefail
umask 077
repo=bitzzzdev/bud
ref=${BUD_REF:-dev}
root=${BUD_CLIENT_DIR:-"$HOME/.local/share/bud-client"}
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)

if [[ -n ${TERMUX_VERSION:-} ]] && { ! command -v python3 >/dev/null || ! command -v ssh >/dev/null; }; then
    pkg install -y python openssh curl
fi
for tool in python3 ssh; do
    command -v "$tool" >/dev/null || { echo "Install $tool first." >&2; exit 1; }
done
mkdir -p "$root"
temporary=$(mktemp -d "$root/download.XXXXXX")
trap 'find "$temporary" -depth -delete' EXIT
fetch_file() {
    local path=$1 output=$2
    if [[ -f "$here/$path" ]]; then
        cp -- "$here/$path" "$output"
    elif command -v gh >/dev/null && gh auth status >/dev/null 2>&1; then
        gh api --method GET "repos/$repo/contents/$path" -f "ref=$ref" -H 'Accept: application/vnd.github.raw+json' > "$output"
    else
        curl -fsSL --proto '=https' "https://raw.githubusercontent.com/$repo/$ref/$path" -o "$output"
    fi
}
fetch_file tools/bud-connect.py "$temporary/bud-connect.py"
fetch_file LICENSE "$temporary/LICENSE"
fetch_file CONTRIBUTIONS.md "$temporary/CONTRIBUTIONS.md"
python3 -c 'import ast,pathlib,sys; ast.parse(pathlib.Path(sys.argv[1]).read_bytes())' "$temporary/bud-connect.py"
install -m 600 "$temporary/bud-connect.py" "$temporary/LICENSE" "$temporary/CONTRIBUTIONS.md" "$root/"
printf 'BUD client installed. Open http://127.0.0.1:3211 on this device.\n'
if [[ ${1:-} != --install-only ]]; then
    python3 "$root/bud-connect.py"
fi

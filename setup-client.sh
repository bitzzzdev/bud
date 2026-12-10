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
if [[ -f "$here/tools/bud-connect.py" ]]; then
    connector="$here/tools/bud-connect.py"
else
    temporary=$(mktemp "$root/connector.XXXXXX")
    trap 'rm -- "$temporary"' EXIT
    if command -v gh >/dev/null && gh auth status >/dev/null 2>&1; then
        gh api --method GET "repos/$repo/contents/tools/bud-connect.py" -f "ref=$ref" -H 'Accept: application/vnd.github.raw+json' > "$temporary"
    else
        curl -fsSL --proto '=https' "https://raw.githubusercontent.com/$repo/$ref/tools/bud-connect.py" -o "$temporary"
    fi
    connector="$temporary"
fi
python3 -c 'import ast,pathlib,sys; ast.parse(pathlib.Path(sys.argv[1]).read_bytes())' "$connector"
install -m 600 "$connector" "$root/bud-connect.py"
printf 'BUD client installed. Open http://127.0.0.1:3211 after starting it.\n'
if [[ ${1:-} != --install-only ]]; then
    python3 "$root/bud-connect.py"
fi

#!/usr/bin/env bash
set -euo pipefail
umask 077
repo=bitzzzdev/bud
version=${BUD_VERSION:-latest}
root=${BUD_HOME:-"$HOME/.local/share/bud"}
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)

die() { printf '%s\n' "$*" >&2; exit 1; }
[[ $(uname -s) == Linux ]] || die 'The VPS installer requires Linux.'
case $(uname -m) in
    x86_64|amd64) arch=x86_64 ;;
    aarch64|arm64) arch=aarch64 ;;
    *) arch= ;;
esac
[[ $version == latest || $version =~ ^v[0-9]+\.[0-9]+\.[0-9]+([.-][A-Za-z0-9.-]+)?$ ]] || die 'BUD_VERSION must be latest or a release tag such as v0.2.0.'
for tool in openssl docker tmux curl tar sha256sum python3; do
    command -v "$tool" >/dev/null || die "Install $tool first."
done
docker compose version >/dev/null
mkdir -p "$root"
root=$(cd -- "$root" && pwd -P)
# A distinct, private directory keeps unrelated shell files and sessions out of scope.
[[ -O $root && $root != / && $root != "$HOME" ]] || die 'Choose a dedicated BUD_HOME directory you own.'
chmod 700 "$root"
scratch=$(mktemp -d)
trap 'find "$scratch" -depth -delete' EXIT

download_asset() {
    local file=$1
    if command -v gh >/dev/null && gh auth status >/dev/null 2>&1; then
        local args=()
        [[ $version == latest ]] || args+=("$version")
        gh release download "${args[@]}" --repo "$repo" --pattern "$file" --output "$scratch/$file" 2>"$scratch/gh-error" && return
    fi
    local location=$version code
    if [[ $version == latest ]]; then location=latest/download; else location="download/$version"; fi
    code=$(curl -sSL --proto '=https' -w '%{http_code}' -o "$scratch/$file" "https://github.com/$repo/releases/$location/$file") || return 1
    [[ $code == 200 ]] && return 0
    if [[ $code == 404 ]]; then return 4; fi
    return 1
}

install_release() {
    local archive="bud-linux-$arch.tar.gz"
    [[ -n $arch ]] || return 4
    download_asset "$archive" || return "$?"
    download_asset "$archive.sha256" || die 'Release archive exists but its checksum could not be obtained.'
    local expected actual
    read -r expected _ < "$scratch/$archive.sha256"
    [[ $expected =~ ^[0-9a-f]{64}$ ]] || die 'Malformed release checksum.'
    actual=$(sha256sum "$scratch/$archive")
    [[ ${actual%% *} == "$expected" ]] || die 'Release checksum mismatch.'
    mkdir "$scratch/release"
    for member in bud desk.example.toml compose.yaml; do
        tar -xOzf "$scratch/$archive" "$member" > "$scratch/release/$member" || die "Missing release member: $member"
    done
    chmod 700 "$scratch/release/bud"
    payload="$scratch/release"
}

build_source() {
    command -v cargo >/dev/null || die 'No matching release. Install stable Rust with Cargo and rerun.'
    local source="$here"
    if [[ ! -f "$source/Cargo.toml" || $version != latest ]]; then
        local ref=$version
        [[ $version != latest ]] || ref=dev
        source="$scratch/source"
        if command -v gh >/dev/null && gh auth status >/dev/null 2>&1; then
            gh repo clone "$repo" "$source" -- --branch "$ref" --depth 1
        else
            git clone --branch "$ref" --depth 1 "https://github.com/$repo.git" "$source"
        fi
    fi
    cargo build --locked --release --manifest-path "$source/Cargo.toml" --target-dir "$scratch/target"
    mkdir "$scratch/built"
    install -m 700 "$scratch/target/release/bud" "$scratch/built/bud"
    install -m 600 "$source/desk.example.toml" "$scratch/built/desk.example.toml"
    install -m 600 "$source/deploy/compose.yaml" "$scratch/built/compose.yaml"
    payload="$scratch/built"
}

if install_release; then
    printf 'Verified Linux %s release.\n' "$arch"
else
    result=$?
    [[ $result == 4 ]] || die 'Release download failed. Check GitHub authentication or connectivity.'
    printf 'Matching release unavailable. Building from source.\n'
    build_source
fi

mkdir -p "$root/workspaces" "$root/projects"
if [[ ! -f "$root/desk.toml" ]]; then
    read -r -p 'Owner email: ' owner </dev/tty
    [[ $owner =~ ^[^[:space:]]+@[^[:space:]]+\.[^[:space:]]+$ ]] || die 'Enter a valid email address.'
    python3 - "$payload/desk.example.toml" "$root/desk.toml" "$owner" "$root" <<'PY'
import json, pathlib, sys
template, dest, email, root = sys.argv[1:]
quote = lambda s: json.dumps(s, ensure_ascii=False)
text = pathlib.Path(template).read_text().replace('"owner@example.com"', quote(email))
text = text.replace('# project_root = "/srv/bud-projects"', 'project_root = ' + quote(root + '/projects'))
text = text.replace('"/var/lib/vps-agent-worker/workspaces"', quote(root + '/workspaces'))
with open(dest, "x") as file:
    file.write(text)
PY
fi
if [[ ! -f "$root/runtime.env" ]]; then
    read -r -s -p 'BUD password (12 characters minimum): ' password </dev/tty
    printf '\n'
    read -r -s -p 'Confirm password: ' confirmation </dev/tty
    printf '\n'
    [[ $password == "$confirmation" ]] || die 'Passwords did not match.'
    hash=$(printf '%s' "$password" | "$payload/bud" hash-password) || die 'Could not create password hash.'
    unset password confirmation
    database_password=$(openssl rand -hex 32)
    key=$(openssl rand -hex 32)
    {
        printf 'POSTGRES_PASSWORD=%s\n' "$database_password"
        printf 'DATABASE_URL=postgresql://vpsdesk:%s@127.0.0.1:5432/vpsdesk\n' "$database_password"
        printf 'BUD_SETTINGS_KEY=%s\n' "$key"
        printf "DESK_PASSWORD_HASH='%s'\n" "$hash"
    } > "$root/runtime.env.new"
    mv -- "$root/runtime.env.new" "$root/runtime.env"
    unset key hash database_password
fi
chmod 600 "$root/runtime.env" "$root/desk.toml"
install -m 700 "$payload/bud" "$root/bud.new"
mv -- "$root/bud.new" "$root/bud"
install -m 600 "$payload/compose.yaml" "$root/compose.yaml"
cd -- "$root"
socket="bud-$(printf %s "$root" | sha256sum | cut -c1-12)"
docker compose --project-name bud --env-file runtime.env -f compose.yaml up -d --wait
if tmux -L "$socket" has-session -t =web 2>/dev/null; then
    tmux -L "$socket" kill-session -t =web
fi
if tmux -L "$socket" has-session -t =worker 2>/dev/null; then
    tmux -L "$socket" kill-session -t =worker
fi
tmux -L "$socket" new-session -d -s web -c "$root" 'set -a; . ./runtime.env; set +a; exec ./bud web'
for attempt in {1..30}; do
    if curl -fsS --max-time 2 http://127.0.0.1:3210/ -o /dev/null; then break; fi
    sleep 1
done
curl -fsS --max-time 2 http://127.0.0.1:3210/ -o /dev/null || die 'BUD web did not start. Check the configured bind and tmux logs.'
tmux -L "$socket" new-session -d -s worker -c "$root" 'set -a; . ./runtime.env; set +a; exec ./bud worker'
printf 'BUD is listening on the VPS at http://127.0.0.1:3210. Use setup-client.sh on your device.\n'

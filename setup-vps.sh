#!/usr/bin/env bash
set -euo pipefail
umask 077
repo=bitzzzdev/bud
version=${BUD_VERSION:-latest}
minimum_latest=0.4.3
build_from_source=${BUD_BUILD_FROM_SOURCE:-0}
root=${BUD_HOME:-"$HOME/.local/share/bud"}
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)

die() { printf '%s\n' "$*" >&2; exit 1; }
[[ $(uname -s) == Linux ]] || die 'The VPS installer requires Linux.'
case $(uname -m) in
    x86_64|amd64) arch=x86_64 ;;
    aarch64|arm64) arch=aarch64 ;;
    i686) arch=i686 ;;
    armv7l|armv8l)
        if [[ -e /lib/ld-linux-armhf.so.3 ]]; then arch=armv7
        elif [[ -e /lib/ld-linux.so.3 ]]; then arch=armv5te
        else arch=; fi ;;
    armv5tel|armv6l)
        if [[ -e /lib/ld-linux.so.3 ]]; then arch=armv5te; else arch=; fi ;;
    ppc|powerpc) arch=powerpc ;;
    ppc64|powerpc64) arch=powerpc64 ;;
    ppc64le|ppc64el|powerpc64le) arch=powerpc64le ;;
    riscv64) arch=riscv64 ;;
    s390x) arch=s390x ;;
    sparc64) arch=sparc64 ;;
    *) arch= ;;
esac
[[ $version == latest || $version =~ ^v[0-9]+\.[0-9]+\.[0-9]+([.-][A-Za-z0-9.-]+)?$ ]] || die 'BUD_VERSION must be latest or a release tag such as v0.4.0.'
[[ $build_from_source == 0 || $build_from_source == 1 ]] || die 'BUD_BUILD_FROM_SOURCE must be 0 or 1.'
for tool in openssl tmux curl tar sha256sum python3; do
    command -v "$tool" >/dev/null || die "Install $tool first."
done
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
    if [[ $version == latest ]]; then
        local release_version lowest
        release_version=$(tar -xOzf "$scratch/$archive" bud-version 2>/dev/null) || release_version=
        if [[ ! $release_version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
            printf 'Latest release predates this installer.\n'
            return 4
        fi
        lowest=$(printf '%s\n' "$minimum_latest" "$release_version" | sort -V | head -n 1)
        if [[ $lowest != "$minimum_latest" ]]; then
            printf 'Latest release predates this installer.\n'
            return 4
        fi
    fi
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
    if [[ $build_from_source != 1 ]]; then
        die "No compatible BUD release asset for ${arch:-$(uname -m)} ($version). For this private repository, check gh auth status and repository access. Set BUD_BUILD_FROM_SOURCE=1 to allow a source build."
    fi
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
import shutil
bwrap = shutil.which("bwrap")
if bwrap and '# [native]' in text:
    text = text.replace('# [native]\n# bubblewrap = "/usr/bin/bwrap"', '[native]\nbubblewrap = ' + quote(bwrap))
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
    key=$(openssl rand -hex 32)
    if [[ -n ${BUD_DATABASE_URL:-} ]]; then
        database_url=$BUD_DATABASE_URL
        database_mode=external
    else
        database_mode=native
        database_url=$(python3 - "$root" "$(id -un)" <<'PYPG'
from urllib.parse import urlencode, quote
import sys
print("postgresql:///postgres?" + urlencode({"host": sys.argv[1] + "/pgsocket", "user": sys.argv[2]}, quote_via=quote))
PYPG
)
    fi
    {
        printf 'BUD_POSTGRES_MODE=%s\n' "$database_mode"
        printf 'DATABASE_URL=%q\n' "$database_url"
        printf 'BUD_SETTINGS_KEY=%s\n' "$key"
        printf "DESK_PASSWORD_HASH='%s'\n" "$hash"
    } > "$root/runtime.env.new"
    mv -- "$root/runtime.env.new" "$root/runtime.env"
    unset key hash database_url
fi
chmod 600 "$root/runtime.env" "$root/desk.toml"
install -m 700 "$payload/bud" "$root/bud.new"
mv -- "$root/bud.new" "$root/bud"
install -m 600 "$payload/compose.yaml" "$root/compose.yaml"
cd -- "$root"
socket="bud-$(printf %s "$root" | sha256sum | cut -c1-12)"
mode=$(sed -n 's/^BUD_POSTGRES_MODE=//p' runtime.env)
case "$mode" in
    native)
        [[ $(id -u) != 0 ]] || die 'Run BUD as an unprivileged user. PostgreSQL does not run as root.'
        pgbin=${BUD_PG_BIN:-}
        if [[ -z $pgbin ]] && command -v pg_config >/dev/null; then pgbin=$(pg_config --bindir); fi
        if [[ -z $pgbin ]] && command -v pg_ctl >/dev/null; then pgbin=$(dirname -- "$(command -v pg_ctl)"); fi
        [[ -n $pgbin && -x "$pgbin/pg_ctl" && -x "$pgbin/initdb" ]] ||
            die 'Install the PostgreSQL server tools or set BUD_PG_BIN to their directory.'
        mkdir -p pgsocket
        chmod 700 pgsocket
        if [[ ! -f pgdata/PG_VERSION ]]; then
            "$pgbin/initdb" -D "$root/pgdata" --auth-local=peer --auth-host=reject --no-instructions
            python3 - "$root" <<'PYPG'
import pathlib, sys
root = pathlib.Path(sys.argv[1])
socket = str(root / "pgsocket").replace("\\", "\\\\").replace("'", "''")
with (root / "pgdata" / "postgresql.conf").open("a") as config:
    config.write("\nlisten_addresses = ''\nunix_socket_permissions = 0700\nunix_socket_directories = '" + socket + "'\n")
PYPG
        fi
        if ! "$pgbin/pg_ctl" status -D "$root/pgdata" >/dev/null; then
            "$pgbin/pg_ctl" start -D "$root/pgdata" -l "$root/postgres.log" -w
        fi
        ;;
    external) ;;
    "")
        if grep -q '^POSTGRES_PASSWORD=' runtime.env; then
            command -v docker >/dev/null || die 'This existing installation uses a Docker PostgreSQL database. Start it or migrate its data to a native database.'
            docker compose --project-name bud --env-file runtime.env -f compose.yaml up -d --wait
        fi
        ;;
    *) die 'Invalid BUD_POSTGRES_MODE in runtime.env.' ;;
esac
if tmux -L "$socket" has-session -t =web 2>/dev/null; then
    tmux -L "$socket" kill-session -t =web
fi
if tmux -L "$socket" has-session -t =worker 2>/dev/null; then
    tmux -L "$socket" kill-session -t =worker
fi
start_service() {
    local service=$1 marker=$2
    local logfile="$root/$service.log"
    : > "$logfile"
    chmod 600 "$logfile"
    tmux -L "$socket" new-session -d -s "$service" -c "$root" bash -c '
        exec >> "$1" 2>&1
        set -e
        set -a
        . ./runtime.env
        set +a
        export DESK_CONFIG="$PWD/desk.toml"
        exec ./bud "$2"
    ' bud-start "$logfile" "$service" || die "Could not launch BUD $service. See $logfile."

    for attempt in {1..30}; do
        if ! tmux -L "$socket" has-session -t "=$service" 2>/dev/null; then
            die "BUD $service exited during startup. See $logfile."
        fi
        if grep -qF "$marker" "$logfile"; then
            return
        fi
        sleep 1
    done
    die "BUD $service did not become ready. See $logfile."
}

start_service web 'Web API listening on '
start_service worker 'Commander worker started'
grep -m 1 '^Web API listening on ' "$root/web.log"
printf 'BUD is ready. Use setup-client.sh on your device. Logs are in %s.\n' "$root"

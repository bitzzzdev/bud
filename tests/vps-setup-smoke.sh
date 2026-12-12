#!/usr/bin/env bash
set -euo pipefail
umask 077
arch=$1
fixture=$(mktemp -d)
export BUD_HOME="$fixture/install"
export BUD_RELEASE_DIR="$fixture/archives"
export BUD_VERSION="v$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -1)"
socket="bud-$(printf '%s' "$BUD_HOME" | sha256sum | cut -c1-12)"
cleanup() {
    local status=$?
    if [[ $status != 0 ]]; then
        for logfile in "$BUD_HOME"/*.log; do [[ ! -f $logfile ]] || tail -n 35 "$logfile"; done
    fi
    tmux -L "$socket" kill-server 2>/dev/null || true
    if [[ -e "$BUD_HOME/pgdata/postmaster.pid" ]]; then
        "$(pg_config --bindir)/pg_ctl" -D "$BUD_HOME/pgdata" -m fast -w stop
    fi
    find "$fixture" -depth -delete
}
trap cleanup EXIT
mkdir -p "$BUD_HOME" "$BUD_RELEASE_DIR" "$fixture/package"
cp target/release/bud desk.example.toml deploy/compose.yaml "$fixture/package/"
printf '%s\n' "${BUD_VERSION#v}" > "$fixture/package/bud-version"
touch "$fixture/package/bud-agent-required"
tar -C "$fixture/package" -czf "$BUD_RELEASE_DIR/bud-linux-$arch.tar.gz" bud desk.example.toml compose.yaml bud-version bud-agent-required
cp "$RUNNER_TEMP/runtime-release/bud-agent-linux-$arch.tar.gz" "$BUD_RELEASE_DIR/"
(cd "$BUD_RELEASE_DIR"; for file in *.tar.gz; do sha256sum "$file" > "$file.sha256"; done)
port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
sed -e "s/127.0.0.1:3210/127.0.0.1:$port/g" \
    -e "s|/var/lib/vps-agent-worker/workspaces|$BUD_HOME/workspaces|g" desk.example.toml > "$BUD_HOME/desk.toml"
hash=$(printf '%s' fixture-install-password | target/release/bud hash-password)
{
    printf 'BUD_POSTGRES_MODE=native\n'
    printf 'DATABASE_URL=%q\n' "host=$BUD_HOME/pgsocket dbname=postgres user=$(id -un)"
    printf "DESK_PASSWORD_HASH='%s'\n" "$hash"
    printf 'BUD_SETTINGS_KEY=%s\n' "$(openssl rand -hex 32)"
} > "$BUD_HOME/runtime.env"
bash setup-vps.sh
test -x "$BUD_HOME/bud-agent"
"$BUD_HOME/bud-agent" --version | grep -F 'bud-agent v'
curl -fsS "http://127.0.0.1:$port/" -o /dev/null
capabilities=$(curl -fsS "http://127.0.0.1:$port/capabilities")
[[ $capabilities == '{"tui":true,"web":true}' || $capabilities == '{"web":true,"tui":true}' ]]
config_checksum=$(sha256sum "$BUD_HOME/desk.toml" "$BUD_HOME/managed-agent.env")
bash setup-vps.sh
[[ $config_checksum == "$(sha256sum "$BUD_HOME/desk.toml" "$BUD_HOME/managed-agent.env")" ]]
curl -fsS "http://127.0.0.1:$port/" -o /dev/null

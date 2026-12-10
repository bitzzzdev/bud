# VPS Agent Desk

A Rust web API and background commander for running model-assisted work on a VPS. Sign in from a phone or desktop, choose a model, and submit a prompt. The browser can disconnect after submission. PostgreSQL persists the run and the worker keeps executing on the server.

## Run lifecycle

The API queues a run and immediately returns its ID. A separate worker claims it. The commander either answers directly or delegates one task using function calling. An OpenAI-compatible worker can handle text analysis. A Codex task waits for the owner to confirm the instruction, then starts the configured Codex CLI in a fresh workspace. The commander may summarize the result. The browser reconnects to the activity log using Server-Sent Events, and displays Codex command text, captured output, and exit codes. Workspaces are retained on the VPS under the configured root.

The database coordinates approvals and cancellation across devices. A cancelled run stops its local Codex process group and any pending API request is dropped. An external provider may still finish a request it already accepted. After a worker interruption, queued and approved runs remain eligible to start. Executions already in progress are marked interrupted for review. The worker handles one run at a time.

## Local setup

Install a current stable Rust toolchain, PostgreSQL 17 or Docker with Compose, and optionally the Codex CLI.

1. Run `cargo build --locked --release`.
2. Set up a local database or use the included Compose file. Create an owner-readable `deploy/.env` with a random `POSTGRES_PASSWORD` and run `docker compose --env-file deploy/.env -f deploy/compose.yaml up -d`.
3. Copy `desk.example.toml` to `desk.toml`. Set your email and an absolute, writable workspace path.
4. In Bash, run the following to generate a password hash without echoing the password.

   ```bash
   read -r -s -p 'Desk password: ' desk_password
   printf '\n'
   printf '%s' "$desk_password" | target/release/vps-agent-desk hash-password
   unset desk_password
   ```

5. Export `DESK_PASSWORD_HASH` with that Argon2id hash and `DATABASE_URL` with your loopback connection string. Export provider API keys such as `KILO_API_KEY` or `OPENAI_API_KEY` on the server. Keep those values outside Git.

   ```sh
   target/release/vps-agent-desk web
   # In another terminal with DATABASE_URL and the provider keys set:
   target/release/vps-agent-desk worker
   ```

6. Open `http://127.0.0.1:3210` and sign in. Kilo model discovery can work without a key. Inference depends on the provider's account, model, and rate limits. Select a tool-capable model to delegate if workers are enabled.

## Deploy to a Linux VPS

1. Point a DNS name at the VPS and install Caddy, Docker with Compose, and the compiled binary at `/usr/local/bin/vps-agent-desk`.
2. Start PostgreSQL with the Compose file using a private deployment directory and a strong database password. PostgreSQL and the Rust API are bound to loopback. Keep database connections on the VPS, as the sample connection uses a local plaintext transport. Expose HTTPS through Caddy, and preserve its automatic certificate management.
3. Create dedicated, unprivileged system users `vps-agent-web` and `vps-agent-worker`. Install the example config as `/etc/vps-agent-desk/desk.toml`. Set `origin` to your exact HTTPS origin, with no trailing slash. Leave the loopback `bind` unchanged unless the proxy upstream is updated too.
4. Create root-readable `/etc/vps-agent-desk/web.env` with `DATABASE_URL`, `DESK_PASSWORD_HASH` and the provider keys for catalog access. Create root-readable `worker.env` in the same directory with `DATABASE_URL` and the keys used for commander and text-worker inference. Quote the hash so that its dollar signs are preserved. For example, set `DESK_PASSWORD_HASH='$argon2id$…'`. The worker does not need the owner password hash.
5. Install the two service unit files into `/etc/systemd/system/`. Run `systemctl daemon-reload` and `systemctl enable --now vps-agent-web vps-agent-worker`. Install the Caddy configuration with your DNS name and reload Caddy. Review logs with `journalctl -u vps-agent-web -u vps-agent-worker`.
6. Sign in over HTTPS. Submit a run, disconnect, then sign in from another device to reopen it. Back up the PostgreSQL volume and any workspaces you want to retain.

### Worker setup

Enable `[openai_worker]` only when the provider and model in that block are available for inference. The text worker receives the delegated prompt through a provider client. The commander sends worker summaries back to the selected commander provider.

Enable `[codex]` after installing Bubblewrap, a standalone Codex CLI binary that supports the configured flags, and authenticating it under the dedicated worker account. Keep its login and home separate from your own. Create the configured Codex home and use a Linux host that allows unprivileged Bubblewrap namespaces. Set `binary` to the actual Codex executable, since package manager wrapper scripts may rely on files outside the sandbox mounts. The app clears the child environment and starts Bubblewrap with a dedicated process namespace and a filesystem containing a fresh workspace, the Codex home, runtime files and certificate/DNS configuration. The CLI can reach its provider. Its own workspace-write sandbox disables network access for model shell commands. The process does not receive the web password hash or provider API keys via the command line or inherited environment. Each approval is tied to one stored task. Use the same worker account only for this application's work, with no sudo or unrelated credentials, and inspect the workspace before moving results into another project. The dedicated Codex home contains the CLI’s own authentication. Keep it out of the workspaces and verify the installed CLI’s sandbox behavior before enabling the adapter. Run work from untrusted users on separately isolated infrastructure.

The app is a single-owner service. It uses an Argon2id password hash, persistent sign-in throttling, server-side sessions, and secure cookies under HTTPS. Keep provider configuration server-side. Worker prompts, transcripts and workspaces may contain private project data. Treat database and workspace backups accordingly.

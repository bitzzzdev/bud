# BUD runtime migration to OpenCode

**Status** Incremental migration. The existing BUD executable remains the rollback path.

## Repository audit

The audit covered BUD's tracked Rust modules, database schema, static frontend, Python clients, installers, systemd units, reverse proxy configuration, and release/test workflows. The working tree already contains the parallel-project scheduler and sidebar changes. Those changes are part of the migration baseline.

| BUD area | Existing implementation | Migration owner |
| --- | --- | --- |
| HTTP and authentication | `web.rs`, Argon2id, PostgreSQL-backed sessions, sign-in throttling, origin checks, SSE and terminal endpoints | BUD |
| Queue and remote clients | `worker.rs`, database state transitions, project validation, tmux setup, SSH connector, CLI task client | BUD |
| Project edit and check loop | `native.rs`, provider tool schema, checkpoints, tool history, verification and recovery | OpenCode; preserve the old runs during transition |
| Providers and models | `provider.rs`, encrypted settings, Kilo model migrations and provider-specific effort | OpenCode for new runs. BUD keeps existing values and does not copy credentials implicitly |
| Skills, advisers, and review | Local text/room skills, archives and repository sources, custom/direct/background advisers, registered checks and command review | OpenCode for execution; explicit migration for BUD-only room and review policies |
| Artifacts | GitHub release URLs, SHA-256 verification and isolated staging | BUD |
| Sessions | PostgreSQL run/event/checkpoint tables; browser thread, resume and cancellation | OpenCode conversation state; BUD job, owner, project and session reference |
| User interfaces | Embedded HTML/CSS/JS, terminal tabs, browser settings, status trail; upstream Codex legacy adapter | BUD management UI and upstream OpenCode coding clients |
| Delivery | Native PostgreSQL installer, optional Compose, systemd/Caddy, multi-architecture Actions and browser fixtures | BUD |

## Pinned upstream contracts

The latest non-prerelease checked on December 11, 2026 was [v2.5.1](https://github.com/anomalyco/opencode/releases/tag/v2.5.1), commit `d98c6c183c72d0f9aa66108721b2a27c04936df2`. The release publishes `SHA256SUMS` and Linux x86_64 and ARM64 builds. Verify the published archive checksum before installation. The BUD release matrix contains additional architectures without matching upstream binaries.

- Headless process: `opencode serve --hostname 127.0.0.1 --port PORT`. The pinned executable documents TUI attachment as `opencode --server URL [directory]`. The old `opencode attach` command does not appear in its subcommand list. [CLI docs](https://opencode.ai/docs/cli/)
- The v2 server uses `/api/session`, `/api/session/{sessionID}/prompt`, `/api/session/{sessionID}/interrupt`, and `/api/event`. Prompt submission queues work. Consume execution events or the pinned wait endpoint, then read authoritative messages from OpenCode. Paths and request objects were checked against the tagged handlers and generated client. [Server API](https://opencode.ai/docs/server/) · [Tagged session handler](https://github.com/anomalyco/opencode/blob/v2.5.1/packages/server/src/handlers/session.ts)
- `@opencode/sdk` hosts the router in-process in JavaScript. BUD is Rust, so direct authenticated HTTP to the pinned runtime avoids a second application runtime and keeps the integration language-independent. [SDK docs](https://opencode.ai/docs/sdk/)
- Upstream authentication uses the `opencode` Basic username with `OPENCODE_PASSWORD`. Upstream also provides its own pairing flow. BUD credentials, upstream credentials, and provider keys have separate scopes. [Tagged auth source](https://github.com/anomalyco/opencode/blob/v2.5.1/packages/server/src/auth.ts)

## Migration and feature parity

| Capability | Owner after cutover | Verification needed for cutover |
| --- | --- | --- |
| Native tools, shell, agents, model/provider integration | OpenCode | Real source/file and shell operations, agent permissions, tool result round-trip, provider and model selection |
| History, resume, context compaction, queued messages | OpenCode | Restart and reconnect against the same data directory, back-to-back prompt delivery, historical export/import |
| Activity, diffs, tool batches, approval and cancellation | OpenCode APIs plus BUD projection | Stream reconnect, rejected permissions, independent concurrent tasks, abort behavior and access checks |
| Skills, MCP, LSP, plugins, commands, project instructions | OpenCode, with BUD-specific imports where needed | Integration fixtures, migration of room skills and custom review policy |
| Remote access, organization of projects, BUD queue/jobs, verified artifacts | BUD | Legacy browser and SSH client tests, path checks, queue recovery, attachment verification |
| Web, native TUI, keyboard shortcuts and themes | Upstream clients with BUD branding and management integration | Same-session visibility across clients; authentication for HTTP, events and WebSockets; mobile behavior |
| Installation and recovery | BUD and pinned OpenCode release assets | x86_64 and ARM64 updates, systemd shutdown, resource benchmarks and repeatable rollback |

## Implementation sequence

1. Verify the released executable, authentication, session creation and prompt semantics. Inventory persisted data and freeze the initial upstream API contract.
2. Add an opt-in BUD headless entry point and a narrow adapter for creating/continuing OpenCode sessions. Keep BUD's owner-authenticated jobs and a durable ID mapping. Preserve existing PostgreSQL data and checkpoint replay behavior for existing runs.
3. Add permission delivery, tool/diff projection and client attachment. Use upstream UI/TUI rather than recreating coding controls. Verify shared sessions, authenticated events and WebSockets, and reconnect.
4. Migrate provider credentials, room skills, custom permission checks and projects explicitly. Use upstream import/export only where schemas permit; retain the historical BUD transcript otherwise. Confirm the full parity matrix and resource measurements before making OpenCode default or removing legacy execution.
5. Record the runtime version, checksum, approved project access and smoke results for every update. Back up BUD PostgreSQL and the OpenCode data/config directories before changing pins. Roll back by restoring the preceding binaries and compatible database backups and selecting the previous engine for new jobs. Runs bound to OpenCode remain in its data directory.

## Deployment boundary

Loopback and HTTP authentication are transport controls. Workspace permissions are a distinct boundary. Run OpenCode under a dedicated, unprivileged identity with access limited to assigned projects and its data directory. Keep BUD's password hash, database connection and settings encryption key outside that identity's access. Preserve OpenCode's permission prompts and test that project configuration cannot override the deployment boundary. Exact project checks, artifact mounts and BUD's command reviewer require explicit parity before enabling unrestricted native runtime replacement.

## Run the opt-in integration

1. Install the pinned runtime on Linux x86_64 or ARM64 with `bash setup-opencode.sh --release v0.4.7-rc.1`. The installer selects the matching BUD release archive and checks its checksum. Use `bash setup-opencode.sh --source` to build from the checkout. To install it system-wide, supply `BUD_OPENCODE_BIN=/usr/local/bin/bud-opencode` from an account that can write there. Retain the previous runtime binary and data backup when testing an update.
2. Create a dedicated `bud-opencode` service account. Give it access to the projects selected for this phase. Install `deploy/bud-opencode.service` and supply a root-readable `/etc/bud/opencode.env` containing a random, unique `OPENCODE_PASSWORD`. Configure models and keys in OpenCode under that account using its native configuration and credential management. Make the chosen provider/model IDs match the BUD run selection.
3. In `desk.toml`, enable `[opencode]` with `url = "http://127.0.0.1:4096"` and an absolute `project_root`. Supply the matching password as `BUD_OPENCODE_PASSWORD` in BUD's protected environment. The service files assume a project root of `/srv/bud-projects`. Adjust `WorkingDirectory` and `ReadWritePaths` together when using another directory.
4. Stop the previous BUD web and worker instances before starting the combined server on the same origin. Install `deploy/bud-server.service`, or run `bud server` with the same `DATABASE_URL`, owner password hash, runtime password, and config. Systemd supervises the private runtime separately so BUD restarts and browser/terminal exits leave OpenCode session storage intact. Use an `ExecStart` override with `--web`, `--tui`, or both to enable those interfaces.
5. From the VPS, or through an independently authenticated SSH connection, `bud tui` attaches the upstream terminal to the configured loopback service. `bud web` checks the existing BUD dashboard and prints its URL. Use the existing BUD SSH forwarding or TLS reverse proxy to open the management dashboard remotely.

The opt-in router sends new, artifact-free jobs under the configured OpenCode project root to OpenCode. Legacy jobs, artifact jobs and projects outside that root still follow the legacy path. The browser can approve one OpenCode permission request or reject it. Use the upstream client for the full upstream conversation and tool details. BUD polls authoritative messages in this phase, so activity can arrive in chunks rather than at each token.

Rollback for this phase is additive. Stop the combined server and start the preceding BUD web and worker services against the same PostgreSQL data. Keep the OpenCode data directory and its BUD run links together for future access. Continue old runs with their original runtime. OpenCode-bound runs require the opt-in integration to resume. No automatic transcript conversion or credential transfer is performed.

## Checks and known gaps

The real-runtime smoke test uses a pinned OpenCode executable, an isolated data/config directory, PostgreSQL and a local deterministic model HTTP fixture. Run it with `BUD_BINARY`, `OPENCODE_BINARY` and `DATABASE_URL` set. A successful fixture verifies the specific routes and storage contract it exercises. Live provider credentials, full upstream web/TUI branding, remote TUI authentication through a BUD gateway, imports, MCP/LSP/plugins, native permission edge cases, recovery under concurrent shell activity and production resource benchmarks require separate verification before default cutover.

### First integration results

The Linux x86_64 smoke test passed against v2.5.1. It exercised all four server flag combinations, denied anonymous requests on both APIs, and executed OpenCode's real read tool after a BUD-side approval. The next model request contained the fixture file content. Two runs reached their permission gates in separate directories concurrently, while a nested project waited until the overlapping run was cancelled. The session and its messages survived an OpenCode process restart.

One local fixture run measured **307,588 KiB combined RSS** for the BUD and OpenCode processes after the concurrent workload. This is a point-in-time development measurement and excludes PostgreSQL, provider inference, and any separate tool subprocesses. Production idle/peak CPU and memory measurements are still needed.

The baseline installer can still install the unmodified upstream executable for compatibility testing. See [OpenCode’s MIT license](OPENCODE-LICENSE.txt).

## Maintain the vendored BUD runtime

The full OpenCode source is tracked in `vendor/opencode`. The baseline is the exact stable v2.5.1 source import recorded in `opencode.lock`. The vendored tree includes upstream license notices. BUD owns subsequent changes to this directory.

Install the Bun version in `vendor/opencode/package.json` and run `bash setup-opencode.sh --source` from the BUD checkout. The build writes `bud-opencode`. Set `BUD_OPENCODE_BIN` to choose an output path, including `/usr/local/bin/bud-opencode` for the systemd template. The published upstream binary installer remains available for the preview baseline. Set `"update": "disable"` in the runtime's config to select backend updates manually.

The branding edits cover document and session titles, manifest names, terminal home branding, and CLI help. OpenCode package and protocol identifiers retain their upstream spelling for compatibility. BUD's web UI exposes project skill tagging and the configuration fields supported by the pinned API. See the parity matrix for remaining migration work.

For releases, CI builds and exercises the runtime natively on Linux x86_64 and ARM64. A matching BUD version tag gates publishing on the full test workflow and the existing BUD build matrix. Runtime artifacts ship as `bud-opencode-linux-<arch>.tar.gz` with SHA-256 checksums. Back up the versioned source with `bash tools/archive-opencode.sh`.

## Tag skills and files in the BUD composer

Choose an OpenCode project, then type `$` at the beginning of the message or after whitespace. Select a skill from the list. OpenCode discovers skills in the runtime user's `~/.agents/skills/` directory, with one `SKILL.md` per skill folder. For the included systemd unit, this directory is `/var/lib/bud-opencode/.agents/skills/` and must be readable by the `bud-opencode` service account. OpenCode loads `AGENTS.md` from the working directory as project instructions.

Type `@` to browse files in the current project. Choose **Browse approved root** or type an absolute VPS path to find a file in another workspace inside the configured OpenCode project root. Use the arrow keys and Enter to select a suggestion. Selected files are attached to the message through OpenCode. Both tags work on new messages and follow-ups.

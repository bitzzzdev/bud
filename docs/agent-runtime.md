# BUD runtime migration to BUD Agent

**Status** Incremental migration. The existing BUD executable remains the rollback path.

## Repository audit

The audit covered BUD's tracked Rust modules, database schema, static frontend, Python clients, installers, systemd units, reverse proxy configuration, and release/test workflows. The working tree already contains the parallel-project scheduler and sidebar changes. Those changes are part of the migration baseline.

| BUD area | Existing implementation | Migration owner |
| --- | --- | --- |
| HTTP and authentication | `web.rs`, Argon2id, PostgreSQL-backed sessions, sign-in throttling, origin checks, SSE and terminal endpoints | BUD |
| Queue and remote clients | `worker.rs`, database state transitions, project validation, tmux setup, SSH connector, CLI task client | BUD |
| Project edit and check loop | `native.rs`, provider tool schema, checkpoints, tool history, verification and recovery | BUD Agent; preserve the old runs during transition |
| Providers and models | `provider.rs`, encrypted settings, Kilo model migrations and provider-specific effort | BUD Agent for new runs. BUD keeps existing values and does not copy credentials implicitly |
| Skills, advisers, and review | Local text/room skills, archives and repository sources, custom/direct/background advisers, registered checks and command review | BUD Agent for execution; explicit migration for BUD-only room and review policies |
| Artifacts | GitHub release URLs, SHA-256 verification and isolated staging | BUD |
| Sessions | PostgreSQL run/event/checkpoint tables; browser thread, resume and cancellation | BUD Agent conversation state; BUD job, owner, project and session reference |
| User interfaces | Embedded HTML/CSS/JS, terminal tabs, browser settings, status trail; upstream Codex legacy adapter | BUD management UI and upstream BUD Agent coding clients |
| Delivery | Native PostgreSQL installer, optional Compose, systemd/Caddy, multi-architecture Actions and browser fixtures | BUD |

## Pinned upstream contracts

The vendored runtime uses the version recorded in `agent.lock`. The headless command is `bud-agent serve --hostname 127.0.0.1 --port PORT`. The terminal client attaches with `bud-agent --server URL [directory]`.

The runtime API stores sessions and coordinates prompts, permissions, and streaming events. BUD calls the private HTTP interface, keeps its own dashboard authentication, and uses a distinct backend password.

## Migration and feature parity

| Capability | Owner after cutover | Verification needed for cutover |
| --- | --- | --- |
| Native tools, shell, agents, model/provider integration | BUD Agent | Real source/file and shell operations, agent permissions, tool result round-trip, provider and model selection |
| History, resume, context compaction, queued messages | BUD Agent | Restart and reconnect against the same data directory, back-to-back prompt delivery, historical export/import |
| Activity, diffs, tool batches, approval and cancellation | BUD Agent APIs plus BUD projection | Stream reconnect, rejected permissions, independent concurrent tasks, abort behavior and access checks |
| Skills, MCP, LSP, plugins, commands, project instructions | BUD Agent, with BUD-specific imports where needed | Integration fixtures, migration of room skills and custom review policy |
| Remote access, organization of projects, BUD queue/jobs, verified artifacts | BUD | Legacy browser and SSH client tests, path checks, queue recovery, attachment verification |
| Web, native TUI, keyboard shortcuts and themes | Upstream clients with BUD branding and management integration | Same-session visibility across clients; authentication for HTTP, events and WebSockets; mobile behavior |
| Installation and recovery | BUD and pinned BUD Agent release assets | x86_64 and ARM64 updates, systemd shutdown, resource benchmarks and repeatable rollback |

## Implementation sequence

1. Verify the released executable, authentication, session creation and prompt semantics. Inventory persisted data and freeze the initial upstream API contract.
2. Add an opt-in BUD headless entry point and a narrow adapter for creating/continuing BUD Agent sessions. Keep BUD's owner-authenticated jobs and a durable ID mapping. Preserve existing PostgreSQL data and checkpoint replay behavior for existing runs.
3. Add permission delivery, tool/diff projection and client attachment. Use upstream UI/TUI rather than recreating coding controls. Verify shared sessions, authenticated events and WebSockets, and reconnect.
4. Migrate provider credentials, room skills, custom permission checks and projects explicitly. Use upstream import/export only where schemas permit; retain the historical BUD transcript otherwise. Confirm the full parity matrix and resource measurements before making BUD Agent default or removing legacy execution.
5. Record the runtime version, checksum, approved project access and smoke results for every update. Back up BUD PostgreSQL and the BUD Agent data/config directories before changing pins. Roll back by restoring the preceding binaries and compatible database backups and selecting the previous engine for new jobs. Runs bound to BUD Agent remain in its data directory.

## Deployment boundary

Loopback and HTTP authentication are transport controls. Workspace permissions are a distinct boundary. Run BUD Agent under a dedicated, unprivileged identity with access limited to assigned projects and its data directory. Keep BUD's password hash, database connection and settings encryption key outside that identity's access. Preserve BUD Agent's permission prompts and test that project configuration cannot override the deployment boundary. Exact project checks, artifact mounts and BUD's command reviewer require explicit parity before enabling unrestricted native runtime replacement.

## Install on a VPS

Run the single installer on Linux. It selects the release for the machine and verifies the SHA-256 checksums before installing the binaries.

```bash
BUD_VERSION=v0.4.7-rc.12 bash setup-vps.sh
```

On x86_64 and ARM64, a new installation starts the private BUD Agent and dashboard, and sets the approved project root to `$BUD_HOME/projects`. Set `BUD_HOME` to choose an installation directory. Older releases and the other supported Linux architectures start the BUD worker available in those releases.

The managed runtime uses the account running setup. Its loopback password is generated automatically, and its environment excludes BUD’s database and settings credentials. This local mode shares the VPS account’s filesystem permissions. For separate OS-level credentials and data directories, use the included systemd service with a dedicated account. For an existing externally managed runtime, BUD keeps the configured backend and session store.

Provider configuration for the managed agent lives at `$BUD_HOME/agent/config.json`. Configure the provider and model there when they are absent, then rerun the same installer to restart. Use the corresponding provider and model IDs in the dashboard. Place home skills under the runtime user's `~/.agents/skills/`.

The systemd unit is available for administrators who already manage services. It uses the `bud-agent` service account and `/var/lib/bud-agent`. For existing deployments, preserve their runtime data directory when moving to a new service unit.

Rollback the integrated install by restoring the previous binaries, configuration and a compatible PostgreSQL backup. Keep the runtime state directory with its associated database. Files and settings from external installations stay at their configured locations.

## Checks and known gaps

The real-runtime smoke test uses a pinned BUD Agent executable, an isolated data/config directory, PostgreSQL and a local deterministic model HTTP fixture. Run it with `BUD_BINARY`, `BUD_AGENT_BINARY` and `DATABASE_URL` set. A successful fixture verifies the specific routes and storage contract it exercises. Live provider credentials, full upstream web/TUI branding, remote TUI authentication through a BUD gateway, imports, MCP/LSP/plugins, native permission edge cases, recovery under concurrent shell activity and production resource benchmarks require separate verification before default cutover.

### First integration results

The Linux x86_64 smoke test passed against v2.5.1. It exercised all four server flag combinations, denied anonymous requests on both APIs, and executed BUD Agent's real read tool after a BUD-side approval. The next model request contained the fixture file content. Two runs reached their permission gates in separate directories concurrently, while a nested project waited until the overlapping run was cancelled. The session and its messages survived an BUD Agent process restart.

One local fixture run measured **307,588 KiB combined RSS** for the BUD and BUD Agent processes after the concurrent workload. This is a point-in-time development measurement and excludes PostgreSQL, provider inference, and any separate tool subprocesses. Production idle/peak CPU and memory measurements are still needed.

The baseline installer can still install the unmodified upstream executable for compatibility testing. See [BUD Agent’s MIT license](UPSTREAM-LICENSE.txt).

## Maintain the vendored BUD runtime

The source is tracked in `vendor/bud-agent`. The initial upstream revision is pinned in `agent.lock`. See [CONTRIBUTIONS.md](../CONTRIBUTIONS.md) for provenance and [the upstream MIT license](UPSTREAM-LICENSE.txt) for attribution.

For source builds, install the Bun version in `vendor/bud-agent/package.json` and run `bash tools/build-agent.sh /path/to/bud-agent`. The VPS installer can build from a checkout when you explicitly set `BUD_BUILD_FROM_SOURCE=1` and no release is available. Archive the checked-in source with `bash tools/archive-agent.sh`.

CI builds and tests the runtime natively on Linux x86_64 and ARM64. It publishes the verified runtime as `bud-agent-linux-<arch>.tar.gz` with checksums. The VPS installer downloads the matching archive automatically.

## Tag skills and files in the BUD composer

Choose an BUD Agent project, then type `$` at the beginning of the message or after whitespace. Select a skill from the list. BUD Agent discovers skills in the runtime user's `~/.agents/skills/` directory, with one `SKILL.md` per skill folder. For the included systemd unit, this directory is `/var/lib/bud-agent/.agents/skills/` and must be readable by the `bud-agent` service account. BUD Agent loads `AGENTS.md` from the working directory as project instructions.

Type `@` to browse files in the current project. Choose **Browse approved root** or type an absolute VPS path to find a file in another workspace inside the configured BUD Agent project root. Use the arrow keys and Enter to select a suggestion. Selected files are attached to the message through BUD Agent. Both tags work on new messages and follow-ups.

The installer-managed agent uses the workspace you select in the dashboard, including folders outside the default project directory. File tags can browse the selected workspace and the configured shared project root. Externally managed agents can opt in to this behavior with `allow_selected_projects = true` under `[agent_runtime]` when their service account can access those workspaces. Project instructions come from the selected folder’s `AGENTS.md`.

If Run activity says the provider, model, or reasoning effort is unavailable, confirm that the selected provider and exact model ID are configured in `$BUD_HOME/agent/config.json` for an installer-managed runtime. Try the default reasoning effort if the provider does not offer the selected variant. BUD reports provider authentication, rate limits, and timeouts separately.

If the selected model cannot be routed before the agent starts work, BUD retries once within the same run using the runtime’s configured `model` and reasoning variant. The dashboard records the switch. Set `model` in the runtime config to enable this fallback.

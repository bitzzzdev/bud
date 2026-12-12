# BUD workspace rules

- Read this file and `.progress.md` before editing. Use the applicable skills from [bitzzzdev/skills](https://github.com/bitzzzdev/skills).
- BUD owns authentication, project access, scheduling, remote clients, and deployment. The BUD-maintained BUD Agent runtime owns model execution, tools, permissions, and session state.
- Maintain the backend in `vendor/bud-agent`. Record deliberate runtime version changes and upstream provenance in `agent.lock`. Keep the upstream license and provenance. Deploy the chosen build with upstream auto-update disabled.
- Use BUD Agent's supported APIs and reuse its clients for execution and interaction. Keep the Rust integration narrow.
- Keep the runtime private and its credentials separate from BUD's. Preserve permission checks, owner authentication, and project boundaries.
- Preserve existing data and interfaces through the migration. Verify parity before switching the default or retiring a legacy path.
- Update `.progress.md` with completed work, the exact verification result, and remaining gaps. Use GitHub Actions on `dev` for build and test evidence before promotion.
- Use BUD Agent's native discovery for the runtime account's `~/.agents/skills/` and the working directory's `AGENTS.md`. Keep composer attachments within the selected workspace and configured shared project root. Installer-managed agents use the owner-selected project, and external agents keep their configured scope unless explicitly opted in.
- Distribute BUD’s original materials with DPCL-1.0 and preserve the licenses and attribution of bundled third-party components.

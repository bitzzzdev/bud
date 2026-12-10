# VPS Agent Desk

A local Rust application with a browser interface for OpenAI-compatible providers and approved SSH operations.

## Run

Install current stable Rust and OpenSSH on Linux or macOS, then run:

```sh
cargo run --locked
```

Open http://127.0.0.1:3210 on the machine running the app. The server binds to loopback. Any local process running under an account on that machine can reach the app, so run it on a trusted single-user workstation.

## Providers

1. Choose Kilo Gateway, OpenRouter, OpenAI, Groq, Together AI, or enter a custom OpenAI-compatible API base.
2. Enter the provider API key. Kilo's catalog can be browsed without a key. Kilo inference may require your Kilo API token and is subject to Kilo's limits.
3. Fetch models, filter by **Free** or **Tool calling**, and select a model. The tool filter uses catalog metadata. Some providers omit that metadata even when a model supports tools.
4. Send a message. With a VPS profile selected, the model receives a function definition for proposing one operation. For ordinary chat or models without tool support, select **No VPS selected**.

The API key stays in the tab's masked field until cleared or the tab closes. Rust sends it as a bearer header to the selected API endpoint. The provider receives your conversation and the available service names when a VPS profile is selected.

## VPS profiles

```sh
mkdir -p ~/.config/vps-agent-desk
chmod 700 ~/.config/vps-agent-desk
install -m 600 agent.example.toml ~/.config/vps-agent-desk/agent.toml
```

Edit that file and restart the app. Set the SSH hostname, port, username, absolute path to an OpenSSH identity file and absolute path to a known-hosts file. Set `VPS_DESK_CONFIG` to use a different file. Keep the identity owner-readable only and verify the server's host key over a trusted channel before recording it in known_hosts. The app uses unattended OpenSSH public-key authentication and disables SSH agent forwarding. Use a dedicated operations key and account. The private key remains in its OpenSSH file and the TOML holds the reference.

For VPS health checks, request uptime or disk usage. For remote agents managed by systemd, list their exact unit names in `services` to inspect them. Add specific units to `restartable` to allow restart proposals. Restarts require the remote account to have non-interactive permission for the exact command shown in the approval. The default restart list is empty.

Each proposal shows the pinned VPS profile and exact command, and expires after five minutes. Approving runs it once. SSH results appear locally. **Copy to message for review** puts the output in the editable message box so you can review or redact it before sending. A local SSH timeout does not establish whether a remote restart completed.

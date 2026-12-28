# Security & Privacy Policy

## Privacy & Security Guarantees

`tomatui` is designed to be safe, local-first, and easy to audit:

- **Offline-First & Zero Telemetry**: `tomatui` contains no HTTP client, analytics, or telemetry dependencies and never connects to the internet on its own. The only outbound network action is the **explicit, user-initiated** update check/install (`, Settings` → **Updates**, or `tomatui update [--check]`), which invokes system `curl` for a bare `HEAD` redirect check against GitHub Releases using a static `User-Agent: tomatui` (sending zero user, OS, or version data) and verifies any downloaded binary against `SHA256SUMS` before replacing the executable.
- **Local-Only Data**: All projects, activities, sessions, and settings are stored exclusively in a local SQLite database on your machine. You can inspect its location (`tomatui db-path`), relocate it in Settings, export it (`tomatui export`), or delete it at any time.
- **Memory Safety**: `unsafe_code = "forbid"` is enforced at the crate level in `Cargo.toml`.
- **Local-Only Agent & Calendar Interfaces**:
  - **CLI & IPC**: AI agents and scripts interact with `tomatui` through explicit local CLI commands (`--json`), your local SQLite file, or local IPC for live timer control (`tomatui status`, `tomatui live ...`): a Unix domain socket on macOS/Linux, or a per-user named pipe on Windows. No remote servers or public network interfaces are ever opened.
  - **MCP Server**: `tomatui mcp` talks only over its own stdin/stdout, launched by your MCP client. Its tools cannot add, change or run hooks, and cannot restore backups.
- **Hooks Run Only What You Configure**: Hooks are shell commands you add yourself with `tomatui hooks add`. They run with your user's permissions, so only add commands you trust. Hooks can be managed only from the CLI (never over live IPC or MCP), are killed after 30 seconds, and write their output to a local `hooks.log`. `tomatui` itself still makes no network requests; anything a hook does is up to that hook.
  - **Opt-In Local iCalendar (ICS) Feed**: Disabled by default. When explicitly enabled in `, Settings` → **Local Calendar Feed** or via `tomatui calendar serve`, it binds strictly to loopback (`127.0.0.1`, never `0.0.0.0`) and serves read-only `.ics` calendar feeds to local calendar apps.

## Supported Versions

| Version | Supported |
| :--- | :---: |
| `0.5.x` | Yes |
| `< 0.5.0` | No |

## Reporting a Vulnerability

If you discover a security vulnerability, please **do not** open a public issue. Instead, report it privately using **GitHub Security Advisories**:

1. Go to the [Security tab](https://github.com/kartik0trivedi/tomatui/security/advisories) of this repository.
2. Click **Report a vulnerability** and include reproduction steps and impact details.

You can expect an acknowledgment within 72 hours and a coordinated fix before public disclosure.

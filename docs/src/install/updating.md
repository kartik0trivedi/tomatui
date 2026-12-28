# Updating

Your data is always kept: updates never touch your SQLite database except to apply any schema migration in place.

## From inside tomatui (v0.5.2+)

1. Press `,` to open **Settings**.
2. Select **Updates** at the bottom of the list and press `Enter` (or click it) to check for a newer release.
3. If an update is available, press `Enter` or click **Updates** again to download, verify, and install it in place.
4. Quit (`q`) and reopen `tomatui` to run the new version.

## From the command line (v0.5.2+)

```bash
tomatui update --check          # check only; never modifies anything
tomatui update --check --json   # structured JSON for scripts
tomatui update                  # check, download, verify SHA-256, and replace binary
```

## How the updater works (privacy & verification)

- **Never automatic**: tomatui never checks for updates in the background or on startup. Network activity happens only when you explicitly trigger a check.
- **Minimal data, zero telemetry**: checking sends a single `HEAD` request (~300 bytes, no body) to GitHub's `/releases/latest` redirect with a static `User-Agent: tomatui`. No version, OS, device ID, or usage data is sent.
- **Verified before replacing**: installing downloads the release's `SHA256SUMS` file and the matching prebuilt archive for your platform, verifies the SHA-256 checksum using your OS's built-in tool (`shasum`, `sha256sum`, or `certutil`), and swaps the binary atomically. On Windows, the running `tomatui.exe` is moved aside to `tomatui.exe.old` and cleaned up on next launch.
- **Read-only or package-manager installs**: if tomatui is in a non-writable folder (or Homebrew), the updater stops cleanly and prints the command to use instead.

## Manual & Cargo updates (or upgrading from v0.5.1 and earlier)

- **Prebuilt binary**: download the new archive from [GitHub Releases](https://github.com/kartik0trivedi/tomatui/releases/latest) and replace your existing `tomatui` binary.
- **Installed with Cargo from GitHub**:

  ```bash
  cargo install --git https://github.com/kartik0trivedi/tomatui --locked --force
  ```

- **Installed from a local clone**:

  ```bash
  git pull
  cargo install --path . --locked --force
  ```

## Hearing about new versions

Because tomatui never checks for updates on its own, you can either run `, Settings` → **Updates** / `tomatui update --check` whenever you like, or subscribe passively:

- **Watch the repository on GitHub.** Open [the tomatui repository](https://github.com/kartik0trivedi/tomatui), click **Watch → Custom**, tick **Releases**, and click **Apply**. GitHub notifies you for each new release and nothing else.
- **Subscribe to the releases feed.** Add `https://github.com/kartik0trivedi/tomatui/releases.atom` to any feed reader. No GitHub account needed.

To see which version you have, run `tomatui --version` or check the top of Settings (or the **Updates** row). Each [release](https://github.com/kartik0trivedi/tomatui/releases) lists what changed, and the full history is in the [changelog](https://github.com/kartik0trivedi/tomatui/blob/main/CHANGELOG.md).

## Troubleshooting

- If `tomatui --version` still shows the old version after updating, you may have two copies installed. `which -a tomatui` (or `where tomatui` on Windows) lists them; the first one on your `PATH` wins.
- If `tomatui update` says `curl not found on PATH` on a minimal Linux system, install `curl` or update manually from GitHub Releases.

# Updating

Your data is kept: updates never touch your database except to upgrade it in place.

- **In-app (Settings)**: press `,` to open Settings, select **Updates**, and press `Enter` (or click) to check. If a newer release is available, press `Enter` or click again to download, verify its `SHA256SUMS` checksum, and swap the binary in place, then restart tomatui.
- **CLI**: run `tomatui update --check` to check only, or `tomatui update` to download, verify, and install.
- **Installed with Cargo from GitHub**: `cargo install --git https://github.com/kartik0trivedi/tomatui --locked --force`
- **Installed from a local clone**:

  ```bash
  git pull
  cargo install --path . --locked --force
  ```

## Hearing about new versions

tomatui **never** checks for updates automatically in the background. Check manually whenever you like with `, Settings` → **Updates** or `tomatui update --check` (a single ~300-byte `HEAD` redirect check with zero telemetry), or pick one of these:

- **Watch the repository on GitHub.** Open [the tomatui repository](https://github.com/kartik0trivedi/tomatui), click **Watch → Custom**, tick **Releases**, and click **Apply**. GitHub notifies you (and emails you, if you have email notifications on) for each new release, and nothing else.
- **Subscribe to the releases feed.** Add `https://github.com/kartik0trivedi/tomatui/releases.atom` to any feed reader. No GitHub account needed.

To see which version you have, run `tomatui --version` or look at the bottom of Settings. Each [release](https://github.com/kartik0trivedi/tomatui/releases) lists what changed, and the full history is in the [changelog](https://github.com/kartik0trivedi/tomatui/blob/main/CHANGELOG.md).

## Troubleshooting

If `tomatui --version` still shows the old version, you may have two copies installed. `which -a tomatui` lists them; the first one on your `PATH` wins.

# Updating

Quit any running tomatui first. Your data is kept: updates never touch your database except to upgrade it in place.

- **Prebuilt binary**: download the new release and replace the old `tomatui` file.
- **Installed with Cargo from GitHub**: `cargo install --git https://github.com/kartik0trivedi/tomatui --locked --force`
- **Installed from a local clone**:

  ```bash
  git pull
  cargo install --path . --locked --force
  ```

## Hearing about new versions

tomatui never checks for updates on its own, because it makes no network requests. Pick one of these instead:

- **Watch the repository on GitHub.** Open [the tomatui repository](https://github.com/kartik0trivedi/tomatui), click **Watch → Custom**, tick **Releases**, and click **Apply**. GitHub notifies you (and emails you, if you have email notifications on) for each new release, and nothing else.
- **Subscribe to the releases feed.** Add `https://github.com/kartik0trivedi/tomatui/releases.atom` to any feed reader. No GitHub account needed.

To see which version you have, run `tomatui --version` or look at the bottom of Settings. Each [release](https://github.com/kartik0trivedi/tomatui/releases) lists what changed, and the full history is in the [changelog](https://github.com/kartik0trivedi/tomatui/blob/main/CHANGELOG.md).

## Troubleshooting

If `tomatui --version` still shows the old version, you may have two copies installed. `which -a tomatui` lists them; the first one on your `PATH` wins.

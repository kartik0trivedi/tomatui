# Troubleshooting

## Linux: `Package alsa was not found`

The build needs the ALSA development headers:

| Distro | Command |
| :--- | :--- |
| Fedora / RHEL | `sudo dnf install -y alsa-lib-devel pkgconf-pkg-config` |
| Debian / Ubuntu | `sudo apt install -y libasound2-dev pkg-config` |
| Arch | `sudo pacman -S --needed alsa-lib pkgconf` |

Then run the install command again.

## `tomatui: command not found`

The folder tomatui was installed into isn't on your `PATH`. Add it to your shell profile (`~/.zshrc` or `~/.bashrc`):

```bash
export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH"
```

## macOS: "cannot be opened because the developer cannot be verified"

```bash
xattr -d com.apple.quarantine "$(command -v tomatui)"
```

## The old version still runs after updating

See [Updating](install/updating.md).

<!-- TODO: no sound; notifications not showing; `tomatui status` says no running instance; glyphs look broken (font). -->

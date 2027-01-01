# Troubleshooting

## Installing

### Linux: `Package alsa was not found`

Building from source needs the ALSA sound headers:

| Distro | Command |
| :--- | :--- |
| Fedora / RHEL | `sudo dnf install -y alsa-lib-devel pkgconf-pkg-config` |
| Debian / Ubuntu | `sudo apt install -y libasound2-dev pkg-config` |
| Arch | `sudo pacman -S --needed alsa-lib pkgconf` |

Then run the install command again. Or skip building entirely with a [prebuilt binary](install/linux.md#prebuilt-binary).

### Linux: `error while loading shared libraries: libasound.so.2`

The prebuilt binary needs the ALSA runtime library: `alsa-lib` on Fedora and Arch, `libasound2t64` on Debian 13+ and Ubuntu 24.04+, and `libasound2` on older Debian and Ubuntu.

### `tomatui: command not found`

The folder tomatui is in isn't on your `PATH`. Add it to your shell profile (`~/.zshrc` or `~/.bashrc`), then open a new terminal:

```bash
export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH"
```

### macOS: "cannot be opened because the developer cannot be verified"

The binaries aren't notarized yet. Remove the download quarantine:

```bash
xattr -d com.apple.quarantine "$(command -v tomatui)"
```

### The old version still runs after updating

You probably have two copies. See [Updating](install/updating.md).

## Using tomatui

### No sound

- Check that **Audio Chimes** is on in Settings.
- If chimes stopped after you plugged in or unplugged headphones, restart tomatui. Versions up to 0.5.2 could go silent when the output device changed; update to a newer version to fix it.
- On Linux, check that your sound server is running and the output isn't muted.
- On Linux, install a player for your sound server. tomatui tries `pw-play`, then `paplay`, then ALSA:

  | Distro | PipeWire | PulseAudio |
  | :--- | :--- | :--- |
  | Fedora / RHEL | `sudo dnf install pipewire-utils` | `sudo dnf install pulseaudio-utils` |
  | Debian / Ubuntu | `sudo apt install pipewire-bin` | `sudo apt install pulseaudio-utils` |
  | Arch | `sudo pacman -S pipewire-audio` | `sudo pacman -S libpulse` |

- Over SSH there's no sound, because it would play on the remote machine.

### No desktop notifications

- Check that **Desktop Notifications** is on in Settings.
- **macOS**: allow notifications for your terminal app in **System Settings → Notifications**.
- **Linux**: you need a notification daemon. Most desktops include one; minimal window managers may need `dunst` or `mako`.

### `tomatui status` says no running instance

- The TUI must be open. Live commands talk to it directly.
- If you set `TOMATUI_SOCK` for the TUI, set the same value for the command.

### Boxes or broken characters instead of the clock

Your terminal font is missing some block characters. Use a font with good Unicode coverage, such as JetBrains Mono, Fira Code, Cascadia Code or any Nerd Font.

### Colors look wrong

- Make sure your terminal supports 24-bit color ("truecolor"). Most modern terminals do, but some older ones, including older versions of macOS Terminal, don't.
- Inside tmux, add `set -ga terminal-overrides ",*256col*:Tc"` to `~/.tmux.conf`.
- If the background clashes with your terminal theme, turn off **Transparent Background** in Settings.

### A hook isn't running

Run `tomatui hooks test <EVENT>` to run it now and see its output, and check `hooks.log` next to your database.

## Still stuck?

[Open an issue](https://github.com/kartik0trivedi/tomatui/issues) with your system, `tomatui --version`, and what you tried.

# Linux

## Prebuilt binary

```bash
# x86_64. On ARM64, use aarch64-unknown-linux-gnu.
curl -LO https://github.com/kartik0trivedi/tomatui/releases/download/v0.5.2/tomatui-v0.5.2-x86_64-unknown-linux-gnu.tar.gz
tar -xzf tomatui-v0.5.2-x86_64-unknown-linux-gnu.tar.gz
mkdir -p ~/.local/bin
mv tomatui-v0.5.2-x86_64-unknown-linux-gnu/tomatui ~/.local/bin/
tomatui --version
```

The binary needs the ALSA sound library at runtime. Most desktops already have it; if not:

| Distro | Command |
| :--- | :--- |
| Fedora / RHEL | `sudo dnf install alsa-lib` |
| Debian 13+ / Ubuntu 24.04+ | `sudo apt install libasound2t64` |
| Older Debian / Ubuntu | `sudo apt install libasound2` |
| Arch | `sudo pacman -S alsa-lib` |

### Sound

Chimes play through `pw-play` (PipeWire) or `paplay` (PulseAudio) if either is installed, so they follow the output chosen in your desktop's sound settings. Otherwise tomatui uses ALSA's `default` device. If you hear nothing, see [No sound](../troubleshooting.md#no-sound).

## Build from source

Install a C compiler, `pkg-config` and the ALSA headers first:

| Distro | Command |
| :--- | :--- |
| Fedora / RHEL | `sudo dnf install -y gcc pkgconf-pkg-config alsa-lib-devel` |
| Debian / Ubuntu | `sudo apt install -y build-essential pkg-config libasound2-dev` |
| Arch | `sudo pacman -S --needed base-devel alsa-lib pkgconf` |

Then install Rust with [rustup](https://rustup.rs) and run:

```bash
cargo install --git https://github.com/kartik0trivedi/tomatui --locked
```

If the build stops with `Package alsa was not found in the pkg-config search path`, the ALSA headers are missing. See [Troubleshooting](../troubleshooting.md).

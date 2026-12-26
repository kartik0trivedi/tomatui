# Linux

## Prebuilt binary

```bash
# x86_64. On ARM64, use aarch64-unknown-linux-gnu.
curl -LO https://github.com/kartik0trivedi/tomatui/releases/download/v0.5.0/tomatui-v0.5.0-x86_64-unknown-linux-gnu.tar.gz
tar -xzf tomatui-v0.5.0-x86_64-unknown-linux-gnu.tar.gz
mkdir -p ~/.local/bin
mv tomatui-v0.5.0-x86_64-unknown-linux-gnu/tomatui ~/.local/bin/
tomatui --version
```

The binary needs the ALSA sound library at runtime. Most desktops already have it; if not:

| Distro | Command |
| :--- | :--- |
| Fedora / RHEL | `sudo dnf install alsa-lib` |
| Debian / Ubuntu | `sudo apt install libasound2` |
| Arch | `sudo pacman -S alsa-lib` |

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

# Windows

## Prebuilt binary

1. Download `tomatui-<version>-x86_64-pc-windows-msvc.zip` from the [latest release](https://github.com/kartik0trivedi/tomatui/releases/latest).
2. Unzip it and move `tomatui.exe` to a folder on your `PATH`.
3. Open Windows Terminal and run `tomatui --version`.

<!-- TODO: exact PowerShell commands, including adding a folder to PATH. -->

## Build from source

Install Rust with [rustup](https://rustup.rs) (it sets up the MSVC build tools), then:

```powershell
cargo install --git https://github.com/kartik0trivedi/tomatui --locked
```

Windows Terminal is recommended: it shows the live countdown in the tab title and a progress bar in the taskbar.

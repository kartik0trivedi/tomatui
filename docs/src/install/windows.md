# Windows

## Prebuilt binary

In PowerShell:

```powershell
$v = "v0.5.0"
$dir = "$env:LOCALAPPDATA\Programs\tomatui"
Invoke-WebRequest "https://github.com/kartik0trivedi/tomatui/releases/download/$v/tomatui-$v-x86_64-pc-windows-msvc.zip" -OutFile tomatui.zip
Expand-Archive tomatui.zip -DestinationPath $env:TEMP\tomatui -Force
New-Item -ItemType Directory -Force $dir | Out-Null
Copy-Item "$env:TEMP\tomatui\tomatui-$v-x86_64-pc-windows-msvc\tomatui.exe" $dir

# Add the folder to your PATH (once)
[Environment]::SetEnvironmentVariable("Path", "$([Environment]::GetEnvironmentVariable('Path','User'));$dir", "User")
```

Open a new terminal and run `tomatui --version`.

Or do it by hand: download the `.zip` from the [latest release](https://github.com/kartik0trivedi/tomatui/releases/latest), unzip it, and move `tomatui.exe` to any folder on your `PATH`.

## Build from source

Install Rust with [rustup](https://rustup.rs) (it sets up the MSVC build tools), then:

```powershell
cargo install --git https://github.com/kartik0trivedi/tomatui --locked
```

Windows Terminal is recommended: it shows the live countdown in the tab title and a progress bar in the taskbar.

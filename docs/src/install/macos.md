# macOS

## Prebuilt binary

```bash
# Apple Silicon (M1 and later). On an Intel Mac, use x86_64-apple-darwin.
curl -LO https://github.com/kartik0trivedi/tomatui/releases/download/v0.5.0/tomatui-v0.5.0-aarch64-apple-darwin.tar.gz
tar -xzf tomatui-v0.5.0-aarch64-apple-darwin.tar.gz
mkdir -p ~/.local/bin
mv tomatui-v0.5.0-aarch64-apple-darwin/tomatui ~/.local/bin/
tomatui --version
```

The binaries aren't notarized yet. If macOS blocks the first launch, run:

```bash
xattr -d com.apple.quarantine ~/.local/bin/tomatui
```

If you get `command not found`, `~/.local/bin` isn't on your `PATH` yet. Add it and open a new terminal:

```bash
echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zshrc
```

## Build from source

1. Install the Xcode Command Line Tools: `xcode-select --install`
2. Install Rust with [rustup](https://rustup.rs).
3. Install tomatui:

   ```bash
   cargo install --git https://github.com/kartik0trivedi/tomatui --locked
   ```

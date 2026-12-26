# Updating

Quit any running tomatui first. Your data is kept: updates never touch your database except to upgrade it in place.

- **Prebuilt binary**: download the new release and replace the old `tomatui` file.
- **Installed with Cargo from GitHub**: `cargo install --git https://github.com/kartik0trivedi/tomatui --locked --force`
- **Installed from a local clone**:

  ```bash
  git pull
  cargo install --path . --locked --force
  ```

If `tomatui --version` still shows the old version, you may have two copies installed. `which -a tomatui` lists them; the first one on your `PATH` wins.

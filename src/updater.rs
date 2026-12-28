use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const REPO: &str = "kartik0trivedi/tomatui";
pub const RELEASES_LATEST_URL: &str = "https://github.com/kartik0trivedi/tomatui/releases/latest";

/// Result of a manual, zero-telemetry update check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateCheck {
    pub current: String,
    pub latest: String,
    pub update_available: bool,
    pub url: String,
    pub install_hint: String,
}

/// Result of installing a verified release binary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallResult {
    pub from: String,
    pub to: String,
    pub exe_path: String,
}

/// Live UI state for the Settings "Updates" row.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate {
        version: String,
    },
    Available {
        latest: String,
        url: String,
    },
    Updating {
        target: String,
    },
    Updated {
        version: String,
    },
    Error(String),
}

/// Message delivered from the short-lived background update worker thread to `App`.
#[derive(Debug, Clone)]
pub enum UpdateOutcome {
    Checked(Result<UpdateCheck, String>),
    Installed(Result<InstallResult, String>),
}

/// Parses a stable `vX.Y.Z` or `X.Y.Z` semver string. Pre-releases (containing `-`) return `None`.
pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches('v').trim_start_matches('V');
    if trimmed.contains('-') || trimmed.contains('+') {
        return None;
    }
    let mut parts = trimmed.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// Extracts the release tag (e.g. `"v0.5.2"`) from raw HTTP response headers of
/// `HEAD https://github.com/<owner>/<repo>/releases/latest`.
pub fn parse_redirect_tag(headers: &str) -> Option<String> {
    for line in headers.lines() {
        let trimmed = line.trim();
        if let Some((name, val)) = trimmed.split_once(':') {
            if name.trim().eq_ignore_ascii_case("location") {
                let loc = val.trim();
                if let Some((_, tag_part)) = loc.rsplit_once("/releases/tag/") {
                    let tag = tag_part.split(['?', '#', ' ']).next().unwrap_or("").trim();
                    if parse_semver(tag).is_some() {
                        return Some(tag.to_string());
                    }
                }
            }
        }
    }
    None
}

/// Looks up the expected lowercase 64-hex SHA-256 digest for `filename` in a `SHA256SUMS` file.
pub fn parse_sha256sums(contents: &str, filename: &str) -> Option<String> {
    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        if name == filename && is_valid_sha256_hex(hash) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Parses SHA-256 hex digest from `shasum -a 256`, `sha256sum`, or Windows `certutil -hashfile`.
pub fn parse_os_sha256_output(output: &str) -> Option<String> {
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(first) = trimmed.split_whitespace().next() {
            if is_valid_sha256_hex(first) {
                return Some(first.to_ascii_lowercase());
            }
        }
        // Windows `certutil` prints the hash on its own line (sometimes with spaces in older builds)
        let compact: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
        if is_valid_sha256_hex(&compact) {
            return Some(compact.to_ascii_lowercase());
        }
    }
    None
}

fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Returns the Rust target triple matching `.github/workflows/release.yml`, if prebuilt binaries exist.
pub fn current_target() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Some("aarch64-apple-darwin"),
        ("macos", "x86_64") => Some("x86_64-apple-darwin"),
        ("linux", "x86_64") => Some("x86_64-unknown-linux-gnu"),
        ("linux", "aarch64") => Some("aarch64-unknown-linux-gnu"),
        ("windows", "x86_64") => Some("x86_64-pc-windows-msvc"),
        _ => None,
    }
}

pub fn archive_filename(version: &str, target: &str) -> String {
    let tag = if version.starts_with('v') {
        version.to_string()
    } else {
        format!("v{}", version)
    };
    let ext = if target.contains("windows") {
        "zip"
    } else {
        "tar.gz"
    };
    format!("tomatui-{}-{}.{}", tag, target, ext)
}

pub fn install_hint_for(exe_path: Option<&Path>, release_url: &str) -> String {
    if let Some(p) = exe_path {
        let s = p.to_string_lossy();
        if s.contains("/Cellar/") || s.contains("/homebrew/") {
            return "brew upgrade tomatui".to_string();
        }
        if s.contains(".cargo/bin") || s.contains(".cargo\\bin") {
            return format!(
                "tomatui update  (or cargo install --git https://github.com/{} --force)",
                REPO
            );
        }
    }
    format!("tomatui update  (or download from {})", release_url)
}

/// Performs a single, minimal-bandwidth `HEAD` request (~300 bytes, no body, static User-Agent)
/// to GitHub's `/releases/latest` redirect. Sends zero user, OS, or version data.
pub fn check_for_update() -> Result<UpdateCheck, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let out = Command::new("curl")
        .args([
            "-sSI",
            "--max-time",
            "5",
            "-A",
            "tomatui",
            RELEASES_LATEST_URL,
        ])
        .output()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                "curl not found on PATH".to_string()
            } else {
                format!("Failed to run curl: {}", e)
            }
        })?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "Network error (offline or GitHub unreachable)".to_string()
        } else {
            format!("Network error: {}", stderr)
        });
    }

    let headers = String::from_utf8_lossy(&out.stdout);
    let tag = parse_redirect_tag(&headers)
        .ok_or_else(|| "Could not determine latest release version".to_string())?;
    let latest = tag.trim_start_matches('v').to_string();
    let url = format!("https://github.com/{}/releases/tag/{}", REPO, tag);
    let update_available = is_newer(&latest, &current);
    let exe = std::env::current_exe().ok();
    let install_hint = install_hint_for(exe.as_deref(), &url);

    Ok(UpdateCheck {
        current,
        latest,
        update_available,
        url,
        install_hint,
    })
}

/// Downloads the prebuilt release archive for this OS/arch, verifies its SHA-256 checksum
/// against the release's `SHA256SUMS` file, and atomically replaces the running executable.
pub fn install_update(latest_version: &str) -> Result<InstallResult, String> {
    let clean_ver = latest_version.trim().trim_start_matches('v');
    if parse_semver(clean_ver).is_none() {
        return Err(format!("Invalid release version '{}'", latest_version));
    }
    let tag = format!("v{}", clean_ver);
    let target = current_target().ok_or_else(|| {
        format!(
            "No prebuilt binary for {}/{}; update with `cargo install --git https://github.com/{} --force`",
            std::env::consts::OS,
            std::env::consts::ARCH,
            REPO
        )
    })?;

    let exe_path = std::env::current_exe()
        .and_then(fs::canonicalize)
        .map_err(|e| format!("Could not locate current binary: {}", e))?;

    let exe_str = exe_path.to_string_lossy();
    if exe_str.contains("/Cellar/") || exe_str.contains("/homebrew/") {
        return Err("Installed via Homebrew — run `brew upgrade tomatui`".to_string());
    }

    let exe_dir = exe_path
        .parent()
        .ok_or_else(|| "Could not determine binary directory".to_string())?;

    // Check write permission before downloading anything
    let probe = exe_dir.join(format!(".tomatui-update-probe-{}", std::process::id()));
    fs::write(&probe, b"").map_err(|_| {
        format!(
            "No write permission in {} (update manually or check permissions)",
            exe_dir.display()
        )
    })?;
    let _ = fs::remove_file(&probe);

    let archive_name = archive_filename(clean_ver, target);
    let base_url = format!("https://github.com/{}/releases/download/{}", REPO, tag);
    let sums_url = format!("{}/SHA256SUMS", base_url);
    let archive_url = format!("{}/{}", base_url, archive_name);

    let work_dir =
        std::env::temp_dir().join(format!("tomatui-update-{}-{}", tag, std::process::id()));
    let _ = fs::remove_dir_all(&work_dir);
    fs::create_dir_all(&work_dir).map_err(|e| format!("Could not create temp dir: {}", e))?;

    let result = (|| -> Result<InstallResult, String> {
        // 1. Download SHA256SUMS (~400 bytes)
        let sums_path = work_dir.join("SHA256SUMS");
        curl_download(&sums_url, &sums_path, 15)?;
        let sums_text = fs::read_to_string(&sums_path)
            .map_err(|e| format!("Could not read SHA256SUMS: {}", e))?;
        let expected_sha = parse_sha256sums(&sums_text, &archive_name)
            .ok_or_else(|| format!("Checksum for {} not found in SHA256SUMS", archive_name))?;

        // 2. Download matching archive
        let archive_path = work_dir.join(&archive_name);
        curl_download(&archive_url, &archive_path, 60)?;

        // 3. Verify SHA-256 before extracting
        let actual_sha = compute_sha256(&archive_path)?;
        if actual_sha != expected_sha {
            return Err(format!(
                "SHA-256 mismatch for {} (expected {}, got {})",
                archive_name, expected_sha, actual_sha
            ));
        }

        // 4. Extract archive
        let extract_dir = work_dir.join("extract");
        fs::create_dir_all(&extract_dir)
            .map_err(|e| format!("Could not create extract dir: {}", e))?;
        extract_archive(&archive_path, &extract_dir)?;

        let bin_name = if cfg!(windows) {
            "tomatui.exe"
        } else {
            "tomatui"
        };
        let folder_name = format!("tomatui-{}-{}", tag, target);
        let extracted_bin = extract_dir.join(&folder_name).join(bin_name);
        if !extracted_bin.is_file() {
            return Err(format!(
                "Extracted archive did not contain {}/{}",
                folder_name, bin_name
            ));
        }

        // 5. Stage binary in same directory as current_exe() for atomic rename
        let staged_path = exe_dir.join(format!(".tomatui-new-{}", std::process::id()));
        fs::copy(&extracted_bin, &staged_path)
            .map_err(|e| format!("Failed to stage new binary: {}", e))?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&staged_path, fs::Permissions::from_mode(0o755));
            fs::rename(&staged_path, &exe_path).map_err(|e| {
                let _ = fs::remove_file(&staged_path);
                format!("Failed to replace binary: {}", e)
            })?;
        }

        #[cfg(windows)]
        {
            let old_path = exe_path.with_extension("exe.old");
            let _ = fs::remove_file(&old_path);
            fs::rename(&exe_path, &old_path).map_err(|e| {
                let _ = fs::remove_file(&staged_path);
                format!("Failed to move running binary aside: {}", e)
            })?;
            if let Err(e) = fs::rename(&staged_path, &exe_path) {
                let _ = fs::rename(&old_path, &exe_path);
                let _ = fs::remove_file(&staged_path);
                return Err(format!("Failed to place new binary: {}", e));
            }
        }

        Ok(InstallResult {
            from: env!("CARGO_PKG_VERSION").to_string(),
            to: clean_ver.to_string(),
            exe_path: exe_path.display().to_string(),
        })
    })();

    let _ = fs::remove_dir_all(&work_dir);
    result
}

/// Removes any leftover `tomatui.exe.old` from a previous self-update on Windows.
pub fn cleanup_old_binary() {
    #[cfg(windows)]
    {
        if let Ok(exe) = std::env::current_exe() {
            let old = exe.with_extension("exe.old");
            if old.exists() {
                let _ = fs::remove_file(old);
            }
        }
    }
}

fn curl_download(url: &str, dest: &Path, timeout_secs: u32) -> Result<(), String> {
    let dest_s = dest.to_string_lossy().to_string();
    let timeout_s = timeout_secs.to_string();
    let out = Command::new("curl")
        .args([
            "-fsSL",
            "--max-time",
            &timeout_s,
            "-A",
            "tomatui",
            "-o",
            &dest_s,
            url,
        ])
        .output()
        .map_err(|e| format!("Failed to run curl: {}", e))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("Download failed ({})", url)
        } else {
            format!("Download failed: {}", stderr)
        });
    }
    Ok(())
}

fn compute_sha256(path: &Path) -> Result<String, String> {
    let path_s = path.to_string_lossy().to_string();
    let attempts: &[(&str, &[&str])] = if cfg!(target_os = "macos") {
        &[("shasum", &["-a", "256", &path_s])]
    } else if cfg!(windows) {
        &[("certutil", &["-hashfile", &path_s, "SHA256"])]
    } else {
        &[
            ("sha256sum", &[&path_s]),
            ("shasum", &["-a", "256", &path_s]),
        ]
    };

    for (bin, args) in attempts {
        if let Ok(out) = Command::new(bin).args(*args).output() {
            if out.status.success() {
                let stdout = String::from_utf8_lossy(&out.stdout);
                if let Some(hash) = parse_os_sha256_output(&stdout) {
                    return Ok(hash);
                }
            }
        }
    }
    Err("Could not compute SHA-256 checksum (no system sha256 tool found)".to_string())
}

fn extract_archive(archive: &Path, dest: &Path) -> Result<(), String> {
    let archive_s = archive.to_string_lossy().to_string();
    let dest_s = dest.to_string_lossy().to_string();
    let args: &[&str] = if archive_s.ends_with(".zip") {
        &["-xf", &archive_s, "-C", &dest_s]
    } else {
        &["-xzf", &archive_s, "-C", &dest_s]
    };
    let out = Command::new("tar")
        .args(args)
        .output()
        .map_err(|e| format!("Failed to run tar: {}", e))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "Failed to extract update archive".to_string()
        } else {
            format!("Extract failed: {}", stderr)
        });
    }
    Ok(())
}

/// Convenience helper for CLI / tests to format a release URL for a given version.
pub fn release_url_for(version: &str) -> String {
    let clean = version.trim().trim_start_matches('v');
    format!("https://github.com/{}/releases/tag/v{}", REPO, clean)
}

pub fn default_update_path_display() -> Option<PathBuf> {
    std::env::current_exe().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_semver_and_compare() {
        assert_eq!(parse_semver("v0.5.1"), Some((0, 5, 1)));
        assert_eq!(parse_semver("0.6.0"), Some((0, 6, 0)));
        assert_eq!(parse_semver("v0.6.0-rc.1"), None);
        assert_eq!(parse_semver("not-a-ver"), None);

        assert!(is_newer("0.6.0", "0.5.1"));
        assert!(is_newer("v1.0.0", "0.9.9"));
        assert!(!is_newer("0.5.1", "0.5.1"));
        assert!(!is_newer("0.5.0", "0.5.1"));
        assert!(!is_newer("0.6.0-beta.1", "0.5.1"));
    }

    #[test]
    fn test_parse_redirect_tag() {
        let headers = "HTTP/2 302 \r\ncontent-type: text/html\r\nlocation: https://github.com/kartik0trivedi/tomatui/releases/tag/v0.6.0\r\n\r\n";
        assert_eq!(parse_redirect_tag(headers).as_deref(), Some("v0.6.0"));

        let prerelease = "HTTP/2 302 \r\nLocation: https://github.com/kartik0trivedi/tomatui/releases/tag/v0.6.0-rc1\r\n";
        assert_eq!(parse_redirect_tag(prerelease), None);
    }

    #[test]
    fn test_parse_sha256sums_and_os_outputs() {
        let hash = "a".repeat(64);
        let sums = format!(
            "{h}  tomatui-v0.6.0-aarch64-apple-darwin.tar.gz\n{b} *tomatui-v0.6.0-x86_64-pc-windows-msvc.zip\n",
            h = hash,
            b = "b".repeat(64)
        );
        assert_eq!(
            parse_sha256sums(&sums, "tomatui-v0.6.0-aarch64-apple-darwin.tar.gz").as_deref(),
            Some(hash.as_str())
        );
        assert_eq!(
            parse_sha256sums(&sums, "tomatui-v0.6.0-x86_64-pc-windows-msvc.zip").as_deref(),
            Some("b".repeat(64).as_str())
        );
        assert_eq!(parse_sha256sums(&sums, "missing.tar.gz"), None);

        // macOS / Linux output
        let shasum_out = format!("{}  /tmp/foo.tar.gz\n", hash);
        assert_eq!(
            parse_os_sha256_output(&shasum_out).as_deref(),
            Some(hash.as_str())
        );

        // Windows certutil output
        let certutil_out = format!(
            "SHA256 hash of C:\\temp\\foo.zip:\r\n{}\r\nCertUtil: -hashfile command completed successfully.\r\n",
            hash.to_uppercase()
        );
        assert_eq!(
            parse_os_sha256_output(&certutil_out).as_deref(),
            Some(hash.as_str())
        );
    }

    #[test]
    fn test_archive_filename_matches_release_workflow() {
        assert_eq!(
            archive_filename("0.6.0", "aarch64-apple-darwin"),
            "tomatui-v0.6.0-aarch64-apple-darwin.tar.gz"
        );
        assert_eq!(
            archive_filename("v0.6.0", "x86_64-pc-windows-msvc"),
            "tomatui-v0.6.0-x86_64-pc-windows-msvc.zip"
        );
    }
}

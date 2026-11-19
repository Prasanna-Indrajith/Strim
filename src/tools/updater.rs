use crate::tools::archive::extract_single_executable;
use crate::tools::paths::{
    asset_matches_spec, managed_current_file, managed_exe_path, managed_tool_dir,
    managed_version_dir, release_spec, Arch, ReleaseSpec, Tool,
};
use crate::tools::resolver::probe_version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const USER_AGENT: &str = concat!(env!("CARGO_PKG_NAME"), "-updater/", env!("CARGO_PKG_VERSION"));
const MAX_DOWNLOAD_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub version: String,
    pub asset_name: String,
    pub download_url: String,
    pub checksum_url: Option<String>,
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Clone)]
pub enum UpdateEvent {
    CheckComplete {
        tool: Tool,
        result: Result<ReleaseInfo, String>,
    },
    Progress {
        tool: Tool,
        stage: String,
        fraction: f32,
    },
    InstallComplete {
        tool: Tool,
        result: Result<String, String>,
    },
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    size: Option<u64>,
}

pub fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Compares dotted calendar or semver-like versions (`2026.11.01` vs `2026.10.26`, `v2.1.4` vs `2.1.3`).
/// Returns `true` if `latest` is strictly newer than `installed`.
pub fn is_newer_version(installed: &str, latest: &str) -> bool {
    let parse_nums = |s: &str| -> Vec<u64> {
        let mut nums = Vec::new();
        let mut cur = String::new();
        for ch in s.chars() {
            if ch.is_ascii_digit() {
                cur.push(ch);
            } else if !cur.is_empty() {
                if let Ok(v) = cur.parse::<u64>() {
                    nums.push(v);
                }
                cur.clear();
            }
        }
        if !cur.is_empty() {
            if let Ok(v) = cur.parse::<u64>() {
                nums.push(v);
            }
        }
        nums
    };

    let inst = parse_nums(installed);
    let lat = parse_nums(latest);
    if inst.is_empty() || lat.is_empty() {
        return installed.trim() != latest.trim();
    }

    let len = inst.len().max(lat.len());
    for i in 0..len {
        let a = *inst.get(i).unwrap_or(&0);
        let b = *lat.get(i).unwrap_or(&0);
        if b > a {
            return true;
        }
        if b < a {
            return false;
        }
    }
    false
}

/// Builds a blocking HTTPS-only `ureq::Agent`.
fn build_http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(60))
        .redirects(5)
        .user_agent(USER_AGENT)
        .build()
}

fn ensure_https(url: &str) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err(format!("refused non-HTTPS URL: {}", url));
    }
    Ok(())
}

/// Queries GitHub Releases `/releases/latest` for `tool` and selects the Linux asset.
pub fn fetch_latest_release(tool: Tool) -> Result<ReleaseInfo, String> {
    let arch = Arch::current().ok_or_else(|| {
        format!(
            "unsupported CPU architecture '{}' (Linux x86_64 and aarch64 supported)",
            std::env::consts::ARCH
        )
    })?;

    let spec = release_spec(tool, std::env::consts::OS, arch)
        .ok_or_else(|| format!("{} is not downloadable on this platform", tool.display_name()))?;

    let api_url = format!(
        "https://api.github.com/repos/{}/{}/releases/latest",
        spec.repo_owner, spec.repo_name
    );
    ensure_https(&api_url)?;

    let agent = build_http_agent();
    let resp = agent
        .get(&api_url)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("failed to check latest release for {}: {}", tool.display_name(), e))?;

    ensure_https(resp.get_url())?;

    let release: GhRelease = resp
        .into_json()
        .map_err(|e| format!("invalid GitHub release JSON: {}", e))?;

    let asset = release
        .assets
        .iter()
        .find(|a| asset_matches_spec(&a.name, &spec))
        .ok_or_else(|| {
            format!(
                "no matching Linux asset ({}) found in {} release {}",
                spec.asset_name_pattern,
                tool.display_name(),
                release.tag_name
            )
        })?;

    ensure_https(&asset.browser_download_url)?;

    let checksum_url = spec.checksum_asset.and_then(|chk_name| {
        release
            .assets
            .iter()
            .find(|a| a.name == chk_name)
            .map(|a| a.browser_download_url.clone())
    });

    if let Some(ref url) = checksum_url {
        ensure_https(url)?;
    }

    let version = sanitize_version_tag(&release.tag_name);

    Ok(ReleaseInfo {
        version,
        asset_name: asset.name.clone(),
        download_url: asset.browser_download_url.clone(),
        checksum_url,
        size_bytes: asset.size,
    })
}

fn sanitize_version_tag(tag: &str) -> String {
    let trimmed = tag.trim().trim_start_matches('v');
    let clean: String = trimmed
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.is_empty() {
        "latest".to_string()
    } else {
        clean
    }
}

/// Spawns a background worker thread to check for updates without blocking the UI.
pub fn spawn_check_update(
    tool: Tool,
    tx: mpsc::Sender<UpdateEvent>,
    ctx: egui::Context,
) {
    std::thread::spawn(move || {
        let result = fetch_latest_release(tool);
        let _ = tx.send(UpdateEvent::CheckComplete { tool, result });
        ctx.request_repaint();
    });
}

/// Spawns a background worker thread to download, verify, extract, smoke-test, install,
/// and prune old versions for `tool`.
pub fn spawn_install_tool(
    tool: Tool,
    tx: mpsc::Sender<UpdateEvent>,
    ctx: egui::Context,
) {
    std::thread::spawn(move || {
        let result = install_tool_sync(tool, &tx, &ctx);
        let _ = tx.send(UpdateEvent::InstallComplete { tool, result });
        ctx.request_repaint();
    });
}

fn send_progress(
    tx: &mpsc::Sender<UpdateEvent>,
    ctx: &egui::Context,
    tool: Tool,
    stage: impl Into<String>,
    fraction: f32,
) {
    let _ = tx.send(UpdateEvent::Progress {
        tool,
        stage: stage.into(),
        fraction: fraction.clamp(0.0, 1.0),
    });
    ctx.request_repaint();
}

fn install_tool_sync(
    tool: Tool,
    tx: &mpsc::Sender<UpdateEvent>,
    ctx: &egui::Context,
) -> Result<String, String> {
    let arch = Arch::current().ok_or_else(|| "unsupported architecture".to_string())?;
    let spec: ReleaseSpec = release_spec(tool, std::env::consts::OS, arch)
        .ok_or_else(|| format!("{} cannot be installed on this platform", tool.display_name()))?;

    send_progress(tx, ctx, tool, "Checking latest release...", 0.05);
    let release = fetch_latest_release(tool)?;

    let tool_dir = managed_tool_dir(tool);
    fs::create_dir_all(&tool_dir)
        .map_err(|e| format!("failed to create tool directory: {}", e))?;

    // Download to a temp file in the SAME filesystem (`tool_dir`) so atomic rename/cleanup works
    let tmp_download = tempfile::NamedTempFile::new_in(&tool_dir)
        .map_err(|e| format!("failed to create temp file: {}", e))?;

    send_progress(
        tx,
        ctx,
        tool,
        format!("Downloading {} {}...", tool.display_name(), release.version),
        0.10,
    );
    let computed_sha256 = download_file_https(
        &release.download_url,
        tmp_download.path(),
        release.size_bytes,
        |frac| {
            send_progress(
                tx,
                ctx,
                tool,
                format!(
                    "Downloading {} {} ({:.0}%)",
                    tool.display_name(),
                    release.version,
                    frac * 100.0
                ),
                0.10 + frac * 0.65,
            );
        },
    )?;

    // Verify SHA-256 checksum if the upstream release publishes one
    if let Some(ref chk_url) = release.checksum_url {
        send_progress(tx, ctx, tool, "Verifying SHA-256 checksum...", 0.78);
        let expected = fetch_expected_sha256(chk_url, &release.asset_name)?;
        if !expected.eq_ignore_ascii_case(&computed_sha256) {
            return Err(format!(
                "SHA-256 checksum mismatch for {} (expected {}, got {})",
                release.asset_name, expected, computed_sha256
            ));
        }
    }

    // Prepare target version directory & extract
    let version_dir = managed_version_dir(tool, &release.version);
    fs::create_dir_all(&version_dir)
        .map_err(|e| format!("failed to create version dir: {}", e))?;

    let dest_exe = managed_exe_path(tool, &release.version);
    send_progress(tx, ctx, tool, "Extracting binary...", 0.85);
    if let Err(e) =
        extract_single_executable(tmp_download.path(), spec.asset_kind, tool.exe_name(), &dest_exe)
    {
        let _ = fs::remove_dir_all(&version_dir);
        return Err(e);
    }

    // chmod 0755 on Unix
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o755);
        if let Err(e) = fs::set_permissions(&dest_exe, perms) {
            let _ = fs::remove_dir_all(&version_dir);
            return Err(format!("failed to chmod executable: {}", e));
        }
    }

    // Smoke test with `--version` before switching `current.txt`
    send_progress(tx, ctx, tool, "Running smoke test (--version)...", 0.92);
    let (ok, probed_ver) = probe_version(tool, &dest_exe);
    if !ok {
        let _ = fs::remove_dir_all(&version_dir);
        return Err(format!(
            "smoke test failed for {} {}; rolled back to previous version",
            tool.display_name(),
            release.version
        ));
    }

    // Atomically rewrite `current.txt` via temp file + rename
    let current_file = managed_current_file(tool);
    let mut tmp_cur = tempfile::NamedTempFile::new_in(&tool_dir)
        .map_err(|e| format!("failed to create temp current.txt: {}", e))?;
    writeln!(tmp_cur, "{}", release.version)
        .map_err(|e| format!("failed writing current.txt: {}", e))?;
    tmp_cur
        .as_file()
        .sync_all()
        .map_err(|e| format!("failed syncing current.txt: {}", e))?;
    tmp_cur
        .persist(&current_file)
        .map_err(|e| format!("failed to persist current.txt: {}", e))?;

    // Prune older versions, keeping at most 2 (current + 1 rollback)
    prune_old_versions(&tool_dir, &release.version, 2);

    send_progress(tx, ctx, tool, "Installed", 1.0);
    Ok(probed_ver.unwrap_or(release.version))
}

fn download_file_https<F>(
    url: &str,
    dest: &Path,
    expected_size: Option<u64>,
    mut on_progress: F,
) -> Result<String, String>
where
    F: FnMut(f32),
{
    ensure_https(url)?;
    let agent = build_http_agent();
    let resp = agent
        .get(url)
        .call()
        .map_err(|e| format!("download failed: {}", e))?;

    ensure_https(resp.get_url())?;

    let total_bytes = resp
        .header("Content-Length")
        .and_then(|s| s.parse::<u64>().ok())
        .or(expected_size);

    let mut reader = resp.into_reader();
    let mut out = File::create(dest).map_err(|e| format!("failed creating temp file: {}", e))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 32 * 1024];
    let mut downloaded = 0u64;
    let mut last_reported = 0u64;

    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("network read error: {}", e))?;
        if n == 0 {
            break;
        }
        downloaded = downloaded.saturating_add(n as u64);
        if downloaded > MAX_DOWNLOAD_BYTES {
            return Err("download exceeded 256 MiB safety cap".to_string());
        }
        hasher.update(&buf[..n]);
        out.write_all(&buf[..n])
            .map_err(|e| format!("disk write error: {}", e))?;

        if downloaded.saturating_sub(last_reported) >= 256 * 1024 {
            last_reported = downloaded;
            if let Some(total) = total_bytes.filter(|&t| t > 0) {
                on_progress((downloaded as f32 / total as f32).clamp(0.0, 1.0));
            }
        }
    }

    out.flush()
        .map_err(|e| format!("failed flushing downloaded file: {}", e))?;
    on_progress(1.0);

    let digest = hasher.finalize();
    Ok(hex_encode(&digest))
}

fn fetch_expected_sha256(checksum_url: &str, asset_name: &str) -> Result<String, String> {
    ensure_https(checksum_url)?;
    let agent = build_http_agent();
    let resp = agent
        .get(checksum_url)
        .call()
        .map_err(|e| format!("failed to download checksum file: {}", e))?;
    ensure_https(resp.get_url())?;

    let body = resp
        .into_string()
        .map_err(|e| format!("failed reading checksum file: {}", e))?;

    parse_sha256sums(&body, asset_name)
        .ok_or_else(|| format!("checksum for '{}' not found in checksum file", asset_name))
}

/// Parses standard `SHA2-256SUMS` lines (`<64-hex>  <filename>`).
pub fn parse_sha256sums(contents: &str, target_filename: &str) -> Option<String> {
    for line in contents.lines() {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        if name == target_filename && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit())
        {
            return Some(hash.to_lowercase());
        }
    }
    None
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut s, "{:02x}", b);
    }
    s
}

/// Keeps `keep_count` version directories (always keeping `active_version`) and removes older ones.
fn prune_old_versions(tool_dir: &Path, active_version: &str, keep_count: usize) {
    let Ok(entries) = fs::read_dir(tool_dir) else {
        return;
    };

    let mut dirs: Vec<(std::path::PathBuf, SystemTime)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name();
        if name.to_str() == Some(active_version) {
            continue;
        }
        let mtime = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(UNIX_EPOCH);
        dirs.push((path, mtime));
    }

    // Sort newest first; keep `keep_count - 1` backups alongside `active_version`
    dirs.sort_by(|a, b| b.1.cmp(&a.1));
    let backups_to_keep = keep_count.saturating_sub(1);
    for (old_dir, _) in dirs.into_iter().skip(backups_to_keep) {
        let _ = fs::remove_dir_all(old_dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_newer_version_calendar_and_semver() {
        assert!(is_newer_version("2026.10.26", "2026.11.01"));
        assert!(!is_newer_version("2026.11.01", "2026.11.01"));
        assert!(!is_newer_version("2026.11.01", "2026.10.26"));
        assert!(is_newer_version("2.1.3", "v2.1.4"));
        assert!(is_newer_version("0.3.0-beta", "0.6.0"));
    }

    #[test]
    fn test_parse_sha256sums() {
        let sample = "\
e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  yt-dlp_linux
aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  yt-dlp_macos
";
        assert_eq!(
            parse_sha256sums(sample, "yt-dlp_linux").as_deref(),
            Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
        );
        assert!(parse_sha256sums(sample, "missing").is_none());
    }
}

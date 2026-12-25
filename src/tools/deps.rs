use crate::config::AppSettings;
use crate::model::DownloaderEngine;
use crate::tools::paths::Tool;
use crate::tools::resolver::{resolve_tool, BinarySource, ResolvedBinary};
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DepState {
    Ok {
        version: String,
        source: BinarySource,
    },
    Missing,
    Broken(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FixAction {
    Install(Tool),
    Browse(Tool),
    CopyFfmpegInstall,
    OpenDocs(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepStatus {
    pub tool: Option<Tool>,
    pub name: &'static str,
    pub state: DepState,
    pub required_for: &'static str,
    pub fix: Option<FixAction>,
}

#[derive(Debug, Clone)]
pub struct DoctorReport {
    pub ytdlp: Option<ResolvedBinary>,
    pub m3u8dl: Option<ResolvedBinary>,
    pub ffmpeg: Option<ResolvedBinary>,
    pub js_runtime: Option<ResolvedBinary>,
    pub deps: Vec<DepStatus>,
}

/// Runs all dependency ("doctor") checks: yt-dlp, N_m3u8DL-RE, ffmpeg, JS runtime, and impersonation.
pub fn run_checks(settings: &AppSettings) -> DoctorReport {
    let ytdlp = resolve_tool(Tool::YtDlp, settings);
    let m3u8dl = resolve_tool(Tool::M3u8Dl, settings);
    let ffmpeg = resolve_tool(Tool::Ffmpeg, settings);
    let js_runtime = resolve_tool(Tool::JsRuntime, settings);

    let impersonation_targets = ytdlp
        .as_ref()
        .filter(|r| r.runnable)
        .map(|r| probe_impersonation_targets(&r.path))
        .unwrap_or(0);

    let mut deps = Vec::with_capacity(5);

    deps.push(status_from_resolved(
        Tool::YtDlp,
        "yt-dlp",
        "yt-dlp engine",
        &ytdlp,
        FixAction::Install(Tool::YtDlp),
    ));

    deps.push(status_from_resolved(
        Tool::M3u8Dl,
        "N_m3u8DL-RE",
        "N_m3u8DL-RE engine",
        &m3u8dl,
        FixAction::Install(Tool::M3u8Dl),
    ));

    // ffmpeg is detect-only; never downloaded
    deps.push(status_from_resolved(
        Tool::Ffmpeg,
        "ffmpeg",
        "Muxing & merging (both engines)",
        &ffmpeg,
        FixAction::CopyFfmpegInstall,
    ));

    deps.push(status_from_resolved(
        Tool::JsRuntime,
        "JS Runtime (Deno / Node / Bun)",
        "YouTube downloads",
        &js_runtime,
        FixAction::Install(Tool::JsRuntime),
    ));

    // Impersonation target check
    let imp_state = if ytdlp.as_ref().is_none_or(|r| !r.runnable) {
        DepState::Missing
    } else if impersonation_targets > 0 {
        DepState::Ok {
            version: format!("{} target(s)", impersonation_targets),
            source: ytdlp
                .as_ref()
                .map(|r| r.source)
                .unwrap_or(BinarySource::System),
        }
    } else {
        DepState::Broken("No curl_cffi impersonate targets available".to_string())
    };
    deps.push(DepStatus {
        tool: None,
        name: "yt-dlp Impersonation",
        state: imp_state.clone(),
        required_for: "Cloudflare / anti-bot sites (optional)",
        fix: if matches!(imp_state, DepState::Ok { .. }) {
            None
        } else {
            Some(FixAction::OpenDocs(
                "https://github.com/yt-dlp/yt-dlp#impersonation",
            ))
        },
    });

    DoctorReport {
        ytdlp,
        m3u8dl,
        ffmpeg,
        js_runtime,
        deps,
    }
}

fn status_from_resolved(
    tool: Tool,
    name: &'static str,
    required_for: &'static str,
    resolved: &Option<ResolvedBinary>,
    missing_fix: FixAction,
) -> DepStatus {
    match resolved {
        Some(r) if r.runnable => DepStatus {
            tool: Some(tool),
            name,
            state: DepState::Ok {
                version: r
                    .version
                    .clone()
                    .unwrap_or_else(|| "unknown".to_string()),
                source: r.source,
            },
            required_for,
            fix: None,
        },
        Some(r) => DepStatus {
            tool: Some(tool),
            name,
            state: DepState::Broken(format!(
                "Failed to run {}",
                r.path.to_string_lossy()
            )),
            required_for,
            fix: Some(missing_fix),
        },
        None => DepStatus {
            tool: Some(tool),
            name,
            state: DepState::Missing,
            required_for,
            fix: Some(missing_fix),
        },
    }
}

fn probe_impersonation_targets(ytdlp_path: &Path) -> usize {
    let output = match Command::new(ytdlp_path)
        .arg("--list-impersonate-targets")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
    {
        Ok(o) if o.status.success() => o,
        _ => return 0,
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut past_sep = false;
    let mut count = 0usize;
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("----") {
            past_sep = true;
            continue;
        }
        if past_sep && !trimmed.is_empty() && !trimmed.contains("(unavailable)") {
            count += 1;
        }
    }
    count
}

/// Returns `true` if `url` points to a YouTube domain that requires a JS runtime.
pub fn is_youtube_url(url: &str) -> bool {
    let lower = url.trim().to_lowercase();
    lower.contains("youtube.com/")
        || lower.contains("youtu.be/")
        || lower.contains("music.youtube.com/")
        || lower.ends_with("youtube.com")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockingIssue {
    pub message: String,
    pub fix: FixAction,
}

/// Evaluates the blocking policy before starting a download:
/// - Missing ffmpeg: blocks every download.
/// - Missing/broken selected engine binary: blocks downloads for that engine.
/// - Missing JS runtime: blocks YouTube URLs only (yt-dlp).
pub fn check_download_prerequisites(
    report: &DoctorReport,
    engine: DownloaderEngine,
    url: &str,
) -> Option<BlockingIssue> {
    if report.ffmpeg.as_ref().is_none_or(|r| !r.runnable) {
        return Some(BlockingIssue {
            message: "ffmpeg is required for muxing/merging. Install via your package manager."
                .to_string(),
            fix: FixAction::CopyFfmpegInstall,
        });
    }

    match engine {
        DownloaderEngine::YtDlp => {
            if report.ytdlp.as_ref().is_none_or(|r| !r.runnable) {
                return Some(BlockingIssue {
                    message: "yt-dlp is not installed or failed to run.".to_string(),
                    fix: FixAction::Install(Tool::YtDlp),
                });
            }
            if is_youtube_url(url) && report.js_runtime.as_ref().is_none_or(|r| !r.runnable) {
                return Some(BlockingIssue {
                    message: "YouTube downloads require a JavaScript runtime (Deno).".to_string(),
                    fix: FixAction::Install(Tool::JsRuntime),
                });
            }
        }
        DownloaderEngine::Nm3u8dlRe => {
            if report.m3u8dl.as_ref().is_none_or(|r| !r.runnable) {
                return Some(BlockingIssue {
                    message: "N_m3u8DL-RE is not installed or failed to run.".to_string(),
                    fix: FixAction::Install(Tool::M3u8Dl),
                });
            }
        }
    }

    None
}

/// Returns copy-ready OS-appropriate install commands for ffmpeg.
pub fn ffmpeg_install_instructions() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "Windows (winget): winget install Gyan.FFmpeg  |  Chocolatey: choco install ffmpeg"
    }
    #[cfg(target_os = "macos")]
    {
        "macOS (Homebrew): brew install ffmpeg"
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        "Ubuntu/Debian: sudo apt install ffmpeg  |  Fedora: sudo dnf install ffmpeg  |  Arch: sudo pacman -S ffmpeg"
    }
}

/// Maps known stderr/stdout error lines from `yt-dlp` or `N_m3u8DL-RE` to short actionable hints.
pub fn infer_error_hint(logs: &[String], fallback: &str) -> String {
    let joined = logs.join("\n").to_lowercase();

    if joined.contains("ffmpeg not found")
        || joined.contains("ffprobe and ffmpeg not found")
        || joined.contains("please install ffmpeg")
        || joined.contains("ffmpeg is not installed")
    {
        return "Missing ffmpeg — install via apt/dnf/pacman".to_string();
    }
    if joined.contains("no supported javascript runtime")
        || joined.contains("js-runtimes")
        || joined.contains("js challenge")
        || joined.contains("n challenge solving failed")
    {
        return "Missing JS runtime for YouTube — install Deno in Settings → Tools".to_string();
    }
    if joined.contains("impersonate") && (joined.contains("unavailable") || joined.contains("not available")) {
        return "Site requires browser impersonation (curl_cffi)".to_string();
    }
    if joined.contains("http error 403") || joined.contains("403 forbidden") {
        return "HTTP 403 Forbidden — check Referer/headers, cookies, or update yt-dlp".to_string();
    }
    if joined.contains("http error 404") || joined.contains("404 not found") {
        return "HTTP 404 Not Found — link may have expired".to_string();
    }
    if joined.contains("unable to extract") || joined.contains("extractorerror") {
        return "Extractor failed — try updating yt-dlp in Settings → Tools".to_string();
    }
    if joined.contains("sign in to confirm") || joined.contains("cookies-from-browser") {
        return "Site requires login — select Browser Cookies in Advanced".to_string();
    }
    if joined.contains("connection refused")
        || joined.contains("name or service not known")
        || joined.contains("temporary failure in name resolution")
        || joined.contains("timed out")
        || joined.contains("network is unreachable")
    {
        return "Network error — check internet connection or proxy settings".to_string();
    }

    fallback.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_youtube_url() {
        assert!(is_youtube_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ"));
        assert!(is_youtube_url("https://youtu.be/dQw4w9WgXcQ"));
        assert!(is_youtube_url("https://music.youtube.com/watch?v=abc"));
        assert!(!is_youtube_url("https://example.com/video.m3u8"));
    }

    #[test]
    fn test_infer_error_hint() {
        assert!(infer_error_hint(
            &["ERROR: ffmpeg not found. Please install or provide the path".to_string()],
            "Exited with code 1"
        )
        .contains("Missing ffmpeg"));

        assert!(infer_error_hint(
            &["WARNING: No supported JavaScript runtime could be found".to_string()],
            "Exited with code 1"
        )
        .contains("Deno"));

        assert!(infer_error_hint(
            &["ERROR: HTTP Error 403: Forbidden".to_string()],
            "Exited with code 1"
        )
        .contains("403"));
    }
}

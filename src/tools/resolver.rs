use crate::config::AppSettings;
use crate::tools::paths::{read_managed_active_exe, Tool};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinarySource {
    Custom,
    Managed,
    System,
}

impl BinarySource {
    pub const fn label(self) -> &'static str {
        match self {
            BinarySource::Custom => "Custom",
            BinarySource::Managed => "Managed",
            BinarySource::System => "System",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedBinary {
    pub path: PathBuf,
    pub source: BinarySource,
    pub version: Option<String>,
    pub runnable: bool,
    /// For JS runtimes, records which runtime matched (`"deno"`, `"node"`, or `"bun"`).
    pub runtime_kind: Option<&'static str>,
}

/// Fast path-only lookup (`Custom -> Managed -> System PATH`) without spawning `--version`.
/// Safe to call on the UI thread (e.g., for CLI preview or launching a subprocess).
pub fn resolve_tool_path(tool: Tool, settings: &AppSettings) -> Option<PathBuf> {
    if let Some(custom) = settings.tool_settings(tool).custom_path.as_ref() {
        if !custom.as_os_str().is_empty() {
            return Some(custom.clone());
        }
    }

    if let Some(managed_exe) = read_managed_active_exe(tool) {
        return Some(managed_exe);
    }

    match tool {
        Tool::JsRuntime => {
            for candidate in ["deno", "node", "bun"] {
                if let Ok(found) = which::which(candidate) {
                    return Some(found);
                }
            }
            None
        }
        Tool::YtDlp | Tool::M3u8Dl | Tool::Ffmpeg => which::which(tool.exe_name()).ok(),
    }
}

/// Resolves a tool in strict priority order:
/// 1. Custom path from settings
/// 2. Managed install (`<data_dir>/bin/<tool>/<version>/<exe>` via `current.txt`)
/// 3. System executable on `PATH` (via `which`)
///
/// Always probes `--version` before marking `runnable = true`. Never relies on shell aliases.
pub fn resolve_tool(tool: Tool, settings: &AppSettings) -> Option<ResolvedBinary> {
    // 1. Custom path
    if let Some(custom) = settings.tool_settings(tool).custom_path.as_ref() {
        if !custom.as_os_str().is_empty() {
            let (runnable, version) = probe_version(tool, custom);
            let runtime_kind = if tool == Tool::JsRuntime {
                infer_js_runtime_kind(custom)
            } else {
                None
            };
            return Some(ResolvedBinary {
                path: custom.clone(),
                source: BinarySource::Custom,
                version,
                runnable,
                runtime_kind,
            });
        }
    }

    // 2. Managed install
    if let Some(managed_exe) = read_managed_active_exe(tool) {
        let (runnable, version) = probe_version(tool, &managed_exe);
        let runtime_kind = if tool == Tool::JsRuntime {
            Some("deno")
        } else {
            None
        };
        return Some(ResolvedBinary {
            path: managed_exe,
            source: BinarySource::Managed,
            version,
            runnable,
            runtime_kind,
        });
    }

    // 3. System PATH via `which`
    match tool {
        Tool::JsRuntime => {
            for candidate in ["deno", "node", "bun"] {
                if let Ok(found) = which::which(candidate) {
                    let (runnable, version) = probe_version(Tool::JsRuntime, &found);
                    return Some(ResolvedBinary {
                        path: found,
                        source: BinarySource::System,
                        version,
                        runnable,
                        runtime_kind: Some(candidate),
                    });
                }
            }
            None
        }
        Tool::YtDlp | Tool::M3u8Dl | Tool::Ffmpeg => {
            let found = which::which(tool.exe_name()).ok()?;
            let (runnable, version) = probe_version(tool, &found);
            Some(ResolvedBinary {
                path: found,
                source: BinarySource::System,
                version,
                runnable,
                runtime_kind: None,
            })
        }
    }
}

/// Probes a binary with `--version` (or `-version` for ffmpeg) without using a shell.
pub fn probe_version(tool: Tool, path: &Path) -> (bool, Option<String>) {
    if !path.is_file() {
        return (false, None);
    }

    let flag = match tool {
        Tool::Ffmpeg => "-version",
        Tool::YtDlp | Tool::M3u8Dl | Tool::JsRuntime => "--version",
    };

    let output = match Command::new(path)
        .arg(flag)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
    {
        Ok(o) => o,
        Err(_) => return (false, None),
    };

    if !output.status.success() {
        return (false, None);
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let first_line = stdout
        .lines()
        .chain(stderr.lines())
        .map(str::trim)
        .find(|l| !l.is_empty());

    let parsed = first_line.map(|line| normalize_version_line(tool, line));
    (true, parsed)
}

fn normalize_version_line(tool: Tool, line: &str) -> String {
    match tool {
        Tool::Ffmpeg => {
            // "ffmpeg version 7.1.1 Copyright ..." -> "7.1.1"
            line.split_whitespace()
                .nth(2)
                .map(|s| s.to_string())
                .unwrap_or_else(|| line.to_string())
        }
        Tool::JsRuntime => {
            // "deno 2.1.4 (..." -> "2.1.4"; "v22.11.0" -> "22.11.0"
            if let Some(rest) = line.strip_prefix("deno ") {
                rest.split_whitespace()
                    .next()
                    .unwrap_or(rest)
                    .to_string()
            } else {
                line.trim_start_matches('v').to_string()
            }
        }
        Tool::M3u8Dl => {
            // "N_m3u8DL-RE (Beta version) 20260628" or "0.3.0-beta"
            line.trim().to_string()
        }
        Tool::YtDlp => line.trim().to_string(),
    }
}

fn infer_js_runtime_kind(path: &Path) -> Option<&'static str> {
    let name = path.file_name()?.to_str()?.to_lowercase();
    if name.contains("deno") {
        Some("deno")
    } else if name.contains("node") {
        Some("node")
    } else if name.contains("bun") {
        Some("bun")
    } else {
        Some("deno")
    }
}

/// Checks if a resolved JS runtime is NOT on `PATH` and therefore needs to be passed explicitly
/// to `yt-dlp` via `--js-runtimes RUNTIME:PATH`.
pub fn ytdlp_explicit_js_runtime_arg(resolved: &ResolvedBinary) -> Option<String> {
    if !resolved.runnable {
        return None;
    }
    let kind = resolved.runtime_kind.unwrap_or("deno");
    // Always pass explicit path for Custom or Managed runtimes so yt-dlp finds them even if not in PATH
    match resolved.source {
        BinarySource::Custom | BinarySource::Managed => {
            Some(format!("{}:{}", kind, resolved.path.to_string_lossy()))
        }
        BinarySource::System => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_version_lines() {
        assert_eq!(
            normalize_version_line(Tool::Ffmpeg, "ffmpeg version 7.1.1 Copyright (c) 2000-2024"),
            "7.1.1"
        );
        assert_eq!(
            normalize_version_line(Tool::JsRuntime, "deno 2.1.4 (stable, release, x86_64)"),
            "2.1.4"
        );
        assert_eq!(
            normalize_version_line(Tool::JsRuntime, "v22.11.0"),
            "22.11.0"
        );
        assert_eq!(normalize_version_line(Tool::YtDlp, "2026.10.26"), "2026.10.26");
    }
}

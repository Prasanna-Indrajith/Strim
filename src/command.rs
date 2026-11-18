use crate::model::{DownloadConfig, DownloaderEngine, HeaderEntry};
use std::path::Path;

/// Builds the exact command-line arguments to pass to the selected engine (`yt-dlp` or `N_m3u8DL-RE`).
pub fn build_cli_args(config: &DownloadConfig) -> Vec<String> {
    match config.engine {
        DownloaderEngine::YtDlp => build_ytdlp_args(config),
        DownloaderEngine::Nm3u8dlRe => build_nm3u8dl_args(config),
    }
}

fn build_ytdlp_args(config: &DownloadConfig) -> Vec<String> {
    let mut args = Vec::new();

    // 1. Clean progress lines for background parser
    args.push("--newline".to_string());
    args.push("--progress".to_string());
    args.push("--no-colors".to_string());

    // 2. Concurrent fragment downloads (-N)
    if config.thread_count > 1 {
        args.push("-N".to_string());
        args.push(config.thread_count.to_string());
    }

    // 3. Retry count
    if config.retry_count > 0 {
        args.push("-R".to_string());
        args.push(config.retry_count.to_string());
        args.push("--fragment-retries".to_string());
        args.push(config.retry_count.to_string());
    }

    // 4. Headers (--add-header "Key: Value")
    for header in &config.headers {
        if header.enabled && !header.key.trim().is_empty() {
            args.push("--add-header".to_string());
            args.push(header.to_cli_header());
        }
    }

    // 5. Optional browser cookies (--cookies-from-browser firefox/chrome/...)
    if !config.cookies_from_browser.trim().is_empty() {
        args.push("--cookies-from-browser".to_string());
        args.push(config.cookies_from_browser.trim().to_string());
    }

    // 6. Output directory (-P) & Output filename template (-o)
    if !config.save_dir.as_os_str().is_empty() {
        args.push("-P".to_string());
        args.push(config.save_dir.to_string_lossy().to_string());
    }

    args.push("-o".to_string());
    if config.use_auto_title || config.save_name.trim().is_empty() {
        args.push("%(title)s.%(ext)s".to_string());
    } else {
        args.push(format!("{}.%(ext)s", config.save_name.trim()));
    }

    // 7. Merge container format (--merge-output-format mp4/mkv)
    if let Some(ext) = config.mux_format.as_ytdlp_ext() {
        args.push("--merge-output-format".to_string());
        args.push(ext.to_string());
    }

    // 8. Optional speed limit & time range
    if !config.max_speed.trim().is_empty() {
        args.push("-r".to_string());
        args.push(config.max_speed.trim().to_string());
    }
    if !config.custom_range.trim().is_empty() {
        args.push("--download-sections".to_string());
        let range = config.custom_range.trim();
        if range.starts_with('*') {
            args.push(range.to_string());
        } else {
            args.push(format!("*{}", range));
        }
    }

    // 9. Target URL
    args.push(config.url.trim().to_string());

    args
}

fn build_nm3u8dl_args(config: &DownloadConfig) -> Vec<String> {
    let mut args = Vec::new();

    // 1. Input URL or file
    args.push(config.url.trim().to_string());

    // 2. Always disable ANSI color codes so background stdout/stderr parsing is clean
    args.push("--no-ansi-color".to_string());

    // 3. Headers (-H)
    for header in &config.headers {
        if header.enabled && !header.key.trim().is_empty() {
            args.push("-H".to_string());
            args.push(header.to_cli_header());
        }
    }

    // 4. Save name & directories
    if !config.save_name.trim().is_empty() {
        args.push("--save-name".to_string());
        args.push(config.save_name.trim().to_string());
    }

    if !config.save_dir.as_os_str().is_empty() {
        args.push("--save-dir".to_string());
        args.push(config.save_dir.to_string_lossy().to_string());
    }

    // 5. Core boolean flags
    if config.auto_select {
        args.push("--auto-select".to_string());
    }
    if config.no_log {
        args.push("--no-log".to_string());
    }
    if config.binary_merge {
        args.push("--binary-merge".to_string());
    }
    if config.concurrent_download {
        args.push("-mt".to_string());
    }
    if !config.del_after_done {
        args.push("--del-after-done".to_string());
        args.push("false".to_string());
    }

    // 6. Thread & retry counts
    if config.thread_count > 0 {
        args.push("--thread-count".to_string());
        args.push(config.thread_count.to_string());
    }
    if config.retry_count > 0 {
        args.push("--download-retry-count".to_string());
        args.push(config.retry_count.to_string());
    }

    // 7. Optional speed limit & custom range
    if !config.max_speed.trim().is_empty() {
        args.push("-R".to_string());
        args.push(config.max_speed.trim().to_string());
    }
    if !config.custom_range.trim().is_empty() {
        args.push("--custom-range".to_string());
        args.push(config.custom_range.trim().to_string());
    }

    // 8. Muxing after done (-M format=mp4)
    if let Some(mux_str) = config.mux_format.as_cli_str() {
        args.push("-M".to_string());
        args.push(mux_str.to_string());
    }

    args
}

/// Formats a human-readable multiline shell command preview for the selected engine.
pub fn format_shell_preview(binary_path: &Path, config: &DownloadConfig) -> String {
    match config.engine {
        DownloaderEngine::YtDlp => format_ytdlp_preview(binary_path, config),
        DownloaderEngine::Nm3u8dlRe => format_nm3u8dl_preview(binary_path, config),
    }
}

fn format_ytdlp_preview(binary_path: &Path, config: &DownloadConfig) -> String {
    let bin = binary_path.to_string_lossy();
    let mut lines = Vec::new();
    lines.push(format!("{} '{}'", bin, config.url.trim()));

    if config.thread_count > 1 {
        lines.push(format!("  -N {}", config.thread_count));
    }

    for header in &config.headers {
        if header.enabled && !header.key.trim().is_empty() {
            lines.push(format!("  --add-header '{}'", header.to_cli_header()));
        }
    }

    if !config.cookies_from_browser.trim().is_empty() {
        lines.push(format!(
            "  --cookies-from-browser {}",
            config.cookies_from_browser.trim()
        ));
    }

    if !config.save_dir.as_os_str().is_empty() {
        lines.push(format!("  -P '{}'", config.save_dir.to_string_lossy()));
    }

    if config.use_auto_title || config.save_name.trim().is_empty() {
        lines.push("  -o '%(title)s.%(ext)s'".to_string());
    } else {
        lines.push(format!("  -o '{}.%(ext)s'", config.save_name.trim()));
    }

    if let Some(ext) = config.mux_format.as_ytdlp_ext() {
        lines.push(format!("  --merge-output-format {}", ext));
    }

    if !config.custom_range.trim().is_empty() {
        lines.push(format!(
            "  --download-sections '*{}'",
            config.custom_range.trim().trim_start_matches('*')
        ));
    }

    lines.join(" \\\n")
}

fn format_nm3u8dl_preview(binary_path: &Path, config: &DownloadConfig) -> String {
    let bin = binary_path.to_string_lossy();
    let mut lines = Vec::new();
    lines.push(format!("{} '{}'", bin, config.url.trim()));

    for header in &config.headers {
        if header.enabled && !header.key.trim().is_empty() {
            lines.push(format!("  -H '{}'", header.to_cli_header()));
        }
    }

    if !config.save_name.trim().is_empty() {
        lines.push(format!("  --save-name '{}'", config.save_name.trim()));
    }

    if !config.save_dir.as_os_str().is_empty() {
        lines.push(format!(
            "  --save-dir '{}'",
            config.save_dir.to_string_lossy()
        ));
    }

    if config.auto_select {
        lines.push("  --auto-select".to_string());
    }
    if config.no_log {
        lines.push("  --no-log".to_string());
    }
    if config.binary_merge {
        lines.push("  --binary-merge".to_string());
    }
    if config.concurrent_download {
        lines.push("  -mt".to_string());
    }
    if config.thread_count != 8 {
        lines.push(format!("  --thread-count {}", config.thread_count));
    }
    if config.retry_count != 3 {
        lines.push(format!("  --download-retry-count {}", config.retry_count));
    }
    if !config.max_speed.trim().is_empty() {
        lines.push(format!("  -R '{}'", config.max_speed.trim()));
    }
    if !config.custom_range.trim().is_empty() {
        lines.push(format!("  --custom-range '{}'", config.custom_range.trim()));
    }

    if let Some(mux_str) = config.mux_format.as_cli_str() {
        lines.push(format!("  -M {}", mux_str));
    }

    lines.join(" \\\n")
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ParsedInput {
    pub url: Option<String>,
    pub headers: Vec<HeaderEntry>,
    pub save_name: Option<String>,
}

/// Parses a pasted string which can be:
/// - A plain URL (`https://.../master.m3u8` or `https://www.pornhub.com/view_video.php?viewkey=...`)
/// - A browser "Copy as cURL" command (`curl 'https://...' -H 'Referer: ...'`)
/// - An `N_m3u8DL-RE` or `yt-dlp` CLI snippet
pub fn parse_smart_input(input: &str) -> ParsedInput {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return ParsedInput::default();
    }

    if !trimmed.contains('\n')
        && (trimmed.starts_with("http://") || trimmed.starts_with("https://"))
        && !trimmed.contains(" -H ")
        && !trimmed.contains(" --header ")
        && !trimmed.contains(" --add-header ")
    {
        return ParsedInput {
            url: Some(trimmed.to_string()),
            headers: Vec::new(),
            save_name: None,
        };
    }

    let normalized = trimmed.replace("\\\r\n", " ").replace("\\\n", " ");
    let tokens = tokenize_shell(&normalized);

    let mut result = ParsedInput::default();
    let mut i = 0;
    while i < tokens.len() {
        let token = &tokens[i];
        match token.as_str() {
            "-H" | "--header" | "--add-header" => {
                if let Some(val) = tokens.get(i + 1) {
                    if let Some((k, v)) = val.split_once(':') {
                        result
                            .headers
                            .push(HeaderEntry::new(k.trim(), v.trim(), true));
                    }
                    i += 2;
                    continue;
                }
            }
            "--save-name" | "-o" | "--output" => {
                if let Some(val) = tokens.get(i + 1) {
                    let clean = val
                        .trim()
                        .trim_end_matches(".%(ext)s")
                        .trim_end_matches(".mp4")
                        .trim_end_matches(".mkv");
                    if !clean.contains("%(") {
                        result.save_name = Some(clean.to_string());
                    }
                    i += 2;
                    continue;
                }
            }
            "-b" | "--cookie" => {
                if let Some(val) = tokens.get(i + 1) {
                    result
                        .headers
                        .push(HeaderEntry::new("Cookie", val.trim(), true));
                    i += 2;
                    continue;
                }
            }
            "-A" | "--user-agent" => {
                if let Some(val) = tokens.get(i + 1) {
                    result
                        .headers
                        .push(HeaderEntry::new("User-Agent", val.trim(), true));
                    i += 2;
                    continue;
                }
            }
            "-e" | "--referer" => {
                if let Some(val) = tokens.get(i + 1) {
                    result
                        .headers
                        .push(HeaderEntry::new("Referer", val.trim(), true));
                    i += 2;
                    continue;
                }
            }
            _ => {
                if (token.starts_with("http://") || token.starts_with("https://"))
                    && result.url.is_none()
                {
                    result.url = Some(token.clone());
                }
            }
        }
        i += 1;
    }

    result
}

fn tokenize_shell(s: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut chars = s.chars().peekable();
    let mut in_single = false;
    let mut in_double = false;

    while let Some(c) = chars.next() {
        match c {
            '\'' if !in_double => {
                in_single = !in_single;
            }
            '"' if !in_single => {
                in_double = !in_double;
            }
            '\\' if !in_single => {
                if let Some(next_c) = chars.next() {
                    current.push(next_c);
                }
            }
            c if c.is_whitespace() && !in_single && !in_double => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(c),
        }
    }

    if !current.is_empty() {
        tokens.push(current);
    }

    tokens
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{DownloaderEngine, MuxFormat};

    #[test]
    fn test_build_cli_args_matches_example_md() {
        let mut cfg = DownloadConfig::default();
        cfg.engine = DownloaderEngine::Nm3u8dlRe;
        cfg.url = "https://example.com/master.m3u8".to_string();
        cfg.save_name = "1".to_string();
        cfg.mux_format = MuxFormat::Mp4;

        let args = build_cli_args(&cfg);
        assert_eq!(args[0], "https://example.com/master.m3u8");
        assert!(args.contains(&"--no-ansi-color".to_string()));
        assert!(args.contains(&"--auto-select".to_string()));
        assert!(args.contains(&"--no-log".to_string()));
        assert!(args.contains(&"--binary-merge".to_string()));
        assert!(args.contains(&"format=mp4".to_string()));
        assert!(args.contains(&"Referer: https://www.pornhub.com/".to_string()));
    }

    #[test]
    fn test_build_ytdlp_args() {
        let mut cfg = DownloadConfig::default();
        cfg.engine = DownloaderEngine::YtDlp;
        cfg.url = "https://www.pornhub.com/view_video.php?viewkey=69987610a3425".to_string();
        cfg.save_name = "my_video".to_string();
        cfg.mux_format = MuxFormat::Mp4;

        let args = build_cli_args(&cfg);
        assert!(args.contains(&"--newline".to_string()));
        assert!(args.contains(&"-N".to_string()));
        assert!(args.contains(&"my_video.%(ext)s".to_string()));
        assert!(args.contains(&"--merge-output-format".to_string()));
        assert!(args.contains(&"mp4".to_string()));
        assert_eq!(
            args.last().map(String::as_str),
            Some("https://www.pornhub.com/view_video.php?viewkey=69987610a3425")
        );
    }

    #[test]
    fn test_parse_smart_input_curl_and_example() {
        let snippet = r#"
./N_m3u8DL-RE 'https://cdn.example.com/hls/video.m3u8?token=123' \
  -H 'Referer: https://www.pornhub.com/' \
  -H 'Origin: https://www.pornhub.com' \
  -H 'User-Agent: Mozilla/5.0' \
  --save-name '42'
"#;
        let parsed = parse_smart_input(snippet);
        assert_eq!(
            parsed.url.as_deref(),
            Some("https://cdn.example.com/hls/video.m3u8?token=123")
        );
        assert_eq!(parsed.save_name.as_deref(), Some("42"));
        assert_eq!(parsed.headers.len(), 3);
        assert_eq!(parsed.headers[0].key, "Referer");
        assert_eq!(parsed.headers[0].value, "https://www.pornhub.com/");
    }
}

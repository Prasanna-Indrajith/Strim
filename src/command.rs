use crate::model::{DownloadConfig, DownloaderEngine, HeaderEntry, ProxyMode, VideoQuality};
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

    // 4. Quality / Resolution / Audio extraction (-f / -x)
    if let Some(fmt_sel) = config.quality.ytdlp_format_selector() {
        args.push("-f".to_string());
        args.push(fmt_sel);
    }
    match config.quality {
        VideoQuality::AudioMp3 => {
            args.push("-x".to_string());
            args.push("--audio-format".to_string());
            args.push("mp3".to_string());
            args.push("--audio-quality".to_string());
            args.push("0".to_string());
        }
        VideoQuality::AudioM4a => {
            args.push("-x".to_string());
            args.push("--audio-format".to_string());
            args.push("m4a".to_string());
            args.push("--audio-quality".to_string());
            args.push("0".to_string());
        }
        _ => {}
    }

    // 5. Subtitles & SponsorBlock
    if config.download_subtitles {
        args.push("--write-subs".to_string());
        args.push("--write-auto-subs".to_string());
        if !config.quality.is_audio_only() {
            args.push("--embed-subs".to_string());
        }
    }
    if config.sponsorblock_remove {
        args.push("--sponsorblock-remove".to_string());
        args.push("all".to_string());
    }

    // 6. Headers (--add-header "Key: Value")
    for header in &config.headers {
        if header.enabled && !header.key.trim().is_empty() {
            args.push("--add-header".to_string());
            args.push(header.to_cli_header());
        }
    }

    // 7. Optional browser cookies (--cookies-from-browser firefox/chrome/...)
    if !config.cookies_from_browser.trim().is_empty() {
        args.push("--cookies-from-browser".to_string());
        args.push(config.cookies_from_browser.trim().to_string());
    }

    // 8. Output directory (-P) & Output filename template (-o)
    if !config.save_dir.as_os_str().is_empty() {
        args.push("-P".to_string());
        args.push(config.save_dir.to_string_lossy().to_string());
    }

    args.push("-o".to_string());
    let out_stem = config.effective_save_name();
    args.push(format!("{}.%(ext)s", out_stem));

    // 9. Merge container format (--merge-output-format mp4/mkv) for video downloads
    if !config.quality.is_audio_only() {
        if let Some(ext) = config.mux_format.as_ytdlp_ext() {
            args.push("--merge-output-format".to_string());
            args.push(ext.to_string());
        }
    }

    // 10. Optional speed limit, skip-if-exists, proxy, & time range
    if config.skip_if_exists {
        args.push("--no-overwrites".to_string());
    }
    match config.proxy_mode {
        ProxyMode::None => {}
        ProxyMode::System => {}
        ProxyMode::Custom => {
            if !config.custom_proxy_url.trim().is_empty() {
                args.push("--proxy".to_string());
                args.push(config.custom_proxy_url.trim().to_string());
            }
        }
    }
    if !config.max_speed.trim().is_empty() {
        args.push("-r".to_string());
        args.push(config.max_speed.trim().to_string());
    }
    if let Some(range) = config.effective_trim_range() {
        args.push("--download-sections".to_string());
        if range.starts_with('*') {
            args.push(range);
        } else {
            args.push(format!("*{}", range));
        }
    }

    // 11. Target URL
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

    // 4. Save name & directories (with quality suffix appended)
    let out_stem = config.effective_save_name();
    args.push("--save-name".to_string());
    args.push(out_stem);

    if !config.save_dir.as_os_str().is_empty() {
        args.push("--save-dir".to_string());
        args.push(config.save_dir.to_string_lossy().to_string());
    }

    // 5. Resolution / Quality filter (-sv) or --auto-select
    if config.quality.is_audio_only() {
        args.push("-dv".to_string());
        args.push("all".to_string());
        args.push("-sa".to_string());
        args.push("best".to_string());
    } else if let Some(sv) = config.quality.nm3u8dl_select_video() {
        args.push("-sv".to_string());
        args.push(sv);
        args.push("-sa".to_string());
        args.push("best".to_string());
    } else if config.auto_select {
        args.push("--auto-select".to_string());
    }

    if !config.download_subtitles {
        args.push("-ds".to_string());
        args.push("all".to_string());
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

    // 7. Optional speed limit, proxy, & custom range
    match config.proxy_mode {
        ProxyMode::None => {
            args.push("--use-system-proxy".to_string());
            args.push("false".to_string());
        }
        ProxyMode::System => {
            args.push("--use-system-proxy".to_string());
            args.push("true".to_string());
        }
        ProxyMode::Custom => {
            if !config.custom_proxy_url.trim().is_empty() {
                args.push("--custom-proxy".to_string());
                args.push(config.custom_proxy_url.trim().to_string());
            }
        }
    }
    if !config.max_speed.trim().is_empty() {
        args.push("-R".to_string());
        args.push(config.max_speed.trim().to_string());
    }
    if let Some(range) = config.effective_trim_range() {
        args.push("--custom-range".to_string());
        args.push(range);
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

    if let Some(fmt_sel) = config.quality.ytdlp_format_selector() {
        lines.push(format!("  -f '{}'", fmt_sel));
    }
    match config.quality {
        VideoQuality::AudioMp3 => {
            lines.push("  -x --audio-format mp3 --audio-quality 0".to_string());
        }
        VideoQuality::AudioM4a => {
            lines.push("  -x --audio-format m4a --audio-quality 0".to_string());
        }
        _ => {}
    }

    if config.download_subtitles {
        if config.quality.is_audio_only() {
            lines.push("  --write-subs --write-auto-subs".to_string());
        } else {
            lines.push("  --write-subs --write-auto-subs --embed-subs".to_string());
        }
    }
    if config.sponsorblock_remove {
        lines.push("  --sponsorblock-remove all".to_string());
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

    lines.push(format!("  -o '{}.%(ext)s'", config.effective_save_name()));

    if !config.quality.is_audio_only() {
        if let Some(ext) = config.mux_format.as_ytdlp_ext() {
            lines.push(format!("  --merge-output-format {}", ext));
        }
    }

    if let Some(range) = config.effective_trim_range() {
        lines.push(format!(
            "  --download-sections '*{}'",
            range.trim_start_matches('*')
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

    lines.push(format!("  --save-name '{}'", config.effective_save_name()));

    if !config.save_dir.as_os_str().is_empty() {
        lines.push(format!(
            "  --save-dir '{}'",
            config.save_dir.to_string_lossy()
        ));
    }

    if config.quality.is_audio_only() {
        lines.push("  -dv all -sa best".to_string());
    } else if let Some(sv) = config.quality.nm3u8dl_select_video() {
        lines.push(format!("  -sv '{}' -sa best", sv));
    } else if config.auto_select {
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
    if let Some(range) = config.effective_trim_range() {
        lines.push(format!("  --custom-range '{}'", range));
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
    use crate::model::{DownloaderEngine, MuxFormat, VideoQuality};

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
    fn test_build_ytdlp_args_with_quality_and_arroxy_features() {
        let mut cfg = DownloadConfig::default();
        cfg.engine = DownloaderEngine::YtDlp;
        cfg.quality = VideoQuality::Q1080p;
        cfg.download_subtitles = true;
        cfg.sponsorblock_remove = true;
        cfg.url = "https://www.pornhub.com/view_video.php?viewkey=69987610a3425".to_string();
        cfg.save_name = "my_video".to_string();
        cfg.mux_format = MuxFormat::Mp4;

        let args = build_cli_args(&cfg);
        assert!(args.contains(&"--newline".to_string()));
        assert!(args.contains(&"-f".to_string()));
        assert!(args.contains(&"bestvideo[height<=1080]+bestaudio/best[height<=1080]/best".to_string()));
        assert!(args.contains(&"--write-subs".to_string()));
        assert!(args.contains(&"--sponsorblock-remove".to_string()));
        assert!(args.contains(&"my_video_1080p.%(ext)s".to_string()));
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

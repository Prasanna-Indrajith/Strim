use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DownloaderEngine {
    YtDlp,
    Nm3u8dlRe,
}

impl Default for DownloaderEngine {
    fn default() -> Self {
        DownloaderEngine::YtDlp
    }
}

impl DownloaderEngine {
    pub fn label(&self) -> &'static str {
        match self {
            DownloaderEngine::YtDlp => "yt-dlp (Page URL or M3U8)",
            DownloaderEngine::Nm3u8dlRe => "N_m3u8DL-RE (Raw M3U8/MPD)",
        }
    }

    pub fn short_label(&self) -> &'static str {
        match self {
            DownloaderEngine::YtDlp => "yt-dlp",
            DownloaderEngine::Nm3u8dlRe => "N_m3u8DL-RE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VideoQuality {
    Best,
    Q2160p,
    Q1440p,
    Q1080p,
    Q720p,
    Q480p,
    Q360p,
    Q240p,
    Q144p,
    CustomHeight(u64),
    AudioMp3,
    AudioM4a,
}

impl Default for VideoQuality {
    fn default() -> Self {
        VideoQuality::Best
    }
}

impl VideoQuality {
    pub fn from_height(h: u64) -> Self {
        match h {
            2160 => VideoQuality::Q2160p,
            1440 => VideoQuality::Q1440p,
            1080 => VideoQuality::Q1080p,
            720 => VideoQuality::Q720p,
            480 => VideoQuality::Q480p,
            360 => VideoQuality::Q360p,
            240 => VideoQuality::Q240p,
            144 => VideoQuality::Q144p,
            other => VideoQuality::CustomHeight(other),
        }
    }

    pub fn height(&self) -> Option<u64> {
        match self {
            VideoQuality::Q2160p => Some(2160),
            VideoQuality::Q1440p => Some(1440),
            VideoQuality::Q1080p => Some(1080),
            VideoQuality::Q720p => Some(720),
            VideoQuality::Q480p => Some(480),
            VideoQuality::Q360p => Some(360),
            VideoQuality::Q240p => Some(240),
            VideoQuality::Q144p => Some(144),
            VideoQuality::CustomHeight(h) => Some(*h),
            VideoQuality::Best | VideoQuality::AudioMp3 | VideoQuality::AudioM4a => None,
        }
    }

    pub fn label(&self) -> String {
        match self {
            VideoQuality::Best => "Best".to_string(),
            VideoQuality::Q2160p => "2160p (4K)".to_string(),
            VideoQuality::Q1440p => "1440p (2K)".to_string(),
            VideoQuality::Q1080p => "1080p".to_string(),
            VideoQuality::Q720p => "720p".to_string(),
            VideoQuality::Q480p => "480p".to_string(),
            VideoQuality::Q360p => "360p".to_string(),
            VideoQuality::Q240p => "240p".to_string(),
            VideoQuality::Q144p => "144p".to_string(),
            VideoQuality::CustomHeight(h) => format!("{}p", h),
            VideoQuality::AudioMp3 => "Audio (MP3)".to_string(),
            VideoQuality::AudioM4a => "Audio (M4A)".to_string(),
        }
    }

    /// Suffix appended to the end of the output filename (e.g., `_1080p`, `_240p`, `_best`).
    pub fn filename_suffix(&self) -> String {
        match self {
            VideoQuality::Best => "_best".to_string(),
            VideoQuality::Q2160p => "_2160p".to_string(),
            VideoQuality::Q1440p => "_1440p".to_string(),
            VideoQuality::Q1080p => "_1080p".to_string(),
            VideoQuality::Q720p => "_720p".to_string(),
            VideoQuality::Q480p => "_480p".to_string(),
            VideoQuality::Q360p => "_360p".to_string(),
            VideoQuality::Q240p => "_240p".to_string(),
            VideoQuality::Q144p => "_144p".to_string(),
            VideoQuality::CustomHeight(h) => format!("_{}p", h),
            VideoQuality::AudioMp3 => "_audio".to_string(),
            VideoQuality::AudioM4a => "_audio".to_string(),
        }
    }

    pub fn is_audio_only(&self) -> bool {
        matches!(self, VideoQuality::AudioMp3 | VideoQuality::AudioM4a)
    }

    pub fn ytdlp_format_selector(&self) -> Option<String> {
        if self.is_audio_only() {
            return Some("bestaudio/best".to_string());
        }
        self.height().map(|h| {
            format!(
                "bestvideo[height<={}]+bestaudio/best[height<={}]/best",
                h, h
            )
        })
    }

    pub fn nm3u8dl_select_video(&self) -> Option<String> {
        self.height().map(|h| format!("res=\"{}\":for=best", h))
    }
}

#[derive(Debug, Clone, Default)]
pub struct FetchedMediaInfo {
    pub title: String,
    pub uploader: String,
    pub duration_str: String,
    pub resolutions: Vec<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MuxFormat {
    Mp4,
    Mkv,
    Ts,
    None,
}

impl MuxFormat {
    pub fn as_cli_str(&self) -> Option<&'static str> {
        match self {
            MuxFormat::Mp4 => Some("format=mp4"),
            MuxFormat::Mkv => Some("format=mkv"),
            MuxFormat::Ts => Some("format=ts"),
            MuxFormat::None => None,
        }
    }

    pub fn as_ytdlp_ext(&self) -> Option<&'static str> {
        match self {
            MuxFormat::Mp4 => Some("mp4"),
            MuxFormat::Mkv => Some("mkv"),
            MuxFormat::Ts => None,
            MuxFormat::None => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeaderEntry {
    pub key: String,
    pub value: String,
    pub enabled: bool,
}

impl HeaderEntry {
    pub fn new(key: impl Into<String>, value: impl Into<String>, enabled: bool) -> Self {
        Self {
            key: key.into(),
            value: value.into(),
            enabled,
        }
    }

    pub fn to_cli_header(&self) -> String {
        format!("{}: {}", self.key.trim(), self.value.trim())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProxyMode {
    None,
    System,
    Custom,
}

impl Default for ProxyMode {
    fn default() -> Self {
        ProxyMode::None
    }
}

impl ProxyMode {
    pub fn label(&self) -> &'static str {
        match self {
            ProxyMode::None => "None",
            ProxyMode::System => "System",
            ProxyMode::Custom => "Custom",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadConfig {
    #[serde(default)]
    pub engine: DownloaderEngine,
    #[serde(default)]
    pub quality: VideoQuality,
    pub url: String,
    pub save_name: String,
    #[serde(default)]
    pub use_auto_title: bool,
    pub save_dir: PathBuf,
    pub headers: Vec<HeaderEntry>,
    pub auto_select: bool,
    pub no_log: bool,
    pub binary_merge: bool,
    pub concurrent_download: bool,
    pub del_after_done: bool,
    pub mux_format: MuxFormat,
    pub thread_count: u32,
    pub retry_count: u32,
    pub max_speed: String,
    pub custom_range: String,
    #[serde(default)]
    pub trim_enabled: bool,
    #[serde(default)]
    pub trim_start: String,
    #[serde(default)]
    pub trim_end: String,
    #[serde(default)]
    pub proxy_mode: ProxyMode,
    #[serde(default)]
    pub custom_proxy_url: String,
    #[serde(default)]
    pub skip_if_exists: bool,
    #[serde(default)]
    pub cookies_from_browser: String,
    #[serde(default)]
    pub download_subtitles: bool,
    #[serde(default)]
    pub sponsorblock_remove: bool,
}

impl DownloadConfig {
    /// Returns the final output filename stem with the selected quality suffix appended
    /// (e.g., `"Sample video_240p"` or `"%(title)s_240p"` when empty/auto-title).
    pub fn effective_save_name(&self) -> String {
        let base = self.save_name.trim();
        let suffix = self.quality.filename_suffix();
        if base.is_empty() || self.use_auto_title {
            match self.engine {
                DownloaderEngine::YtDlp => format!("%(title)s{}", suffix),
                DownloaderEngine::Nm3u8dlRe => format!("video{}", suffix),
            }
        } else if base.ends_with(&suffix) {
            base.to_string()
        } else {
            format!("{}{}", base, suffix)
        }
    }

    /// Returns the human-readable display filename stem for the Queue card header.
    pub fn display_save_name(&self) -> String {
        let base = self.save_name.trim();
        let suffix = self.quality.filename_suffix();
        let stem = if base.is_empty() || base == "%(title)s" {
            "Auto title"
        } else {
            base
        };
        if stem.ends_with(&suffix) {
            stem.to_string()
        } else {
            format!("{}{}", stem, suffix)
        }
    }

    /// Returns the active trim range string (`start-end`) if trimming is enabled or custom_range is set.
    pub fn effective_trim_range(&self) -> Option<String> {
        if self.trim_enabled {
            let s = self.trim_start.trim();
            let e = self.trim_end.trim();
            if !s.is_empty() || !e.is_empty() {
                return Some(format!("{}-{}", s, e));
            }
        }
        let legacy = self.custom_range.trim();
        if !legacy.is_empty() {
            Some(legacy.to_string())
        } else {
            None
        }
    }
}

impl Default for DownloadConfig {
    fn default() -> Self {
        Self {
            engine: DownloaderEngine::YtDlp,
            quality: VideoQuality::Best,
            url: String::new(),
            save_name: String::new(),
            use_auto_title: false,
            save_dir: default_downloads_dir(),
            headers: default_example_headers(),
            auto_select: true,
            no_log: true,
            binary_merge: true,
            concurrent_download: true,
            del_after_done: true,
            mux_format: MuxFormat::Mp4,
            thread_count: 8,
            retry_count: 3,
            max_speed: String::new(),
            custom_range: String::new(),
            trim_enabled: false,
            trim_start: "05:00".to_string(),
            trim_end: "20:00".to_string(),
            proxy_mode: ProxyMode::None,
            custom_proxy_url: "http://127.0.0.1:8080".to_string(),
            skip_if_exists: false,
            cookies_from_browser: String::new(),
            download_subtitles: false,
            sponsorblock_remove: false,
        }
    }
}

pub fn default_example_headers() -> Vec<HeaderEntry> {
    vec![
        HeaderEntry::new("Referer", "https://www.pornhub.com/", true),
        HeaderEntry::new("Origin", "https://www.pornhub.com", true),
        HeaderEntry::new(
            "User-Agent",
            "Mozilla/5.0 (X11; Linux x86_64; rv:132.0) Gecko/20100101 Firefox/132.0",
            true,
        ),
    ]
}

pub fn default_downloads_dir() -> PathBuf {
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("downloads")
}

/// Resolves the `N_m3u8DL-RE` binary path, checking `./untrack/N_m3u8DL-RE`, `~/.local/bin`, `./N_m3u8DL-RE`, and `PATH`.
pub fn resolve_binary_path() -> PathBuf {
    let mut candidates = vec![
        PathBuf::from("./untrack/N_m3u8DL-RE"),
        PathBuf::from("untrack/N_m3u8DL-RE"),
        PathBuf::from("./N_m3u8DL-RE"),
    ];
    if let Ok(home) = std::env::var("HOME") {
        let home_dir = PathBuf::from(home);
        candidates.push(home_dir.join(".local/bin/N_m3u8DL-RE"));
        candidates.push(home_dir.join("bin/N_m3u8DL-RE"));
    }

    for candidate in candidates {
        if candidate.exists() && candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from("N_m3u8DL-RE")
}

/// Resolves the `yt-dlp` binary path, checking `~/.ytdlp-venv/bin/yt-dlp`, `~/.local/bin/yt-dlp`, and `PATH`.
pub fn resolve_ytdlp_binary_path() -> PathBuf {
    let mut candidates = Vec::new();
    if let Ok(home) = std::env::var("HOME") {
        let home_dir = PathBuf::from(home);
        candidates.push(home_dir.join(".ytdlp-venv/bin/yt-dlp"));
        candidates.push(home_dir.join(".local/bin/yt-dlp"));
        candidates.push(home_dir.join("bin/yt-dlp"));
    }
    candidates.push(PathBuf::from("./untrack/yt-dlp"));
    candidates.push(PathBuf::from("/usr/local/bin/yt-dlp"));
    candidates.push(PathBuf::from("/usr/bin/yt-dlp"));

    for candidate in candidates {
        if candidate.exists() && candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from("yt-dlp")
}

/// Checks if a command name, shell alias, or binary path is available.
/// Also resolves aliases defined in `~/.bash_alias`, `~/.zshrc`, or `~/.bashrc`.
pub fn resolve_command_or_alias(cmd_or_path: &Path) -> PathBuf {
    if cmd_or_path.exists() && cmd_or_path.is_file() {
        return cmd_or_path.to_path_buf();
    }

    let raw = cmd_or_path.to_string_lossy();
    let name = raw.trim();

    // 1. Check standard PATH
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return candidate;
            }
        }
    }

    // 2. Check shell alias files (~/.bash_alias, ~/.bash_aliases, ~/.zshrc, ~/.bashrc)
    if let Some(alias_target) = lookup_shell_alias(name) {
        let expanded = expand_tilde(&alias_target);
        if expanded.exists() && expanded.is_file() {
            return expanded;
        }
    }

    // 3. Fallback to auto-detected paths for yt-dlp / N_m3u8DL-RE
    if name.eq_ignore_ascii_case("yt-dlp") || name.eq_ignore_ascii_case("ytdlp") {
        let p = resolve_ytdlp_binary_path();
        if p.exists() {
            return p;
        }
    } else if name.to_lowercase().contains("m3u8") {
        let p = resolve_binary_path();
        if p.exists() {
            return p;
        }
    }

    cmd_or_path.to_path_buf()
}

pub fn lookup_shell_alias(alias_name: &str) -> Option<String> {
    let home = std::env::var("HOME").ok()?;
    let home_dir = PathBuf::from(&home);
    let rc_files = [
        home_dir.join(".bash_alias"),
        home_dir.join(".bash_aliases"),
        home_dir.join(".zshrc"),
        home_dir.join(".bashrc"),
    ];

    let prefix = format!("alias {}=", alias_name);
    for file in rc_files {
        if let Ok(content) = std::fs::read_to_string(&file) {
            for line in content.lines() {
                let trimmed = line.trim();
                if let Some(rest) = trimmed.strip_prefix(&prefix) {
                    let unquoted = rest
                        .trim()
                        .trim_matches('\'')
                        .trim_matches('"')
                        .split_whitespace()
                        .next()?;
                    return Some(unquoted.to_string());
                }
            }
        }
    }
    None
}

fn expand_tilde(path_str: &str) -> PathBuf {
    if let Some(rest) = path_str.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(rest);
        }
    } else if let Some(rest) = path_str.strip_prefix("$HOME/") {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(path_str)
}

pub fn is_binary_available(path: &Path) -> bool {
    let resolved = resolve_command_or_alias(path);
    if resolved.exists() && resolved.is_file() {
        return true;
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            if dir.join(&resolved).is_file() {
                return true;
            }
        }
    }
    false
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskStatus {
    Queued,
    Starting,
    Downloading,
    Merging,
    Completed,
    Failed(String),
    Cancelled,
}

impl TaskStatus {
    pub fn is_active(&self) -> bool {
        matches!(
            self,
            TaskStatus::Starting | TaskStatus::Downloading | TaskStatus::Merging
        )
    }

    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            TaskStatus::Completed | TaskStatus::Failed(_) | TaskStatus::Cancelled
        )
    }
}

#[derive(Debug, Clone)]
pub struct DownloadTask {
    pub id: Uuid,
    pub config: DownloadConfig,
    pub status: TaskStatus,
    pub progress: f32, // 0.0 to 1.0
    pub segment_info: String,
    pub speed: String,
    pub eta: String,
    pub logs: Vec<String>,
    pub show_raw_logs: bool,
}

impl DownloadTask {
    pub fn new(config: DownloadConfig) -> Self {
        Self {
            id: Uuid::new_v4(),
            config,
            status: TaskStatus::Queued,
            progress: 0.0,
            segment_info: String::from("-"),
            speed: String::from("-"),
            eta: String::from("-"),
            logs: Vec::new(),
            show_raw_logs: false,
        }
    }
}

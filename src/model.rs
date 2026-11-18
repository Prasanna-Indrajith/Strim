use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use uuid::Uuid;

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

    pub fn label(&self) -> &'static str {
        match self {
            MuxFormat::Mp4 => "MP4 (format=mp4)",
            MuxFormat::Mkv => "MKV (format=mkv)",
            MuxFormat::Ts => "TS (format=ts)",
            MuxFormat::None => "No Muxing",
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadConfig {
    pub url: String,
    pub save_name: String,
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
}

impl Default for DownloadConfig {
    fn default() -> Self {
        Self {
            url: String::new(),
            save_name: "1".to_string(),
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

/// Resolves the N_m3u8DL-RE binary path, checking `./untrack/N_m3u8DL-RE`, `./N_m3u8DL-RE`, and PATH.
pub fn resolve_binary_path() -> PathBuf {
    let candidates = [
        PathBuf::from("./untrack/N_m3u8DL-RE"),
        PathBuf::from("untrack/N_m3u8DL-RE"),
        PathBuf::from("./N_m3u8DL-RE"),
    ];
    for candidate in candidates {
        if candidate.exists() && candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from("N_m3u8DL-RE")
}

pub fn is_binary_available(path: &Path) -> bool {
    if path.exists() && path.is_file() {
        return true;
    }
    // Check in PATH if it's a bare binary name
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            if dir.join(path).is_file() {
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
    pub fn label(&self) -> &str {
        match self {
            TaskStatus::Queued => "Queued",
            TaskStatus::Starting => "Starting",
            TaskStatus::Downloading => "Downloading",
            TaskStatus::Merging => "Merging / Muxing",
            TaskStatus::Completed => "Completed",
            TaskStatus::Failed(_) => "Failed",
            TaskStatus::Cancelled => "Cancelled",
        }
    }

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
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeaderPreset {
    pub name: String,
    pub headers: Vec<HeaderEntry>,
    pub binary_merge: bool,
    pub auto_select: bool,
    pub no_log: bool,
    pub mux_format: MuxFormat,
}

impl Default for HeaderPreset {
    fn default() -> Self {
        Self {
            name: "Default (example.md)".to_string(),
            headers: default_example_headers(),
            binary_merge: true,
            auto_select: true,
            no_log: true,
            mux_format: MuxFormat::Mp4,
        }
    }
}

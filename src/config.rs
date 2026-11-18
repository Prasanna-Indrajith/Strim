use crate::model::{
    default_downloads_dir, is_binary_available, resolve_binary_path, resolve_command_or_alias,
    resolve_ytdlp_binary_path, DownloaderEngine, HeaderPreset,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

fn default_ui_scale() -> f32 {
    1.15
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub binary_path: PathBuf,
    #[serde(default = "resolve_ytdlp_binary_path")]
    pub ytdlp_binary_path: PathBuf,
    #[serde(default)]
    pub preferred_engine: DownloaderEngine,
    pub default_save_dir: PathBuf,
    pub max_concurrent: usize,
    pub auto_increment_name: bool,
    #[serde(default = "default_ui_scale")]
    pub ui_scale: f32,
    pub presets: Vec<HeaderPreset>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            binary_path: PathBuf::from("N_m3u8DL-RE"),
            ytdlp_binary_path: PathBuf::from("yt-dlp"),
            preferred_engine: DownloaderEngine::YtDlp,
            default_save_dir: default_downloads_dir(),
            max_concurrent: 2,
            auto_increment_name: true,
            ui_scale: default_ui_scale(),
            presets: vec![HeaderPreset::default()],
        }
    }
}

impl AppSettings {
    pub fn active_binary_for(&self, engine: DownloaderEngine) -> PathBuf {
        let configured = match engine {
            DownloaderEngine::YtDlp => &self.ytdlp_binary_path,
            DownloaderEngine::Nm3u8dlRe => &self.binary_path,
        };
        resolve_command_or_alias(configured)
    }

    pub fn active_command_name_for(&self, engine: DownloaderEngine) -> String {
        match engine {
            DownloaderEngine::YtDlp => self.ytdlp_binary_path.to_string_lossy().to_string(),
            DownloaderEngine::Nm3u8dlRe => self.binary_path.to_string_lossy().to_string(),
        }
    }

    pub fn config_file_path() -> PathBuf {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            let p = PathBuf::from(xdg);
            if p.is_absolute() {
                return p.join("m3u8_frontend").join("settings.json");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join(".config")
                .join("m3u8_frontend")
                .join("settings.json");
        }
        PathBuf::from("untrack/settings.json")
    }

    pub fn load() -> Self {
        let path = Self::config_file_path();
        if let Ok(data) = std::fs::read_to_string(&path) {
            if let Ok(mut settings) = serde_json::from_str::<AppSettings>(&data) {
                if !is_binary_available(&settings.binary_path) {
                    settings.binary_path = resolve_binary_path();
                }
                if !is_binary_available(&settings.ytdlp_binary_path) {
                    settings.ytdlp_binary_path = resolve_ytdlp_binary_path();
                }
                if settings.presets.is_empty() {
                    settings.presets.push(HeaderPreset::default());
                }
                settings.ui_scale = settings.ui_scale.clamp(0.75, 2.25);
                return settings;
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_file_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| e.to_string())
    }
}

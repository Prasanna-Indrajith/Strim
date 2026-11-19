use crate::model::{default_downloads_dir, DownloaderEngine};
use crate::tools::{resolve_tool_path, Tool};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

fn default_ui_scale() -> f32 {
    1.15
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolSettings {
    #[serde(default)]
    pub custom_path: Option<PathBuf>,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default)]
    pub last_update_check: Option<i64>,
    #[serde(default)]
    pub dismissed_version: Option<String>,
}

impl Default for ToolSettings {
    fn default() -> Self {
        Self {
            custom_path: None,
            auto_check_updates: true,
            last_update_check: None,
            dismissed_version: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    // Legacy fields kept with `#[serde(default)]` for seamless migration from Phase 1 configs
    #[serde(default)]
    pub binary_path: PathBuf,
    #[serde(default)]
    pub ytdlp_binary_path: PathBuf,

    #[serde(default)]
    pub preferred_engine: DownloaderEngine,
    #[serde(default = "default_downloads_dir")]
    pub default_save_dir: PathBuf,
    #[serde(default = "default_max_concurrent")]
    pub max_concurrent: usize,
    #[serde(default = "default_true")]
    pub auto_increment_name: bool,
    #[serde(default = "default_ui_scale")]
    pub ui_scale: f32,

    // Phase 2 per-tool settings
    #[serde(default)]
    pub ytdlp: ToolSettings,
    #[serde(default)]
    pub m3u8dl: ToolSettings,
    #[serde(default)]
    pub ffmpeg: ToolSettings,
    #[serde(default)]
    pub js_runtime: ToolSettings,
    #[serde(default)]
    pub first_run_skipped: bool,
}

fn default_max_concurrent() -> usize {
    2
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            binary_path: PathBuf::new(),
            ytdlp_binary_path: PathBuf::new(),
            preferred_engine: DownloaderEngine::YtDlp,
            default_save_dir: default_downloads_dir(),
            max_concurrent: 2,
            auto_increment_name: true,
            ui_scale: default_ui_scale(),
            ytdlp: ToolSettings::default(),
            m3u8dl: ToolSettings::default(),
            ffmpeg: ToolSettings::default(),
            js_runtime: ToolSettings::default(),
            first_run_skipped: false,
        }
    }
}

impl AppSettings {
    pub fn tool_settings(&self, tool: Tool) -> &ToolSettings {
        match tool {
            Tool::YtDlp => &self.ytdlp,
            Tool::M3u8Dl => &self.m3u8dl,
            Tool::Ffmpeg => &self.ffmpeg,
            Tool::JsRuntime => &self.js_runtime,
        }
    }

    pub fn tool_settings_mut(&mut self, tool: Tool) -> &mut ToolSettings {
        match tool {
            Tool::YtDlp => &mut self.ytdlp,
            Tool::M3u8Dl => &mut self.m3u8dl,
            Tool::Ffmpeg => &mut self.ffmpeg,
            Tool::JsRuntime => &mut self.js_runtime,
        }
    }

    /// Delegates to the Phase 2 tool resolver (Custom -> Managed -> System `PATH`) without
    /// spawning `--version`, keeping UI callers fast and non-blocking.
    pub fn active_binary_for(&self, engine: DownloaderEngine) -> PathBuf {
        let tool = match engine {
            DownloaderEngine::YtDlp => Tool::YtDlp,
            DownloaderEngine::Nm3u8dlRe => Tool::M3u8Dl,
        };
        resolve_tool_path(tool, self).unwrap_or_else(|| PathBuf::from(tool.exe_name()))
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
                settings.migrate_legacy_paths();
                settings.ui_scale = settings.ui_scale.clamp(0.75, 2.25);
                return settings;
            }
        }
        Self::default()
    }

    /// Migrates Phase 1 absolute `binary_path` / `ytdlp_binary_path` fields into `ToolSettings::custom_path`.
    fn migrate_legacy_paths(&mut self) {
        if self.ytdlp.custom_path.is_none()
            && self.ytdlp_binary_path.is_absolute()
            && self.ytdlp_binary_path.is_file()
        {
            self.ytdlp.custom_path = Some(self.ytdlp_binary_path.clone());
        }
        if self.m3u8dl.custom_path.is_none()
            && self.binary_path.is_absolute()
            && self.binary_path.is_file()
        {
            self.m3u8dl.custom_path = Some(self.binary_path.clone());
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_migrate_phase1_settings_json() {
        let legacy_json = r#"{
            "binary_path": "N_m3u8DL-RE",
            "ytdlp_binary_path": "yt-dlp",
            "preferred_engine": "YtDlp",
            "default_save_dir": "/tmp/dl",
            "max_concurrent": 3,
            "auto_increment_name": true,
            "ui_scale": 1.25
        }"#;

        let settings: AppSettings = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(settings.max_concurrent, 3);
        assert!(settings.ytdlp.auto_check_updates);
        assert!(settings.ytdlp.custom_path.is_none());
        assert!(!settings.first_run_skipped);
    }
}

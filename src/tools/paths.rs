use std::path::PathBuf;

pub const APP_DIR_NAME: &str = "strim";

/// Supported target architectures on Linux.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arch {
    X86_64,
    Aarch64,
}

impl Arch {
    pub fn current() -> Option<Self> {
        match std::env::consts::ARCH {
            "x86_64" => Some(Arch::X86_64),
            "aarch64" => Some(Arch::Aarch64),
            _ => None,
        }
    }
}

/// Supported external tools managed or detected by the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tool {
    YtDlp,
    M3u8Dl,
    Ffmpeg,
    JsRuntime,
}

impl Tool {
    pub const fn dir_name(self) -> &'static str {
        match self {
            Tool::YtDlp => "yt-dlp",
            Tool::M3u8Dl => "n_m3u8dl-re",
            Tool::Ffmpeg => "ffmpeg",
            Tool::JsRuntime => "deno",
        }
    }

    pub const fn exe_name(self) -> &'static str {
        #[cfg(target_os = "windows")]
        {
            match self {
                Tool::YtDlp => "yt-dlp.exe",
                Tool::M3u8Dl => "N_m3u8DL-RE.exe",
                Tool::Ffmpeg => "ffmpeg.exe",
                Tool::JsRuntime => "deno.exe",
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            match self {
                Tool::YtDlp => "yt-dlp",
                Tool::M3u8Dl => "N_m3u8DL-RE",
                Tool::Ffmpeg => "ffmpeg",
                Tool::JsRuntime => "deno",
            }
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Tool::YtDlp => "yt-dlp",
            Tool::M3u8Dl => "N_m3u8DL-RE",
            Tool::Ffmpeg => "ffmpeg",
            Tool::JsRuntime => "Deno (JS Runtime)",
        }
    }

    pub const fn is_downloadable(self) -> bool {
        matches!(self, Tool::YtDlp | Tool::M3u8Dl | Tool::JsRuntime)
    }
}

/// Describes how a downloadable tool is fetched from GitHub Releases on Linux.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetKind {
    /// Bare executable downloaded directly.
    RawBinary,
    /// `.tar.gz` archive containing the target executable.
    TarGz,
    /// `.zip` archive containing the target executable.
    Zip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReleaseSpec {
    pub repo_owner: &'static str,
    pub repo_name: &'static str,
    /// Substring or exact filename pattern to match against release asset names.
    pub asset_name_pattern: &'static str,
    pub asset_kind: AssetKind,
    /// Optional checksum asset filename published alongside the release (e.g. `SHA2-256SUMS`).
    pub checksum_asset: Option<&'static str>,
    /// Approximate download size label for the first-run setup UI.
    pub approx_size: &'static str,
}

/// Central OS/arch asset mapping table (Linux, Windows, and macOS).
pub fn release_spec(tool: Tool, os: &str, arch: Arch) -> Option<ReleaseSpec> {
    match (os, tool, arch) {
        // --- Linux ---
        ("linux", Tool::YtDlp, Arch::X86_64) => Some(ReleaseSpec {
            repo_owner: "yt-dlp",
            repo_name: "yt-dlp",
            asset_name_pattern: "yt-dlp_linux",
            asset_kind: AssetKind::RawBinary,
            checksum_asset: Some("SHA2-256SUMS"),
            approx_size: "~35 MB",
        }),
        ("linux", Tool::YtDlp, Arch::Aarch64) => Some(ReleaseSpec {
            repo_owner: "yt-dlp",
            repo_name: "yt-dlp",
            asset_name_pattern: "yt-dlp_linux_aarch64",
            asset_kind: AssetKind::RawBinary,
            checksum_asset: Some("SHA2-256SUMS"),
            approx_size: "~35 MB",
        }),
        ("linux", Tool::M3u8Dl, Arch::X86_64) => Some(ReleaseSpec {
            repo_owner: "nilaoda",
            repo_name: "N_m3u8DL-RE",
            asset_name_pattern: "linux-x64",
            asset_kind: AssetKind::TarGz,
            checksum_asset: None,
            approx_size: "~18 MB",
        }),
        ("linux", Tool::M3u8Dl, Arch::Aarch64) => Some(ReleaseSpec {
            repo_owner: "nilaoda",
            repo_name: "N_m3u8DL-RE",
            asset_name_pattern: "linux-arm64",
            asset_kind: AssetKind::TarGz,
            checksum_asset: None,
            approx_size: "~18 MB",
        }),
        ("linux", Tool::JsRuntime, Arch::X86_64) => Some(ReleaseSpec {
            repo_owner: "denoland",
            repo_name: "deno",
            asset_name_pattern: "deno-x86_64-unknown-linux-gnu.zip",
            asset_kind: AssetKind::Zip,
            checksum_asset: None,
            approx_size: "~45 MB",
        }),
        ("linux", Tool::JsRuntime, Arch::Aarch64) => Some(ReleaseSpec {
            repo_owner: "denoland",
            repo_name: "deno",
            asset_name_pattern: "deno-aarch64-unknown-linux-gnu.zip",
            asset_kind: AssetKind::Zip,
            checksum_asset: None,
            approx_size: "~45 MB",
        }),

        // --- Windows ---
        ("windows", Tool::YtDlp, Arch::X86_64) => Some(ReleaseSpec {
            repo_owner: "yt-dlp",
            repo_name: "yt-dlp",
            asset_name_pattern: "yt-dlp.exe",
            asset_kind: AssetKind::RawBinary,
            checksum_asset: Some("SHA2-256SUMS"),
            approx_size: "~18 MB",
        }),
        ("windows", Tool::YtDlp, Arch::Aarch64) => Some(ReleaseSpec {
            repo_owner: "yt-dlp",
            repo_name: "yt-dlp",
            asset_name_pattern: "yt-dlp_arm64.exe",
            asset_kind: AssetKind::RawBinary,
            checksum_asset: Some("SHA2-256SUMS"),
            approx_size: "~18 MB",
        }),
        ("windows", Tool::M3u8Dl, Arch::X86_64) => Some(ReleaseSpec {
            repo_owner: "nilaoda",
            repo_name: "N_m3u8DL-RE",
            asset_name_pattern: "win-x64",
            asset_kind: AssetKind::Zip,
            checksum_asset: None,
            approx_size: "~18 MB",
        }),
        ("windows", Tool::M3u8Dl, Arch::Aarch64) => Some(ReleaseSpec {
            repo_owner: "nilaoda",
            repo_name: "N_m3u8DL-RE",
            asset_name_pattern: "win-arm64",
            asset_kind: AssetKind::Zip,
            checksum_asset: None,
            approx_size: "~18 MB",
        }),
        ("windows", Tool::JsRuntime, Arch::X86_64) => Some(ReleaseSpec {
            repo_owner: "denoland",
            repo_name: "deno",
            asset_name_pattern: "deno-x86_64-pc-windows-msvc.zip",
            asset_kind: AssetKind::Zip,
            checksum_asset: None,
            approx_size: "~45 MB",
        }),

        // --- macOS ---
        ("macos", Tool::YtDlp, Arch::X86_64 | Arch::Aarch64) => Some(ReleaseSpec {
            repo_owner: "yt-dlp",
            repo_name: "yt-dlp",
            asset_name_pattern: "yt-dlp_macos",
            asset_kind: AssetKind::RawBinary,
            checksum_asset: Some("SHA2-256SUMS"),
            approx_size: "~35 MB",
        }),
        ("macos", Tool::M3u8Dl, Arch::X86_64) => Some(ReleaseSpec {
            repo_owner: "nilaoda",
            repo_name: "N_m3u8DL-RE",
            asset_name_pattern: "osx-x64",
            asset_kind: AssetKind::TarGz,
            checksum_asset: None,
            approx_size: "~18 MB",
        }),
        ("macos", Tool::M3u8Dl, Arch::Aarch64) => Some(ReleaseSpec {
            repo_owner: "nilaoda",
            repo_name: "N_m3u8DL-RE",
            asset_name_pattern: "osx-arm64",
            asset_kind: AssetKind::TarGz,
            checksum_asset: None,
            approx_size: "~18 MB",
        }),
        ("macos", Tool::JsRuntime, Arch::X86_64) => Some(ReleaseSpec {
            repo_owner: "denoland",
            repo_name: "deno",
            asset_name_pattern: "deno-x86_64-apple-darwin.zip",
            asset_kind: AssetKind::Zip,
            checksum_asset: None,
            approx_size: "~45 MB",
        }),
        ("macos", Tool::JsRuntime, Arch::Aarch64) => Some(ReleaseSpec {
            repo_owner: "denoland",
            repo_name: "deno",
            asset_name_pattern: "deno-aarch64-apple-darwin.zip",
            asset_kind: AssetKind::Zip,
            checksum_asset: None,
            approx_size: "~45 MB",
        }),

        _ => None,
    }
}

/// Matches a GitHub release asset name against a `ReleaseSpec`.
pub fn asset_matches_spec(asset_name: &str, spec: &ReleaseSpec) -> bool {
    match spec.asset_kind {
        AssetKind::RawBinary => asset_name == spec.asset_name_pattern,
        AssetKind::TarGz => {
            asset_name.contains(spec.asset_name_pattern)
                && asset_name.ends_with(".tar.gz")
                && !asset_name.contains("musl")
        }
        AssetKind::Zip => {
            if spec.asset_name_pattern.ends_with(".zip") {
                asset_name == spec.asset_name_pattern
            } else {
                asset_name.contains(spec.asset_name_pattern) && asset_name.ends_with(".zip")
            }
        }
    }
}

/// Platform app data directory: `$XDG_DATA_HOME/strim` or `~/.local/share/strim`.
pub fn app_data_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from(".local/share"))
        .join(APP_DIR_NAME)
}

/// Managed binaries root: `<data_dir>/bin`.
pub fn managed_bin_root() -> PathBuf {
    app_data_dir().join("bin")
}

/// Managed tool directory: `<data_dir>/bin/<tool_dir_name>`.
pub fn managed_tool_dir(tool: Tool) -> PathBuf {
    managed_bin_root().join(tool.dir_name())
}

/// Path to `current.txt` naming the active installed version of `tool`.
pub fn managed_current_file(tool: Tool) -> PathBuf {
    managed_tool_dir(tool).join("current.txt")
}

/// Version directory for a managed tool: `<data_dir>/bin/<tool>/<version>`.
pub fn managed_version_dir(tool: Tool, version: &str) -> PathBuf {
    managed_tool_dir(tool).join(version)
}

/// Executable path for a specific managed version: `<data_dir>/bin/<tool>/<version>/<exe>`.
pub fn managed_exe_path(tool: Tool, version: &str) -> PathBuf {
    managed_version_dir(tool, version).join(tool.exe_name())
}

/// Reads the currently active managed version from `current.txt`, returning the exe path if present.
pub fn read_managed_active_exe(tool: Tool) -> Option<PathBuf> {
    let current_path = managed_current_file(tool);
    let version = std::fs::read_to_string(current_path).ok()?;
    let version = version.trim();
    if version.is_empty() || version.contains('/') || version.contains('\\') || version.contains("..") {
        return None;
    }
    let exe = managed_exe_path(tool, version);
    if exe.is_file() {
        Some(exe)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_release_spec_linux_x64() {
        let ytdlp = release_spec(Tool::YtDlp, "linux", Arch::X86_64).unwrap();
        assert_eq!(ytdlp.asset_name_pattern, "yt-dlp_linux");
        assert_eq!(ytdlp.checksum_asset, Some("SHA2-256SUMS"));
        assert!(asset_matches_spec("yt-dlp_linux", &ytdlp));
        assert!(!asset_matches_spec("yt-dlp_linux_aarch64", &ytdlp));

        let m3u8 = release_spec(Tool::M3u8Dl, "linux", Arch::X86_64).unwrap();
        assert_eq!(m3u8.asset_kind, AssetKind::TarGz);
        assert!(asset_matches_spec(
            "N_m3u8DL-RE_v0.3.0-beta_linux-x64_20241203.tar.gz",
            &m3u8
        ));
        assert!(!asset_matches_spec(
            "N_m3u8DL-RE_v0.3.0-beta_linux-musl-x64_20241203.tar.gz",
            &m3u8
        ));

        let deno = release_spec(Tool::JsRuntime, "linux", Arch::X86_64).unwrap();
        assert_eq!(deno.asset_kind, AssetKind::Zip);
        assert!(asset_matches_spec("deno-x86_64-unknown-linux-gnu.zip", &deno));

        assert!(release_spec(Tool::Ffmpeg, "linux", Arch::X86_64).is_none());
    }

    #[test]
    fn test_release_spec_linux_arm64_windows_and_macos() {
        let ytdlp = release_spec(Tool::YtDlp, "linux", Arch::Aarch64).unwrap();
        assert_eq!(ytdlp.asset_name_pattern, "yt-dlp_linux_aarch64");
        assert!(asset_matches_spec("yt-dlp_linux_aarch64", &ytdlp));

        let m3u8 = release_spec(Tool::M3u8Dl, "linux", Arch::Aarch64).unwrap();
        assert!(asset_matches_spec(
            "N_m3u8DL-RE_v0.3.0-beta_linux-arm64_20241203.tar.gz",
            &m3u8
        ));

        let deno = release_spec(Tool::JsRuntime, "linux", Arch::Aarch64).unwrap();
        assert!(asset_matches_spec("deno-aarch64-unknown-linux-gnu.zip", &deno));

        // Windows x86_64
        let win_ytdlp = release_spec(Tool::YtDlp, "windows", Arch::X86_64).unwrap();
        assert!(asset_matches_spec("yt-dlp.exe", &win_ytdlp));
        let win_m3u8 = release_spec(Tool::M3u8Dl, "windows", Arch::X86_64).unwrap();
        assert!(asset_matches_spec(
            "N_m3u8DL-RE_v0.3.0-beta_win-x64_20241203.zip",
            &win_m3u8
        ));
        let win_deno = release_spec(Tool::JsRuntime, "windows", Arch::X86_64).unwrap();
        assert!(asset_matches_spec("deno-x86_64-pc-windows-msvc.zip", &win_deno));

        // macOS arm64 & x64
        let mac_ytdlp = release_spec(Tool::YtDlp, "macos", Arch::Aarch64).unwrap();
        assert!(asset_matches_spec("yt-dlp_macos", &mac_ytdlp));
        let mac_m3u8 = release_spec(Tool::M3u8Dl, "macos", Arch::Aarch64).unwrap();
        assert!(asset_matches_spec(
            "N_m3u8DL-RE_v0.3.0-beta_osx-arm64_20241203.tar.gz",
            &mac_m3u8
        ));
        let mac_deno = release_spec(Tool::JsRuntime, "macos", Arch::Aarch64).unwrap();
        assert!(asset_matches_spec("deno-aarch64-apple-darwin.zip", &mac_deno));

        assert!(release_spec(Tool::YtDlp, "freebsd", Arch::X86_64).is_none());
    }

    #[test]
    fn test_managed_layout_paths() {
        let exe = managed_exe_path(Tool::YtDlp, "2026.11.01");
        let expected_exe = PathBuf::from("strim")
            .join("bin")
            .join("yt-dlp")
            .join("2026.11.01")
            .join(Tool::YtDlp.exe_name());
        assert!(exe.ends_with(&expected_exe));

        let cur = managed_current_file(Tool::M3u8Dl);
        let expected_cur = PathBuf::from("strim")
            .join("bin")
            .join("n_m3u8dl-re")
            .join("current.txt");
        assert!(cur.ends_with(&expected_cur));
    }
}

# Project Progress & 3-Phase Roadmap

## Overview
- **Project**: `Strim` — Pure Rust (`eframe` / `egui`) Desktop Media Downloader for `yt-dlp` & `N_m3u8DL-RE`
- **Target CLI Binary**: `./untrack/N_m3u8DL-RE` (Beta version `20260628`)
- **Reference Workflow**: `./untrack/example.md` & `./untrack/README.en.md`

---

## Workspace & Git Status
- [x] Initialize Git repository (`git init`)
- [x] Create `/untrack` directory and move existing root files (`N_m3u8DL-RE`, `README.en.md`, `example.md`) into `/untrack/`
- [x] Configure `.gitignore` to ignore `/untrack/`, `/target/`, `/downloads/`, `/tmp/`, and media files
- [x] Create `docs/progress.md` to track development across all 3 phases

---

## Phase 1: Foundation, CLI Engine & Core Quick-Download Form (COMPLETED)
**Goal**: Set up the Rust/Cargo project, implement the `N_m3u8DL-RE` command builder and cURL parser based on `untrack/example.md`, and build the main task creation UI.

### Tasks
- [x] **1.1 Project Scaffolding**: Initialize `Cargo.toml` (`eframe`, `egui`, `tokio`, `serde`, `serde_json`, `regex`, `uuid`, `rfd`) and core module hierarchy (`src/main.rs`, `src/model.rs`, `src/command.rs`, `src/engine.rs`, `src/config.rs`, `src/app.rs`).
- [x] **1.2 Data Model & Defaults (`src/model.rs`)**:
  - Define `DownloadConfig` with default headers (`Referer`, `Origin`, `User-Agent`) and flags (`--save-name`, `--auto-select`, `--no-log`, `--binary-merge`, `-M format=mp4`) matching `untrack/example.md`.
  - Support automatic binary resolution (checking `./untrack/N_m3u8DL-RE`, `./N_m3u8DL-RE`, and system `PATH`).
- [x] **1.3 Command Builder & cURL Parser (`src/command.rs`)**:
  - Build validated CLI arguments targeting `N_m3u8DL-RE (20260628)` with `--no-ansi-color` for clean output parsing.
  - Implement "Paste from cURL / URL" parser to automatically extract the stream URL and `-H` headers (`Referer`, `Origin`, `User-Agent`, `Cookie`, etc.).
  - Generate live shell command preview matching `untrack/example.md`.
- [x] **1.4 New Download Form UI (`src/app.rs`)**:
  - URL / cURL input box with quick-paste modal and Enter-to-enqueue support.
  - Save Name input with optional auto-increment (`1`, `2`, `3`...) and Output Directory picker (`--save-dir`).
  - Editable HTTP Headers table (`-H`) with enable/disable toggles and `+ Add Header`.
  - Download & Muxing controls (`--auto-select`, `--binary-merge`, `--no-log`, `-mt`, container format `mp4`/`mkv`/`ts`, `--thread-count`).

---

## Phase 2: Async Multi-Download Queue & Real-Time Progress Engine (COMPLETED)
**Goal**: Execute multiple `N_m3u8DL-RE` jobs asynchronously in the background with concurrency control, real-time progress bar extraction, and task lifecycle management.

### Tasks
- [x] **2.1 Tokio Queue Scheduler (`src/engine.rs`)**:
  - Background `tokio` manager supporting configurable max concurrent downloads (1–8 simultaneous tasks).
  - Process spawning (`tokio::process::Command`) and child process tracking by task UUID.
- [x] **2.2 Real-Time `\r`/`\n` Stream Parser (`src/engine.rs`)**:
  - Custom async byte/line reader splitting on both `\r` and `\n` to capture `Spectre.Console` live progress updates.
  - Regex extraction for percentage (`%`), segment progress (`done/total`), speed (`MB/s`, `KB/s`), ETA, and task phase (`Starting`, `Downloading`, `Merging / Muxing`, `Completed`, `Failed`, `Cancelled`).
- [x] **2.3 Interactive Queue Table UI (`src/app.rs`)**:
  - Live progress bars (`egui::ProgressBar`), speed indicators, segment counters, and color-coded status badges.
  - Task controls: **Cancel** (kills child process cleanly), **Retry**, **Remove**, and **Clear Completed**.

---

## Phase 3: Live Log Viewer, Site Presets & Persistence (COMPLETED)
**Goal**: Provide deep visibility into task execution via a real-time log drawer, save user configurations/presets across sessions, and verify end-to-end reliability.

### Tasks
- [x] **3.1 Per-Task Live Log Viewer (`src/app.rs`)**:
  - Split bottom panel showing real-time stdout/stderr for any selected task in the queue.
  - Auto-scroll toggle and **Copy Logs** / **Copy Command** buttons.
- [x] **3.2 Site Presets & Persistent Settings (`src/config.rs`)**:
  - Save/load custom header & flag presets (defaulting to the `example.md` preset) and global app settings (`binary_path`, `default_save_dir`, `max_concurrent`, `auto_increment_name`).
- [x] **3.3 End-to-End Verification & Git Milestones**:
  - Unit tests (`cargo test`) passing for CLI command generation, cURL header parsing, and progress line parsing.
  - Zero-warning build (`cargo build`) and clean Git commit history.
- [x] **3.4 UI Refinements & Scaling**:
  - Added prominent **Output Name** input with live extension preview (`.mp4`/`.mkv`/`.ts`), smart suffix auto-increment (`1` -> `2`, `episode_01` -> `episode_02`, `movie` -> `movie_2`), and a **Timestamp** name generator button.
  - Redesigned the **HTTP Headers (-H)** section with a responsive proportional width layout (`24%` key / remaining width value), scrollable container, and quick-insert header buttons (`Referer`, `Origin`, `User-Agent`, `Cookie`, `Authorization`).
  - Added **UI Scale / Zoom controls** (`−`, `115%`, `+`) in the top bar plus keyboard shortcuts (`Ctrl + +`, `Ctrl + -`, `Ctrl + 0`) persisted in `settings.json`.
- [x] **3.5 Dual-Engine Support (`yt-dlp` & `N_m3u8DL-RE`)**:
  - Added `DownloaderEngine` (`YtDlp` | `Nm3u8dlRe`) selector in the UI, defaulting to `yt-dlp`.
  - Auto-discovers `yt-dlp` across `~/.ytdlp-venv/bin/yt-dlp`, `~/.local/bin/yt-dlp`, and system `PATH`, and `N_m3u8DL-RE` across `./untrack/N_m3u8DL-RE`, `~/.local/bin/N_m3u8DL-RE`, and `PATH`.
  - Added `yt-dlp` argument builder (`--newline`, `--progress`, `-N <threads>`, `--add-header`, `--cookies-from-browser`, `-P <save_dir>`, `-o <name>.%(ext)s`, `--merge-output-format`, `--download-sections`) and real-time `yt-dlp` progress/fragment/ETA parser.
  - Added **Auto Page Title** (`%(title)s.%(ext)s`) and **Browser Cookies** (`Firefox`, `Chrome`, `Chromium`, `Brave`) controls when `yt-dlp` is active.
- [x] **3.6 Arroxy-Inspired Features (Quality Picker, Fetch Info Preview, Subtitles & SponsorBlock)**:
  - **Quality / Resolution & Audio Selector**: Added `VideoQuality` dropdown (`Best Available`, `4K 2160p`, `2K 1440p`, `1080p Full HD`, `720p HD`, `480p SD`, `Audio Only (MP3)`, `Audio Only (M4A)`) translating to `yt-dlp` `-f` / `-x --audio-format` and `N_m3u8DL-RE` `-sv` / `-dv` filters.
  - **Fetch Video Info Preview (`yt-dlp --dump-single-json`)**: Added a `🔍 Fetch Info` button next to the URL input that asynchronously queries video metadata and renders an inline preview card with the video title, duration, uploader, site extractor, one-click **"Use Title as Output Name"**, and clickable detected resolution pills (`2160p`, `1080p`, `720p`, etc.).
  - **Subtitles & SponsorBlock Toggles**: Added `💬 Subtitles` (`--write-subs --write-auto-subs --embed-subs`) and `⏭ SponsorBlock` (`--sponsorblock-remove all`) checkboxes.
- [x] **3.7 Auto-Fill Output Name, Nala-Style Live Progress Panel & CLI Alias Resolution**:
  - **Auto-Fill Output Name on Fetch Info**: Clicking `🔍 Fetch Info` now automatically populates the **Output Name** input box with the sanitized video title as soon as metadata is returned.
  - **Unified Download Queue & Nala-Style Live Progress Cards**: Combined the Download Queue and Live Logging panels into a single unified **Download Queue & Live Status** view. Each download item card directly embeds the Nala-style stage icon/status, speed (`⚡`), segments/fragments (`📦`), ETA (`⏱`), tall animated progress bar, `"Latest:"` status event line, and a per-item **`📜 Show Raw Logs`** toggle button that expands the raw console output inline.
  - **Shell Alias & Command Name Resolution**: Added `resolve_command_or_alias` in `src/model.rs` which reads `~/.bash_alias`, `~/.bash_aliases`, `~/.zshrc`, `~/.bashrc`, and `PATH` so command names or user shell aliases can be entered directly in the top bar without manually browsing for binary files.
- [x] **3.8 Minimalist UI Cleanup**:
  - Removed Preset dropdown, `Reset to example.md`, `Smart Paste` modal, manual `Save Settings` button (settings now auto-save on change), redundant low-level technical flags (`--auto-select`, `--binary-merge`, `--no-log`, `-mt`, `--del-after-done`), and header quick-add clutter.
  - Streamlined the top bar with a compact Engine toggle (`yt-dlp` | `N_m3u8DL-RE`), `● Ready` indicator, concurrency spinner, and UI scale buttons.
  - Reduced the New Download panel to 3 clean rows (`Video URL` + `Fetch Info` + `Download`, `Output Name` + `Quality` + `Format`, `Save Folder` + `Threads` + `Subtitles`/`SponsorBlock`) and tucked HTTP Headers, Browser Cookies, Time Range, and Copy CLI Command into a single collapsed-by-default `⚙ Advanced Options` drawer.
- [x] **3.9 Full Resolution Support (`144p`–`2160p` + Dynamic Heights), Quality Filename Suffix & Icon-Driven UI**:
  - **Fixed Lower Resolution Selection**: Added `360p`, `240p`, `144p`, and `CustomHeight(u64)` to `VideoQuality`, and dynamically populate the Quality dropdown with every resolution discovered by `🔍 Fetch Info` so clicking `240p`, `144p`, `360p`, `480p`, `720p`, etc. selects that exact resolution instead of falling back to `480p`.
  - **Append Selected Quality to Output Filename**: Added `DownloadConfig::effective_save_name()` so the selected quality is automatically appended to the end of the output filename (e.g., `My_Video_1080p.mp4`, `1_240p.mp4`, `song_audio.mp3`) with a live suffix preview next to the Output Name input.
  - **Icon-First UI**: Replaced verbose text labels and buttons across the top bar, form rows, and download queue with clean icons (`🔗`, `🔍`, `🏷`, `🔢 +1`, `🎞`, `📦`, `📁`, `📂`, `🧵`, `💬`, `⏭`, `⏹`, `🔄`, `🗑`, `📜`, `📋`, `🧹`) paired with descriptive hover tooltips.
- [x] **3.10 Reference Dark-Slate Mockup Redesign & `/rust-skills` Optimization**:
  - Installed `leonardomso/rust-skills` and added `/.agents/` and `/skills-lock.json` to `.gitignore`.
  - Applied `/rust-skills` guidelines: `[profile.release]` LTO & single codegen-unit optimizations (`opt-lto-release`, `opt-codegen-units`), `let ... else` early exits (`pat-let-else`), explicit `expect` invariants on static regexes (`err-expect-bugs-only`), and zero compiler warnings.
  - Redesigned `src/app.rs` to match the dark-slate reference UI:
    - **Top Bar**: `⬇ Downloader`, `yt-dlp` / `N_m3u8DL-RE` pill switcher, `Parallel downloads [2]` input, and smooth `Zoom` slider.
    - **Main Form Card**: Full-width URL box + `⬇ Download` button, 4-column grid (`File name` with `"Auto from page title"` placeholder, `Quality`, `Container`, `Threads`), `Save to` folder row with `📁 Browse...`, 3 checkboxes (`Download subtitles`, `Auto-select best streams`, `Skip if file exists`), and collapsible `▾ Advanced · N header(s) · trim start–end` with `Trim [05:00] → [20:00]`, `Proxy` dropdown, and `Custom request headers` with `＋ Add header`.
    - **Queue Section**: `Queue` header with `N active` (blue pill), `N done` (green pill), and `Clear finished` button; task cards with bold filename (`Sample video_240p.mp4`), `⏸ Pause` / `▶ Resume`, gold `📁` open-folder button, red `✕` button, `[yt-dlp]` `[240p]` `[Downloading]` pill badges, slim rounded progress bar with centered `%`, `⚡ speed 🕒 ETA | url` footer, and `▸ Log` collapsible raw console view.
- [x] **3.11 Apple HIG Dark Mode Theme, Vector Icons & UI Polish (`a66e319` – `4a26f22`)**:
  - **Uploader Metadata & Warning Cleanup (`a66e319`)**: Displayed the video uploader in the fetched info bar and eliminated remaining compiler warnings.
  - **Zoom Buttons, Square Checkboxes & Rounded Input Borders (`5310e78`)**: Replaced the zoom slider with discrete `−` / `%` / `+` buttons, introduced custom square checkboxes with subtle corner rounding, and wrapped text fields in explicit rounded border frames.
  - **Vector SVG-Style Icons & Apple HIG Dark Mode (`d98e132`)**: Added `src/icons.rs` rendering crisp anti-aliased vector icons via `egui::Painter` (eliminating missing emoji/glyph boxes) and updated `src/app.rs` to Apple's HIG Dark Mode semantic surface and dynamic tint color palette.
  - **Custom Header Row Alignment (`e3a9226`)**: Measured row width once outside the loop and computed value field width accurately so header inputs align cleanly and the remove button stays pinned to the right edge.
  - **Compact Queue Cards, Dynamic Quality List & Tidier Advanced Options (`9ae660a`)**:
    - Rebuilt queue cards into a two-column layout (truncated title + single status line on the left with engine/quality/URL tooltip; vertically centered icon buttons on the right), with a thin state-colored bottom progress strip, a `Terminal` icon button to toggle inline logs, and truncated error lines with `Retry` for failed tasks.
    - Made the Quality dropdown dynamic after `Fetch` (showing only resolutions the video offers plus `Best` and audio options, falling back to `Best` if unavailable), replaced quality chips with a single info line, collapsed `Advanced` by default, moved `Threads` into `Advanced` (for `N_m3u8DL-RE` only), and always passed `--thread-count`.
    - Removed unused `Bolt` icon and added `Terminal` and `Check` icons in `src/icons.rs`.
  - **Floating Scrollbar Spacing & Styling (`4a26f22`)**: Reserved `6px` for the floating scrollbar (`floating_allocated_width`) so it no longer overlaps cards or right-edge buttons, prevented hover expansion, and applied soft handle opacities (`0.30` active, `0.50` hovered) with no track background.
- [x] **3.12 Rust 2024 Edition Upgrade**:
  - Updated `Cargo.toml` package edition from `2021` to `2024` (the latest official Rust edition; Rust editions release every 3 years: 2015, 2018, 2021, 2024) and updated the crate description to reflect dual-engine (`yt-dlp` and `N_m3u8DL-RE`) support.

---

## Phase 2 (Binary Management, Dependency Checks & Updates) — `feat/phase2-binary-management` (COMPLETED)
**Goal**: Automatically locate, validate, install, and update external tools (`yt-dlp`, `N_m3u8DL-RE`, `Deno`) while detecting `ffmpeg` and surfacing actionable dependency/error hints.

### Tasks
- [x] **1. `src/tools/paths.rs`**: App data dir (`dirs::data_dir()/strim/bin`), `current.txt` layout, and central Linux `x86_64`/`aarch64` GitHub release asset table with unit tests.
- [x] **2. `src/tools/resolver.rs`**: Strict `Custom → Managed → System (PATH)` resolution via `which` (no shell aliases) + `--version` probing, wired into `AppSettings::active_binary_for` and explicit `--js-runtimes RUNTIME:PATH` forwarding for `yt-dlp`.
- [x] **3. `src/tools/deps.rs`**: Dependency doctor checks (`yt-dlp`, `N_m3u8DL-RE`, detect-only `ffmpeg`, JS runtime `deno`/`node`/`bun`, and `yt-dlp --list-impersonate-targets`), pre-download blocking policy, and stderr-to-hint error mapping for failed queue cards.
- [x] **4. `src/config.rs`**: Added per-tool `ToolSettings` (`custom_path`, `auto_check_updates`, `last_update_check`, `dismissed_version`) and `first_run_skipped` with seamless migration from Phase 1 configs.
- [x] **5. `src/tools/archive.rs`**: Path-safe (zip-slip rejecting) and size-capped single-executable extraction for `.tar.gz` and `.zip` archives with unit tests including traversal rejection.
- [x] **6. `src/tools/updater.rs`**: Non-blocking worker thread HTTPS updater (GitHub `/releases/latest` check, 24h rate limit, calendar/semver version comparison, SHA-256 verification, explicit consent when checksums are absent, `chmod 0755`, `--version` smoke test, atomic `current.txt` swap, rollback on failure, prune keeping 2 versions).
- [x] **7. `src/app.rs` UI**:
  - Added **Tools** view (`Settings · Tools & Dependencies`) with per-tool status cards (green/yellow/red dot, version, `Custom`/`Managed`/`System` badge, truncated path with full hover tooltip, `Browse…`, `Check for updates`/`Install`/`Update`, `Reset to default`) and **Dependency Doctor** list.
  - Added non-modal top **Update Banner** (`Update` / `Later` 24h suppression) and inline install progress bars.
  - Added pre-download validation banner + disabled Download button with inline fix actions (`Install Deno`, `Install yt-dlp`, `Install N_m3u8DL-RE`, `Copy install command` for `ffmpeg`).
  - Added **First-Run Setup** panel when `yt-dlp` or `N_m3u8DL-RE` is missing, with optional Deno checkbox, detect-only `ffmpeg` instructions, offline retry handling, and `Skip (I'll set paths manually)`.
- [x] **8. Documentation**: Added `docs/tools.md` documenting managed directory layout, resolution order, blocking policy, and updater security flow.

---

## Phase 3: Cross-Platform Packaging & GitHub Actions Release Workflow (COMPLETED)
**Goal**: Automate CI verification and build ready-to-run release packages for Linux, Windows, and macOS, tracked in `docs/release-workflow.md`.

### Tasks
- [x] **Task 1 — Linux `x86_64` AppImage & Base Workflows**: Added `packaging/linux/strim.desktop`, `packaging/linux/io.github.strim.metainfo.xml`, `packaging/linux/build-appimage.sh`, `.github/workflows/ci.yml`, and `.github/workflows/release.yml`.
- [x] **Task 2 — Linux `.deb` & `.tar.gz` (`x86_64` & `aarch64`)**: Added `[package.metadata.deb]` to `Cargo.toml`, `packaging/linux/build-tarball.sh`, and `build-linux-deb` / `build-linux-tarball` jobs.
- [x] **Task 3 — Windows `x86_64` Packaging & Cross-Platform Support**: Added `assets/brand/strim-app-icon.ico`, `build.rs` + `packaging/windows/strim.rc`, `windows_subsystem = "windows"`, cross-platform tool specs/exe naming/`open_external`/`ffmpeg` hints, and `build-windows` job.
- [x] **Task 4 — macOS `aarch64` & `x86_64` `.app`/`.dmg`**: Added `assets/brand/strim-app-icon.icns`, `packaging/macos/Info.plist`, `packaging/macos/build-dmg.sh`, macOS tool specs, and `build-macos` matrix job.
- [x] **Task 5 — Multi-Platform CI & Consolidated Release**: Expanded CI to Linux/Windows/macOS and consolidated all 7 platform packages + `SHA256SUMS.txt` into `publish-release`.

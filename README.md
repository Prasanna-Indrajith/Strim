<p align="center">
  <img src="assets/brand/strim-social-cover.png" alt="Strim — STREAM. CAPTURE. MANAGE" width="100%" />
</p>

<h1 align="center">
  <img src="assets/brand/strim-app-icon.svg" alt="Strim Icon" width="32" align="absmiddle" />
  Strim
</h1>

<p align="center">
  <strong>STREAM. CAPTURE. MANAGE</strong><br/>
  A fast, native Linux desktop media downloader and stream processor built with Rust (<code>eframe</code> / <code>egui</code> + <code>tokio</code>).
</p>

---

## Features

- **Dual-Engine Architecture**
  - **`yt-dlp`** — Page URLs, YouTube, and M3U8 streams with metadata preview (`Fetch Info`), dynamic resolution picker (`144p`–`2160p` + Audio `MP3`/`M4A`), subtitles, SponsorBlock, and browser cookie support.
  - **`N_m3u8DL-RE`** — Raw M3U8/MPD stream downloading with multithreaded segments, binary merging, custom headers (`-H`), time-range trimming, and container muxing (`mp4` / `mkv` / `ts`).
- **Async Multi-Download Queue** — Configurable parallel downloads, real-time speed/ETA/segment progress bars, pause/resume (preserving paused tasks when clearing finished items), and per-task inline raw console logs.
- **Built-in Binary Manager & Dependency Doctor** — Strict `Custom → Managed → System (PATH)` resolution, pre-download checks (`yt-dlp`, `N_m3u8DL-RE`, `ffmpeg`, JS runtime `deno`/`node`/`bun`), actionable error hints, First-Run Setup, and safe HTTPS updater with SHA-256 verification and automatic rollback. See [docs/tools.md](docs/tools.md).
- **Apple HIG Dark Mode UI** — Crisp vector icons, discrete UI zoom controls (`Ctrl + +` / `Ctrl + -` / `Ctrl + 0`), and persistent XDG settings (`~/.config/strim/settings.json`).

## Quick Start

### Prerequisites
- Rust toolchain (Edition 2024)
- `ffmpeg` installed via your system package manager (`apt`, `dnf`, or `pacman`)
- `yt-dlp`, `N_m3u8DL-RE`, and `deno` can be installed automatically from Strim's First-Run Setup or **Tools** tab.

### Build & Run

```bash
# Development build
cargo run

# Optimized release binary (LTO, stripped, embedded Strim icon)
cargo build --release
./target/release/Strim
```

### Run Tests

```bash
cargo test
```

## Brand Assets

All brand identity files live in [`assets/brand/`](assets/brand/):

| Asset | File |
| :--- | :--- |
| Editable VectorCraft Brand Kit (5 artboards) | [`assets/brand/Strim_Brand_Kit.vectorcraft`](assets/brand/Strim_Brand_Kit.vectorcraft) |
| Primary Logo (SVG / PNG) | [`strim-primary-logo.svg`](assets/brand/strim-primary-logo.svg) · [`strim-primary-logo.png`](assets/brand/strim-primary-logo.png) |
| App Icon (SVG / PNG) | [`strim-app-icon.svg`](assets/brand/strim-app-icon.svg) · [`strim-app-icon.png`](assets/brand/strim-app-icon.png) |
| Profile Images & Favicon Preview | [`strim-profile-images.png`](assets/brand/strim-profile-images.png) · [`strim-favicon-preview.png`](assets/brand/strim-favicon-preview.png) |
| Social Media Cover | [`strim-social-cover.png`](assets/brand/strim-social-cover.png) |

**Brand Palette**: `#FDE2D5` (Peach) · `#742202` (Burnt Sienna) · `#9C573E` (Terracotta) · `#BA9385` (Clay)  
**Typography**: `Figtree` (Brand Name) · `Sora` (Tagline)

## Documentation

- [Project Progress & Roadmap](docs/progress.md)
- [External Tools, Resolution Order & Updater Security](docs/tools.md)
- [Cross-Platform Packaging & Release Workflow](docs/release-workflow.md)

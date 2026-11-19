# External Tools: Layout, Resolution Order & Updates

This document describes how the application locates, validates, installs, and updates external CLI tools on Linux (`x86_64` and `aarch64`).

## Managed Directory Layout

Tools installed by the app live under the XDG data directory (`$XDG_DATA_HOME/m3u8_frontend/bin` or `~/.local/share/m3u8_frontend/bin`):

```text
~/.local/share/m3u8_frontend/
└── bin/
    ├── yt-dlp/
    │   ├── 2026.11.01/yt-dlp
    │   └── current.txt          # plain text naming the active version
    ├── n_m3u8dl-re/
    │   ├── 0.3.0-beta/N_m3u8DL-RE
    │   └── current.txt
    └── deno/
        ├── 2.1.4/deno
        └── current.txt
```

- `current.txt` stores the active version folder name (no symlinks required).
- Up to **2** versions are retained per tool (active + 1 rollback copy); older directories are pruned automatically.
- `ffmpeg` is **never** downloaded or bundled — it is detected on `PATH` only.

## Resolution Order (First Match Wins)

For every tool (`yt-dlp`, `N_m3u8DL-RE`, `ffmpeg`, `JS Runtime`), `src/tools/resolver.rs` resolves in strict order:

1. **Custom** — absolute path configured by the user in **Tools → Browse…** (`ToolSettings::custom_path`).
2. **Managed** — active executable named by `<data_dir>/bin/<tool>/current.txt`.
3. **System** — lookup on `PATH` via `which` (for JS Runtime: `deno`, then `node`, then `bun`).

Shell aliases are never used. Every resolved candidate is validated by running `--version` (`-version` for `ffmpeg`) before being marked usable. When a **Custom** or **Managed** JS runtime is resolved outside `PATH`, the app automatically passes `--js-runtimes RUNTIME:PATH` to `yt-dlp`.

## Dependency Doctor & Blocking Policy

- **Missing `ffmpeg`**: blocks all downloads and offers copy-ready Linux package-manager install commands (`apt`, `dnf`, `pacman`).
- **Missing `yt-dlp` or `N_m3u8DL-RE`**: blocks downloads for that engine and offers an inline **Install** action.
- **Missing JS runtime (`deno` / `node` / `bun`)**: blocks YouTube URLs (`youtube.com`, `youtu.be`, `music.youtube.com`) only, with an inline **Install Deno** action; other sites proceed normally.
- **Impersonation**: probes `yt-dlp --list-impersonate-targets` and reports availability in **Tools → Dependency Doctor**.

## Safe Updater Flow

1. Queries GitHub `/releases/latest` over HTTPS (auto-check rate-limited to once per 24 hours).
2. Selects the Linux `x86_64` / `aarch64` asset from the central table in `src/tools/paths.rs`.
3. Downloads over HTTPS to a temporary file inside `<data_dir>/bin/<tool>` (same filesystem) with a 256 MiB safety cap.
4. Verifies SHA-256 against the published checksum file (`SHA2-256SUMS` for `yt-dlp`). Tools without published checksum files require explicit user consent before downloading.
5. Extracts only the single target executable from `.tar.gz` / `.zip` archives, rejecting path traversal (`..`, absolute paths).
6. Sets `0755` permissions, runs `--version` as a smoke test, and atomically replaces `current.txt` via temp-file rename. Failed smoke tests delete the new version and keep the previous version intact.

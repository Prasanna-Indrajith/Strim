# Cross-Platform Packaging & Release Workflow Roadmap

This document tracks the GitHub Actions CI/CD pipelines and platform packaging deliverables for **Strim** across Linux, Windows, and macOS.

---

## Task Checklist

### Task 1: Linux `x86_64` AppImage + Base CI/Release Workflows (COMPLETED)
- [x] Create XDG desktop entry: [`packaging/linux/strim.desktop`](../packaging/linux/strim.desktop)
- [x] Create AppStream metadata: [`packaging/linux/io.github.strim.metainfo.xml`](../packaging/linux/io.github.strim.metainfo.xml)
- [x] Create reproducible AppImage build script: [`packaging/linux/build-appimage.sh`](../packaging/linux/build-appimage.sh)
- [x] Add PR/push CI workflow (check + unit tests): [`.github/workflows/ci.yml`](../.github/workflows/ci.yml)
- [x] Add Release workflow building `Strim-<version>-x86_64.AppImage` on `ubuntu-22.04` (broad glibc compatibility)

### Task 2: Linux `.deb` & Portable `.tar.gz` (`x86_64` & `aarch64`) (COMPLETED)
- [x] Add `[package.metadata.deb]` to [`Cargo.toml`](../Cargo.toml) (desktop entry, icons, metainfo, `ffmpeg` recommends)
- [x] Create portable tarball packaging script: [`packaging/linux/build-tarball.sh`](../packaging/linux/build-tarball.sh)
- [x] Add `build-linux-deb` (`x86_64`) and `build-linux-tarball` (`x86_64` & `aarch64`) jobs to [`.github/workflows/release.yml`](../.github/workflows/release.yml)

### Task 3: Windows `x86_64` Build & Packaging (COMPLETED)
- [x] Generate multi-resolution [`assets/brand/strim-app-icon.ico`](../assets/brand/strim-app-icon.ico) from `strim-app-icon.png`
- [x] Add [`build.rs`](../build.rs) + [`packaging/windows/strim.rc`](../packaging/windows/strim.rc) to embed the `.ico` and app metadata into `Strim.exe` via Windows SDK `rc.exe`, plus `windows_subsystem = "windows"` in [`src/main.rs`](../src/main.rs)
- [x] Add Windows `x86_64` / `aarch64` tool release specs (`yt-dlp.exe`, `N_m3u8DL-RE`, `deno`), `.exe` binary naming, cross-platform `open_external`, and `ffmpeg` install hints in `src/`
- [x] Add `build-windows` job (`windows-latest`) to [`.github/workflows/release.yml`](../.github/workflows/release.yml) producing `Strim-<version>-x86_64-windows.zip`

### Task 4: macOS Apple Silicon (`aarch64`) & Intel (`x86_64`) Bundle (COMPLETED)
- [x] Generate [`assets/brand/strim-app-icon.icns`](../assets/brand/strim-app-icon.icns), [`packaging/macos/Info.plist`](../packaging/macos/Info.plist), and [`packaging/macos/build-dmg.sh`](../packaging/macos/build-dmg.sh)
- [x] Add macOS `aarch64` & `x86_64` tool release specs in [`src/tools/paths.rs`](../src/tools/paths.rs)
- [x] Add `build-macos` matrix job (`macos-15` building both `aarch64-apple-darwin` and `x86_64-apple-darwin`) packaging `Strim.app` inside `Strim-<version>-<arch>-macos.dmg`

### Task 5: Multi-Platform CI & Release Consolidation (COMPLETED)
- [x] Cross-platform CI matrix (Linux, Windows, macOS) in [`.github/workflows/ci.yml`](../.github/workflows/ci.yml)
- [x] Consolidated `SHA256SUMS.txt` across all 7 platform packages in `publish-release`
- [x] Automatic GitHub Release notes generation (`generate_release_notes: true`)

---

## Release Artifacts Produced per Tag (`v*`)

| Platform | Architecture | Package |
| :--- | :--- | :--- |
| Linux | `x86_64` | `Strim-<version>-x86_64.AppImage` |
| Linux (Debian/Ubuntu) | `x86_64` | `Strim-<version>-x86_64.deb` |
| Linux (Portable) | `x86_64` | `Strim-<version>-x86_64-linux.tar.gz` |
| Linux (Portable) | `aarch64` | `Strim-<version>-aarch64-linux.tar.gz` |
| Windows | `x86_64` | `Strim-<version>-x86_64-windows.zip` |
| macOS (Apple Silicon) | `aarch64` | `Strim-<version>-aarch64-macos.dmg` |
| macOS (Intel) | `x86_64` | `Strim-<version>-x86_64-macos.dmg` |
| All | — | `SHA256SUMS.txt` |

---

## Local Linux Packaging Commands

```bash
# Build Linux x86_64 AppImage
./packaging/linux/build-appimage.sh

# Build Linux portable tarball
./packaging/linux/build-tarball.sh
```

## How to Trigger a GitHub Release

```bash
# Push a semver tag to build all platforms and publish the GitHub Release
git tag v0.1.0
git push origin v0.1.0
```

You can also run the workflow manually from **GitHub → Actions → Release → Run workflow** to build and download test artifacts for all platforms without publishing a public release.

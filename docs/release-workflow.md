# Cross-Platform Packaging & Release Workflow Roadmap

Branch: `feat/ci-release-packaging`

This document tracks the GitHub Actions CI/CD pipelines and platform packaging deliverables for **Strim**, implemented and verified one platform at a time.

---

## Task Checklist

### Task 1: Linux `x86_64` AppImage + Base CI/Release Workflows (COMPLETED)
- [x] Create XDG desktop entry: [`packaging/linux/strim.desktop`](../packaging/linux/strim.desktop)
- [x] Create AppStream metadata: [`packaging/linux/io.github.strim.metainfo.xml`](../packaging/linux/io.github.strim.metainfo.xml)
- [x] Create reproducible AppImage build script: [`packaging/linux/build-appimage.sh`](../packaging/linux/build-appimage.sh)
- [x] Add PR/push CI workflow (check + unit tests): [`.github/workflows/ci.yml`](../.github/workflows/ci.yml)
- [x] Add Release workflow building `Strim-<version>-x86_64.AppImage` on `ubuntu-22.04` (broad glibc compatibility), generating `SHA256SUMS.txt`, uploading artifacts, and publishing GitHub Releases on `v*` tags: [`.github/workflows/release.yml`](../.github/workflows/release.yml)

### Task 2: Linux `.deb` & Portable `.tar.gz` (`x86_64` & `aarch64`) (PENDING)
- [ ] Add `cargo-deb` metadata to `Cargo.toml` (icons, `.desktop`, `ffmpeg` recommends)
- [ ] Add `build-linux-deb` (`x86_64`) and `build-linux-tarball` (`x86_64`, `aarch64`) jobs to `.github/workflows/release.yml`
- [ ] Verify `.deb` installation and desktop launcher integration on Ubuntu/Debian

### Task 3: Windows `x86_64` Build & Installer (PENDING)
- [ ] Generate `assets/brand/strim-app-icon.ico` from `strim-app-icon.png`
- [ ] Add `build.rs` with `winresource` to embed the Windows `.ico` and app metadata into `Strim.exe`
- [ ] Add Windows `x86_64` release asset entries (`yt-dlp.exe`, `N_m3u8DL-RE`, `deno`) in `src/tools/paths.rs` and `src/tools/resolver.rs`
- [ ] Add `build-windows` job (`windows-latest`) to `.github/workflows/release.yml` producing `Strim-<version>-x86_64-windows.zip` (and optional `.msi` / NSIS installer)

### Task 4: macOS Apple Silicon (`aarch64`) & Intel (`x86_64`) Bundle (PENDING)
- [ ] Generate `assets/brand/strim-app-icon.icns` and `Info.plist` template (`packaging/macos/`)
- [ ] Add macOS release asset entries in `src/tools/paths.rs`
- [ ] Add `build-macos` matrix job (`macos-14` / `aarch64-apple-darwin` & `x86_64-apple-darwin`) packaging `Strim.app` inside `Strim-<version>-<arch>-macos.dmg`

### Task 5: Release Polish & Supply-Chain Hardening (PENDING)
- [ ] Consolidated `SHA256SUMS.txt` across all platform jobs in the final `publish-release` job
- [ ] Automatic release notes generation (`generate_release_notes: true`)
- [ ] Optional artifact build provenance attestations (`actions/attest-build-provenance`)

---

## How to Build the Linux AppImage Locally

```bash
# Builds release binary and packages dist/Strim-<version>-x86_64.AppImage
./packaging/linux/build-appimage.sh

# Or reuse an already-built target/release/Strim binary
./packaging/linux/build-appimage.sh --skip-build
```

## How to Trigger a GitHub Release

```bash
# Push a semver tag to trigger .github/workflows/release.yml
git tag v0.1.0
git push origin v0.1.0
```

You can also run the release workflow manually from **GitHub → Actions → Release → Run workflow** to build and download test artifacts without publishing a public release.

use crate::tools::paths::AssetKind;
use flate2::read::GzDecoder;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Component, Path};
use tar::Archive;
use zip::ZipArchive;

/// Maximum uncompressed executable size allowed during extraction (256 MiB).
const MAX_EXTRACT_BYTES: u64 = 256 * 1024 * 1024;

/// Rejects absolute paths, `..` traversal components, and empty paths.
pub fn is_safe_archive_path(path: &Path) -> bool {
    if path.as_os_str().is_empty() || path.is_absolute() {
        return false;
    }
    for comp in path.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return false,
        }
    }
    true
}

/// Extracts a single named executable (`target_exe_name`, e.g. `"N_m3u8DL-RE"` or `"deno"`)
/// from a `.tar.gz` or `.zip` archive directly to `dest_file`.
///
/// Rejects path traversal entries and enforces a strict size cap.
pub fn extract_single_executable(
    archive_path: &Path,
    kind: AssetKind,
    target_exe_name: &str,
    dest_file: &Path,
) -> Result<(), String> {
    match kind {
        AssetKind::RawBinary => {
            std::fs::copy(archive_path, dest_file)
                .map_err(|e| format!("failed to copy binary: {}", e))?;
            Ok(())
        }
        AssetKind::TarGz => extract_from_tar_gz(archive_path, target_exe_name, dest_file),
        AssetKind::Zip => extract_from_zip(archive_path, target_exe_name, dest_file),
    }
}

fn extract_from_tar_gz(
    archive_path: &Path,
    target_exe_name: &str,
    dest_file: &Path,
) -> Result<(), String> {
    let file = File::open(archive_path)
        .map_err(|e| format!("failed to open tar.gz archive: {}", e))?;
    let gz = GzDecoder::new(file);
    let mut archive = Archive::new(gz);

    let entries = archive
        .entries()
        .map_err(|e| format!("failed to read tar entries: {}", e))?;

    for entry_res in entries {
        let entry = entry_res.map_err(|e| format!("corrupt tar entry: {}", e))?;
        let entry_path = entry
            .path()
            .map_err(|e| format!("invalid tar entry path: {}", e))?;

        if !is_safe_archive_path(&entry_path) {
            return Err(format!(
                "rejected unsafe archive entry path: {}",
                entry_path.display()
            ));
        }

        if !entry.header().entry_type().is_file() {
            continue;
        }

        let matches_name = entry_path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n == target_exe_name);

        if matches_name {
            copy_limited(entry, dest_file, MAX_EXTRACT_BYTES)?;
            return Ok(());
        }
    }

    Err(format!(
        "executable '{}' not found inside tar.gz archive",
        target_exe_name
    ))
}

fn extract_from_zip(
    archive_path: &Path,
    target_exe_name: &str,
    dest_file: &Path,
) -> Result<(), String> {
    let file =
        File::open(archive_path).map_err(|e| format!("failed to open zip archive: {}", e))?;
    let mut archive =
        ZipArchive::new(file).map_err(|e| format!("invalid zip archive: {}", e))?;

    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| format!("corrupt zip entry {}: {}", i, e))?;

        let raw_name = entry.name().to_string();
        let entry_path = Path::new(&raw_name);
        if !is_safe_archive_path(entry_path) {
            return Err(format!(
                "rejected unsafe zip entry path: {}",
                raw_name
            ));
        }

        if entry.is_dir() {
            continue;
        }

        let matches_name = entry_path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n == target_exe_name);

        if matches_name {
            copy_limited(entry, dest_file, MAX_EXTRACT_BYTES)?;
            return Ok(());
        }
    }

    Err(format!(
        "executable '{}' not found inside zip archive",
        target_exe_name
    ))
}

fn copy_limited<R: Read>(mut reader: R, dest_file: &Path, max_bytes: u64) -> Result<(), String> {
    let mut out = File::create(dest_file)
        .map_err(|e| format!("failed to create destination file: {}", e))?;
    let mut limited = (&mut reader).take(max_bytes + 1);
    let written = io::copy(&mut limited, &mut out)
        .map_err(|e| format!("failed writing extracted binary: {}", e))?;
    if written > max_bytes {
        let _ = std::fs::remove_file(dest_file);
        return Err(format!(
            "extracted binary exceeded safety limit of {} bytes",
            max_bytes
        ));
    }
    out.flush()
        .map_err(|e| format!("failed flushing extracted binary: {}", e))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::io::Write;
    use tempfile::tempdir;

    #[test]
    fn test_is_safe_archive_path() {
        assert!(is_safe_archive_path(Path::new("N_m3u8DL-RE")));
        assert!(is_safe_archive_path(Path::new("subdir/N_m3u8DL-RE")));
        assert!(!is_safe_archive_path(Path::new("../evil")));
        assert!(!is_safe_archive_path(Path::new("a/../../evil")));
        assert!(!is_safe_archive_path(Path::new("/etc/passwd")));
        assert!(!is_safe_archive_path(Path::new("")));
    }

    #[test]
    fn test_extract_single_executable_from_tar_gz() {
        let dir = tempdir().unwrap();
        let tar_path = dir.path().join("test.tar.gz");
        let dest = dir.path().join("N_m3u8DL-RE");

        // Build a valid .tar.gz with an ignored README and the target binary
        {
            let file = File::create(&tar_path).unwrap();
            let enc = GzEncoder::new(file, Compression::default());
            let mut builder = tar::Builder::new(enc);

            let readme = b"readme content";
            let mut hdr = tar::Header::new_gnu();
            hdr.set_size(readme.len() as u64);
            hdr.set_cksum();
            builder
                .append_data(&mut hdr, "pkg/README.md", &readme[..])
                .unwrap();

            let bin_bytes = b"#!/bin/sh\necho ok\n";
            let mut hdr2 = tar::Header::new_gnu();
            hdr2.set_size(bin_bytes.len() as u64);
            hdr2.set_cksum();
            builder
                .append_data(&mut hdr2, "pkg/N_m3u8DL-RE", &bin_bytes[..])
                .unwrap();

            builder.finish().unwrap();
        }

        extract_single_executable(&tar_path, AssetKind::TarGz, "N_m3u8DL-RE", &dest).unwrap();
        let extracted = std::fs::read(&dest).unwrap();
        assert_eq!(extracted, b"#!/bin/sh\necho ok\n");
    }

    #[test]
    fn test_extract_single_executable_from_zip_and_reject_traversal() {
        let dir = tempdir().unwrap();
        let zip_path = dir.path().join("deno.zip");
        let dest = dir.path().join("deno");

        {
            let file = File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("deno", opts).unwrap();
            zw.write_all(b"deno-binary-bytes").unwrap();
            zw.finish().unwrap();
        }

        extract_single_executable(&zip_path, AssetKind::Zip, "deno", &dest).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"deno-binary-bytes");

        // Path traversal zip must be rejected
        let evil_zip = dir.path().join("evil.zip");
        {
            let file = File::create(&evil_zip).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("../deno", opts).unwrap();
            zw.write_all(b"bad").unwrap();
            zw.finish().unwrap();
        }

        let err = extract_single_executable(&evil_zip, AssetKind::Zip, "deno", &dest).unwrap_err();
        assert!(err.contains("unsafe"));
    }
}

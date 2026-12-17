// Background downloader: streaming, resume, SHA-256 verification and
// zip-slip-safe extraction for llama.cpp release archives.
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

pub struct DownloadOutcome {
    pub path: PathBuf,
    pub bytes: u64,
    pub sha256: String,
}

/// Download `url` to `dest` (a `.part` file is used internally and renamed
/// on completion). Resumes from existing `.part` when the server accepts
/// Range requests. Reports progress via `on_progress(downloaded, total)`.
pub async fn download_archive(
    url: &str,
    dest: &Path,
    expected_size: u64,
    on_progress: impl Fn(u64, u64) + Send + Sync,
) -> Result<DownloadOutcome, String> {
    // Only https URLs to official GitHub asset hosts are allowed.
    if !url.starts_with("https://") {
        return Err("refusing non-HTTPS download URL".to_string());
    }
    if !url.contains("github.com") && !url.contains("release-assets.githubusercontent.com") {
        return Err(format!("refusing download from non-GitHub host: {}", url));
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(600)) // 10 minutes for large runtime archives
        .build()
        .map_err(|e| e.to_string())?;

    let part = dest.with_extension("part");
    let existing = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);

    let resp = loop {
        let mut req = client.get(url);
        if existing > 0 {
            req = req.header("Range", format!("bytes={}-", existing));
        }
        match req.send().await {
            Ok(resp) => break resp,
            Err(e) => {
                let msg = e.to_string().to_lowercase();
                if msg.contains("timeout") || msg.contains("timed out") || msg.contains("connection") || msg.contains("reset") {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    continue;
                }
                return Err(format!("download: {}", e));
            }
        }
    };

    // If server ignored Range, restart from scratch.
    let (mut file, mut written, mut hash, resumed) = if existing > 0
        && resp.status() == reqwest::StatusCode::PARTIAL_CONTENT
    {
        let f = std::fs::OpenOptions::new()
            .append(true)
            .open(&part)
            .map_err(|e| e.to_string())?;
        // Hash the existing prefix first.
        let mut h = Sha256::new();
        let mut rf = std::fs::File::open(&part).map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; 1 << 20];
        loop {
            let n = rf.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 { break; }
            h.update(&buf[..n]);
        }
        (f, existing, h, true)
    } else {
        if resp.status() != reqwest::StatusCode::OK
            && resp.status() != reqwest::StatusCode::PARTIAL_CONTENT
        {
            return Err(format!("download http {}", resp.status()));
        }
        let f = std::fs::File::create(&part).map_err(|e| e.to_string())?;
        (f, 0u64, Sha256::new(), false)
    };
    let _ = resumed;

    let total = if expected_size > 0 {
        expected_size
    } else {
        resp.content_length().unwrap_or(0)
    };

    let mut stream = resp.bytes_stream();
    use futures_util::StreamExt;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("download stream: {}", e))?;
        file.write_all(&chunk).map_err(|e| e.to_string())?;
        hash.update(&chunk);
        written += chunk.len() as u64;
        on_progress(written, total);
    }
    file.flush().map_err(|e| e.to_string())?;
    drop(file);

    if expected_size > 0 && written != expected_size {
        let _ = std::fs::remove_file(&part);
        return Err(format!(
            "size mismatch: got {} bytes, expected {}",
            written, expected_size
        ));
    }

    let digest = format!("{:x}", hash.finalize());
    std::fs::rename(&part, dest).map_err(|e| e.to_string())?;
    Ok(DownloadOutcome {
        path: dest.to_path_buf(),
        bytes: written,
        sha256: digest,
    })
}

/// Verify a downloaded archive against GitHub's `digest` field
/// ("sha256:..."). Returns Ok(()) or Err. When no digest is provided the
/// caller must not claim cryptographic verification happened.
pub fn verify_digest(path: &Path, expected: Option<&str>) -> Result<(), String> {
    let Some(expected) = expected else {
        return Ok(()); // no official digest → integrity checked by size+zip only
    };
    let hex = expected.strip_prefix("sha256:").unwrap_or(expected);
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 { break; }
        h.update(&buf[..n]);
    }
    let actual = format!("{:x}", h.finalize());
    if actual.eq_ignore_ascii_case(hex) {
        Ok(())
    } else {
        Err(format!("sha256 mismatch: got {}, expected {}", actual, hex))
    }
}

/// Extract a runtime archive (zip, tar.gz or tgz) into `dest`, rejecting
/// path traversal, absolute paths and Windows drive prefixes.
pub fn extract_archive_safe(archive: &Path, dest: &Path) -> Result<(), String> {
    let lower = archive
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        extract_tar_gz_safe(archive, dest)
    } else {
        extract_zip_safe(archive, dest)
    }
}

/// tar.gz/tgz variant of the zip-slip checks: every entry path must be a
/// relative path made of normal components only. Only regular files and
/// directories are materialized — links and devices are skipped (the
/// llama.cpp archives don't need them).
fn extract_tar_gz_safe(archive: &Path, dest: &Path) -> Result<(), String> {
    let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let gz = flate2::read::GzDecoder::new(file);
    let mut ar = tar::Archive::new(gz);
    let entries = ar.entries().map_err(|e| format!("invalid tar.gz: {}", e))?;

    for entry in entries {
        let mut entry = entry.map_err(|e| format!("tar entry: {}", e))?;
        let name_os = entry.path().map_err(|e| e.to_string())?.into_owned();
        let name = name_os.to_string_lossy().to_string();
        if name.is_empty() {
            continue;
        }

        let path = Path::new(&name);
        let safe = !path.is_absolute()
            && path.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
            && !name.contains("..")
            && !name.contains(':')
            && !name.starts_with('/')
            && !name.starts_with('\\');
        if !safe {
            return Err(format!("unsafe archive entry rejected: {}", name));
        }
        let out = dest.join(path);

        match entry.header().entry_type() {
            tar::EntryType::Directory => {
                std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            }
            tar::EntryType::Regular => {
                if let Some(p) = out.parent() {
                    std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
                }
                let mut out_file = std::fs::File::create(&out).map_err(|e| e.to_string())?;
                std::io::copy(&mut entry, &mut out_file).map_err(|e| e.to_string())?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if name.ends_with("llama-server") || name.ends_with(".so") {
                        let _ = std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o755));
                    }
                }
            }
            _ => continue, // pax headers, links, devices — not needed
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_tgz(dir: &Path, entries: &[(&str, &[u8])]) -> PathBuf {
        let out = dir.join("pkg.tar.gz");
        let f = std::fs::File::create(&out).unwrap();
        let enc = flate2::write::GzEncoder::new(f, flate2::Compression::default());
        let mut b = tar::Builder::new(enc);
        for (name, data) in entries {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            b.append_data(&mut h, *name, *data).unwrap();
        }
        b.into_inner().unwrap().finish().unwrap();
        out
    }

    fn tmp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "auralyne-dl-test-{}-{}",
            tag,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn tar_gz_extracts_nested_files() {
        let tmp = tmp_dir("ok");
        let arc = make_tgz(
            &tmp,
            &[("llama-b1-bin-ubuntu-x64/llama-server", b"#!/bin/sh\n")],
        );
        let dest = tmp.join("out");
        extract_archive_safe(&arc, &dest).unwrap();
        assert!(dest.join("llama-b1-bin-ubuntu-x64/llama-server").is_file());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// tar::Builder refuses `..` paths itself, so a hostile archive must be
    /// crafted as raw tar bytes (ustar header + payload + zero padding).
    fn tar_with_name(name: &str, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut h = [0u8; 512];
        let n = name.as_bytes();
        h[..n.len().min(100)].copy_from_slice(&n[..n.len().min(100)]);
        h[100..108].copy_from_slice(b"0000644\0");
        h[108..116].copy_from_slice(b"0000000\0");
        h[116..124].copy_from_slice(b"0000000\0");
        h[124..136].copy_from_slice(format!("{:011o}\0", data.len()).as_bytes());
        h[136..148].copy_from_slice(b"00000000000\0");
        h[148..156].copy_from_slice(b"        ");
        h[156] = b'0';
        h[257..263].copy_from_slice(b"ustar\0");
        h[263..265].copy_from_slice(b"00");
        let sum: u32 = h.iter().map(|&b| b as u32).sum();
        h[148..156].copy_from_slice(format!("{:06o}\0 ", sum).as_bytes());
        out.extend_from_slice(&h);
        out.extend_from_slice(data);
        out.extend(std::iter::repeat(0u8).take((512 - data.len() % 512) % 512));
        out.extend_from_slice(&[0u8; 1024]);
        out
    }

    #[test]
    fn tar_gz_rejects_traversal() {
        let tmp = tmp_dir("trav");
        let tar_bytes = tar_with_name("../evil.txt", b"x");
        let arc = tmp.join("evil.tar.gz");
        let f = std::fs::File::create(&arc).unwrap();
        let mut enc = flate2::write::GzEncoder::new(f, flate2::Compression::default());
        std::io::Write::write_all(&mut enc, &tar_bytes).unwrap();
        enc.finish().unwrap();
        let dest = tmp.join("out");
        assert!(extract_archive_safe(&arc, &dest).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}

/// Extract a zip archive into `dest`, rejecting path traversal, absolute
/// paths and Windows drive prefixes (zip-slip protection).
pub fn extract_zip_safe(archive: &Path, dest: &Path) -> Result<(), String> {
    let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("invalid zip: {}", e))?;

    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().map_err(|e| e.to_string())?.into_owned();

        // Reject dangerous entry names.
        let path = Path::new(&name);
        let safe = !path.is_absolute()
            && path.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
            && !name.contains("..")
            && !name.contains(':')
            && !name.starts_with('/')
            && !name.starts_with('\\');
        if !safe {
            return Err(format!("unsafe archive entry rejected: {}", name));
        }

        let out = dest.join(path);

        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        } else {
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            let mut out_file = std::fs::File::create(&out).map_err(|e| e.to_string())?;
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf).map_err(|e| e.to_string())?;
            out_file.write_all(&buf).map_err(|e| e.to_string())?;

            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if name.ends_with("llama-server") || name.ends_with(".so") {
                    let _ = std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o755));
                }
            }
        }
    }
    Ok(())
}

//! 本地 tar.gz 压缩 / 解压：拖入目录上传与拖出目录解压共用。
//!
//! 同步实现，调用方放 `spawn_blocking`。条目名一律相对路径，拒绝绝对路径与 `..`；
//! symlink 统一解引用成真实文件内容（与拖出 `tar -czhf` 一致），并拒绝指向源目录外的目标。

use std::fs;
use std::path::{Path, PathBuf};

use crate::ssh::error::SshError;

/// 目录拖拽的文件数 / 总大小上限（与前端提示一致）。
pub struct ArchiveLimits {
    pub max_files: usize,
    pub max_total_bytes: u64,
}

impl Default for ArchiveLimits {
    fn default() -> Self {
        Self { max_files: 2000, max_total_bytes: 2 * 1024 * 1024 * 1024 }
    }
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveReport {
    pub file_count: usize,
    pub total_bytes: u64,
    pub entries: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtractPolicy {
    Skip,
    Overwrite,
}

/// 条目名必须是相对路径，且不含 `..` / `.` 分量与 Windows 分隔符 / NUL。
pub fn validate_entry_name(name: &str) -> Result<(), SshError> {
    if name.is_empty() || name.starts_with('/') || name.contains('\\') || name.contains('\0') {
        return Err(SshError::invalid_input("压缩包含非法路径"));
    }
    if name.split('/').any(|s| s == ".." || s == ".") {
        return Err(SshError::invalid_input("压缩包含路径穿越"));
    }
    Ok(())
}

fn transfer_err(error: impl std::fmt::Display) -> SshError {
    SshError::transfer_failed(error.to_string())
}

/// 递归收集文件；symlink 解引用，但目标必须仍在源目录内。
fn walk(
    dir: &Path,
    base: &Path,
    base_canon: &Path,
    files: &mut Vec<(PathBuf, String)>,
    bytes: &mut u64,
) -> Result<(), SshError> {
    for entry in fs::read_dir(dir).map_err(transfer_err)? {
        let entry = entry.map_err(transfer_err)?;
        let path = entry.path();
        let link_meta = fs::symlink_metadata(&path).map_err(transfer_err)?;
        if link_meta.file_type().is_symlink() {
            let target = fs::canonicalize(&path).map_err(transfer_err)?;
            if !target.starts_with(base_canon) {
                return Err(SshError::invalid_input("符号链接指向源目录之外"));
            }
        }
        let meta = fs::metadata(&path).map_err(transfer_err)?;
        let rel = path
            .strip_prefix(base)
            .map_err(transfer_err)?
            .to_string_lossy()
            .replace('\\', "/");
        validate_entry_name(&rel)?;
        if meta.is_dir() {
            walk(&path, base, base_canon, files, bytes)?;
        } else {
            *bytes += meta.len();
            files.push((path, rel));
        }
    }
    Ok(())
}

/// 把多个顶层目录合并压缩为一个 tar.gz，条目名保留各自顶层目录名。
pub fn compress_dirs(
    dirs: &[&Path],
    out: &Path,
    limits: &ArchiveLimits,
) -> Result<ArchiveReport, SshError> {
    let mut files = Vec::new();
    let mut bytes = 0u64;
    for dir in dirs {
        let base = dir.parent().unwrap_or(Path::new("/"));
        let base_canon = fs::canonicalize(base).map_err(transfer_err)?;
        walk(dir, base, &base_canon, &mut files, &mut bytes)?;
    }
    if files.len() > limits.max_files {
        return Err(SshError::invalid_input(format!("文件数超过上限 {}", limits.max_files)));
    }
    if bytes > limits.max_total_bytes {
        return Err(SshError::invalid_input("总大小超过上限 2 GiB"));
    }
    let file = fs::File::create(out).map_err(transfer_err)?;
    let enc = flate2::write::GzEncoder::new(file, flate2::Compression::default());
    let mut tar = tar::Builder::new(enc);
    let mut entries = Vec::new();
    for (path, rel) in &files {
        let data = fs::read(path).map_err(transfer_err)?;
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_entry_type(tar::EntryType::Regular);
        header.set_cksum();
        tar.append_data(&mut header, rel, data.as_slice()).map_err(transfer_err)?;
        entries.push(rel.clone());
    }
    tar.into_inner()
        .map_err(transfer_err)?
        .finish()
        .map_err(transfer_err)?;
    Ok(ArchiveReport { file_count: files.len(), total_bytes: bytes, entries })
}

/// 只读列出条目并校验路径安全，供导入前检查与解压前检查。
pub fn inspect_archive(archive: &Path) -> Result<ArchiveReport, SshError> {
    let file = fs::File::open(archive).map_err(transfer_err)?;
    let dec = flate2::read::GzDecoder::new(file);
    let mut ar = tar::Archive::new(dec);
    let mut count = 0usize;
    let mut bytes = 0u64;
    let mut entries = Vec::new();
    for entry in ar.entries().map_err(transfer_err)? {
        let entry = entry.map_err(transfer_err)?;
        let name = entry
            .path()
            .map_err(transfer_err)?
            .to_string_lossy()
            .replace('\\', "/");
        validate_entry_name(&name)?;
        if entry.header().entry_type().is_file() {
            count += 1;
            bytes += entry.header().size().unwrap_or(0);
        }
        entries.push(name);
    }
    Ok(ArchiveReport { file_count: count, total_bytes: bytes, entries })
}

/// 解压到目标目录；Skip 跳过已存在条目，Overwrite 覆盖。
pub fn extract_archive(
    archive: &Path,
    target: &Path,
    policy: ExtractPolicy,
) -> Result<ArchiveReport, SshError> {
    let report = inspect_archive(archive)?;
    let file = fs::File::open(archive).map_err(transfer_err)?;
    let dec = flate2::read::GzDecoder::new(file);
    let mut ar = tar::Archive::new(dec);
    ar.set_overwrite(matches!(policy, ExtractPolicy::Overwrite));
    for entry in ar.entries().map_err(transfer_err)? {
        let mut entry = entry.map_err(transfer_err)?;
        let name = entry
            .path()
            .map_err(transfer_err)?
            .to_string_lossy()
            .replace('\\', "/");
        validate_entry_name(&name)?;
        let dest = target.join(&name);
        if matches!(policy, ExtractPolicy::Skip) && dest.exists() {
            continue;
        }
        entry.unpack_in(target).map_err(transfer_err)?;
    }
    Ok(report)
}

/// 流式解包远端目录 tar.gz。`strip_top_level=true` 时去掉归档最外层目录，
/// 把内容直接写入已经创建好的目标文件夹。
pub fn extract_tar_gz_stream<R: std::io::Read>(
    reader: R,
    target: &Path,
    limits: &ArchiveLimits,
    strip_top_level: bool,
) -> Result<ArchiveReport, SshError> {
    let dec = flate2::read::GzDecoder::new(reader);
    let mut ar = tar::Archive::new(dec);
    ar.set_overwrite(true);
    let mut count = 0usize;
    let mut bytes = 0u64;
    let mut entries = Vec::new();
    for entry in ar.entries().map_err(transfer_err)? {
        let mut entry = entry.map_err(transfer_err)?;
        let entry_type = entry.header().entry_type();
        if !(entry_type.is_file() || entry_type.is_dir()) {
            return Err(SshError::invalid_input("压缩包含不支持的条目类型"));
        }
        let name = entry
            .path()
            .map_err(transfer_err)?
            .to_string_lossy()
            .replace('\\', "/");
        validate_entry_name(&name)?;
        let relative = if strip_top_level {
            name.split_once('/').map(|(_, rest)| rest).unwrap_or("")
        } else {
            name.as_str()
        };
        if relative.is_empty() {
            continue;
        }
        validate_entry_name(relative)?;
        if entry_type.is_file() {
            count += 1;
            bytes += entry.header().size().unwrap_or(0);
            if count > limits.max_files {
                return Err(SshError::invalid_input(format!(
                    "文件数超过上限 {}",
                    limits.max_files
                )));
            }
            if bytes > limits.max_total_bytes {
                return Err(SshError::invalid_input("总大小超过上限 2 GiB"));
            }
        }
        entries.push(relative.to_string());
        let destination = target.join(relative);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(transfer_err)?;
        }
        entry.unpack(&destination).map_err(transfer_err)?;
    }
    Ok(ArchiveReport {
        file_count: count,
        total_bytes: bytes,
        entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lg-archive-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn compress_extract_roundtrip() {
        let root = tmp("roundtrip");
        let src = root.join("src");
        fs::create_dir_all(src.join("sub")).unwrap();
        fs::write(src.join("a.txt"), b"hello").unwrap();
        fs::write(src.join("sub/b.txt"), b"world").unwrap();
        let arc = root.join("out.tar.gz");
        let report = compress_dirs(&[&src], &arc, &ArchiveLimits::default()).unwrap();
        assert_eq!(report.file_count, 2);
        assert_eq!(report.total_bytes, 10);
        let dst = root.join("dst");
        fs::create_dir_all(&dst).unwrap();
        extract_archive(&arc, &dst, ExtractPolicy::Overwrite).unwrap();
        assert_eq!(fs::read(dst.join("src/a.txt")).unwrap(), b"hello");
        assert_eq!(fs::read(dst.join("src/sub/b.txt")).unwrap(), b"world");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_traversal_entry() {
        assert!(validate_entry_name("../evil").is_err());
        assert!(validate_entry_name("/abs").is_err());
        assert!(validate_entry_name("a/../../b").is_err());
        assert!(validate_entry_name("ok/name.txt").is_ok());
    }

    #[test]
    fn skip_keeps_existing() {
        let root = tmp("skip");
        let src = root.join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("a.txt"), b"new").unwrap();
        let arc = root.join("out.tar.gz");
        compress_dirs(&[&src], &arc, &ArchiveLimits::default()).unwrap();
        let dst = root.join("dst");
        fs::create_dir_all(dst.join("src")).unwrap();
        fs::write(dst.join("src/a.txt"), b"old").unwrap();
        extract_archive(&arc, &dst, ExtractPolicy::Skip).unwrap();
        assert_eq!(fs::read(dst.join("src/a.txt")).unwrap(), b"old");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn limits_reject_too_many_files() {
        let root = tmp("limits");
        let src = root.join("src");
        fs::create_dir_all(&src).unwrap();
        for i in 0..3 {
            fs::write(src.join(format!("{i}.txt")), b"x").unwrap();
        }
        let limits = ArchiveLimits { max_files: 2, max_total_bytes: 1024 };
        let arc = root.join("out.tar.gz");
        assert!(compress_dirs(&[&src], &arc, &limits).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn extract_stream_roundtrip() {
        let root = tmp("stream");
        let src = root.join("src");
        fs::create_dir_all(src.join("sub")).unwrap();
        fs::write(src.join("a.txt"), b"hello").unwrap();
        fs::write(src.join("sub/b.txt"), b"world").unwrap();
        let archive = root.join("src.tar.gz");
        compress_dirs(&[&src], &archive, &ArchiveLimits::default()).unwrap();
        let bytes = fs::read(&archive).unwrap();
        let target = root.join("target");
        fs::create_dir_all(&target).unwrap();
        let report = extract_tar_gz_stream(
            std::io::Cursor::new(bytes),
            &target,
            &ArchiveLimits::default(),
            false,
        )
        .unwrap();
        assert_eq!(report.file_count, 2);
        assert_eq!(fs::read(target.join("src/a.txt")).unwrap(), b"hello");
        assert_eq!(fs::read(target.join("src/sub/b.txt")).unwrap(), b"world");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn extract_stream_can_strip_top_level() {
        let root = tmp("stream-strip");
        let src = root.join("src");
        fs::create_dir_all(src.join("sub")).unwrap();
        fs::write(src.join("a.txt"), b"hello").unwrap();
        fs::write(src.join("sub/b.txt"), b"world").unwrap();
        let archive = root.join("src.tar.gz");
        compress_dirs(&[&src], &archive, &ArchiveLimits::default()).unwrap();
        let bytes = fs::read(&archive).unwrap();
        let target = root.join("target");
        fs::create_dir_all(&target).unwrap();
        extract_tar_gz_stream(
            std::io::Cursor::new(bytes),
            &target,
            &ArchiveLimits::default(),
            true,
        )
        .unwrap();
        assert_eq!(fs::read(target.join("a.txt")).unwrap(), b"hello");
        assert_eq!(fs::read(target.join("sub/b.txt")).unwrap(), b"world");
        assert!(!target.join("src").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn extract_stream_rejects_traversal() {
        use flate2::write::GzEncoder;
        use flate2::Compression;

        let root = tmp("stream-traversal");
        let encoder = GzEncoder::new(Vec::new(), Compression::default());
        let mut builder = tar::Builder::new(encoder);
        let mut header = tar::Header::new_gnu();
        header.as_old_mut().name[..12].copy_from_slice(b"../evil.txt\0");
        header.set_size(4);
        header.set_mode(0o644);
        header.set_entry_type(tar::EntryType::Regular);
        header.set_cksum();
        builder.append(&header, b"evil".as_slice()).unwrap();
        let bytes = builder.into_inner().unwrap().finish().unwrap();

        let target = root.join("target");
        fs::create_dir_all(&target).unwrap();
        let error = extract_tar_gz_stream(
            std::io::Cursor::new(bytes),
            &target,
            &ArchiveLimits::default(),
            false,
        );
        assert!(error.is_err());
        assert!(!root.join("evil.txt").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn inspect_rejects_traversal_archive() {
        let root = tmp("badarc");
        let arc = root.join("bad.tar.gz");
        let file = fs::File::create(&arc).unwrap();
        let enc = flate2::write::GzEncoder::new(file, flate2::Compression::default());
        let mut tar = tar::Builder::new(enc);
        let mut header = tar::Header::new_gnu();
        header.set_size(1);
        header.set_mode(0o644);
        header.set_entry_type(tar::EntryType::Regular);
        // append_data 会校验路径，无法构造恶意包；直接写 old header name 绕过。
        header.as_old_mut().name[..8].copy_from_slice(b"../evil\0");
        header.set_cksum();
        tar.append(&mut header, b"x".as_slice()).unwrap();
        tar.into_inner().unwrap().finish().unwrap();
        assert!(inspect_archive(&arc).is_err());
        let _ = fs::remove_dir_all(&root);
    }
}
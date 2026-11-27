use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::AppError;
use crate::storage::util;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// Atomically writes bytes to `target` by flushing a temporary sibling file before renaming.
pub fn write_atomic(target: &Path, bytes: &[u8]) -> Result<(), AppError> {
    let parent = target.parent().ok_or_else(|| AppError::Infrastructure {
        code: "STORAGE_IO_ERROR",
        message: format!("target path '{}' has no parent directory", target.display()),
    })?;

    fs::create_dir_all(parent).map_err(|err| AppError::Infrastructure {
        code: "STORAGE_DIR_ERROR",
        message: format!("failed to create directory '{}': {err}", parent.display()),
    })?;

    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let temp_path = parent.join(format!(".{file_name}.tmp.{}.{seq}", std::process::id()));

    let write_result = (|| -> std::io::Result<()> {
        let mut file: File = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_result {
        let _ = fs::remove_file(&temp_path);
        return Err(AppError::Infrastructure {
            code: "STORAGE_IO_ERROR",
            message: format!(
                "failed to write temporary file for '{}': {err}",
                target.display()
            ),
        });
    }

    if let Err(err) = fs::rename(&temp_path, target) {
        let _ = fs::remove_file(&temp_path);
        return Err(AppError::Infrastructure {
            code: "STORAGE_IO_ERROR",
            message: format!("failed to atomically replace '{}': {err}", target.display()),
        });
    }

    Ok(())
}

/// Preserves a corrupted file by moving it aside with a timestamped suffix.
pub fn preserve_corrupted_file(target: &Path) -> Result<PathBuf, AppError> {
    let parent = target.parent().ok_or_else(|| AppError::Infrastructure {
        code: "STORAGE_IO_ERROR",
        message: format!(
            "corrupted path '{}' has no parent directory",
            target.display()
        ),
    })?;

    let stem = target
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let ext = target.extension().and_then(|e| e.to_str());
    let ts = util::utc_timestamp_compact();
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);

    let backup_name = match ext {
        Some(ext) if !ext.is_empty() => format!("{stem}.corrupted.{ts}.{seq}.{ext}"),
        _ => format!("{stem}.corrupted.{ts}.{seq}"),
    };
    let backup_path = parent.join(backup_name);

    fs::rename(target, &backup_path).map_err(|err| AppError::Infrastructure {
        code: "STORAGE_IO_ERROR",
        message: format!(
            "failed to preserve corrupted file '{}': {err}",
            target.display()
        ),
    })?;

    Ok(backup_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "graphite_atomic_test_{name}_{}_{}",
            std::process::id(),
            TEMP_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("test dir should create");
        dir
    }

    #[test]
    fn atomically_writes_and_replaces_existing_file() {
        let dir = test_dir("replace");
        let target = dir.join("settings.json");

        write_atomic(&target, br#"{"v":1}"#).expect("initial write succeeds");
        assert_eq!(fs::read_to_string(&target).unwrap(), r#"{"v":1}"#);

        write_atomic(&target, br#"{"v":2}"#).expect("replacement write succeeds");
        assert_eq!(fs::read_to_string(&target).unwrap(), r#"{"v":2}"#);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn preserves_corrupted_file_without_deleting() {
        let dir = test_dir("corrupt");
        let target = dir.join("settings.json");
        fs::write(&target, b"{broken json").unwrap();

        let preserved = preserve_corrupted_file(&target).expect("preserve succeeds");
        assert!(!target.exists());
        assert!(preserved.exists());
        assert_eq!(fs::read_to_string(&preserved).unwrap(), "{broken json");

        let _ = fs::remove_dir_all(&dir);
    }
}

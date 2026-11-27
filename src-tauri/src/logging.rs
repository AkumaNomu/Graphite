use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, Once};

use log::{Level, LevelFilter, Metadata, Record};

use crate::storage::util;

const MAX_LOG_FILE_BYTES: u64 = 1024 * 1024;
const MAX_ROTATED_LOGS: usize = 5;

struct FileLogSink {
    logs_dir: PathBuf,
    current_path: PathBuf,
    file: File,
}

static FILE_SINK: Mutex<Option<FileLogSink>> = Mutex::new(None);
static LOGGER: GraphiteLogger = GraphiteLogger;
static INIT: Once = Once::new();

struct GraphiteLogger;

impl log::Log for GraphiteLogger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        let target = metadata.target();
        if target.starts_with("graphite") {
            let max_level = if cfg!(debug_assertions) {
                Level::Debug
            } else {
                Level::Info
            };
            metadata.level() <= max_level
        } else {
            metadata.level() <= Level::Warn
        }
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!(
            "[{}] [{}] {}: {}",
            util::utc_now_rfc3339(),
            record.level(),
            record.target(),
            record.args()
        );
        eprintln!("{line}");
        if let Ok(mut guard) = FILE_SINK.lock()
            && let Some(sink) = guard.as_mut()
        {
            let _ = writeln!(sink.file, "{line}");
            let size = sink.file.metadata().map(|m| m.len()).unwrap_or(0);
            if size >= MAX_LOG_FILE_BYTES {
                rotate_sink(sink);
            }
        }
    }

    fn flush(&self) {
        if let Ok(mut guard) = FILE_SINK.lock()
            && let Some(sink) = guard.as_mut()
        {
            let _ = sink.file.flush();
        }
    }
}

fn rotate_sink(sink: &mut FileLogSink) {
    let _ = sink.file.flush();
    let rotated = sink.logs_dir.join(format!(
        "graphite-{}.log",
        util::utc_now_rfc3339().replace(':', "-")
    ));
    let _ = fs::rename(&sink.current_path, &rotated);
    if let Ok(new_file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&sink.current_path)
    {
        sink.file = new_file;
    }
    let _ = prune_rotated_logs(&sink.logs_dir, MAX_ROTATED_LOGS);
}

pub fn prune_rotated_logs(logs_dir: &Path, keep_rotated: usize) -> usize {
    let Ok(entries) = fs::read_dir(logs_dir) else {
        return 0;
    };
    let mut rotated: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let name = p.file_name()?.to_str()?.to_string();
            if p.is_file() && name.starts_with("graphite-") && name.ends_with(".log") {
                Some((name, p))
            } else {
                None
            }
        })
        .collect();
    if rotated.len() <= keep_rotated {
        return 0;
    }
    rotated.sort_by(|a, b| a.0.cmp(&b.0));
    let remove_count = rotated.len() - keep_rotated;
    let mut removed = 0;
    for (_, path) in rotated.into_iter().take(remove_count) {
        if fs::remove_file(path).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// Attaches bounded rotating log output inside `logs_dir` once storage initializes.
pub fn attach_log_dir(logs_dir: &Path) {
    if fs::create_dir_all(logs_dir).is_err() {
        return;
    }
    let _ = prune_rotated_logs(logs_dir, MAX_ROTATED_LOGS);
    let current_path = logs_dir.join("graphite.log");
    let current_len = fs::metadata(&current_path).map(|m| m.len()).unwrap_or(0);
    if current_len >= MAX_LOG_FILE_BYTES {
        let rotated = logs_dir.join(format!(
            "graphite-{}.log",
            util::utc_now_rfc3339().replace(':', "-")
        ));
        let _ = fs::rename(&current_path, rotated);
    }
    if let Ok(file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&current_path)
        && let Ok(mut guard) = FILE_SINK.lock()
    {
        *guard = Some(FileLogSink {
            logs_dir: logs_dir.to_path_buf(),
            current_path,
            file,
        });
    }
}

/// Initializes process-wide terminal logging once. Safe to call multiple times.
pub fn init() {
    INIT.call_once(|| {
        if log::set_logger(&LOGGER).is_ok() {
            let filter = if cfg!(debug_assertions) {
                LevelFilter::Debug
            } else {
                LevelFilter::Info
            };
            log::set_max_level(filter);
        }
    });
}

use std::path::Path;

use graphite_core::documents::{StandaloneWindowRecord, upsert_standalone_window};
use graphite_core::error::AppError;
use graphite_core::storage::db::Database;
use graphite_core::window::VIEWER_WINDOW_PREFIX;

pub fn build_and_record_standalone_viewer(
    db: &Database,
    doc_path: &Path,
    title: &str,
) -> Result<StandaloneWindowRecord, AppError> {
    let raw = doc_path.display().to_string();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in raw.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let record = StandaloneWindowRecord {
        window_id: format!("{VIEWER_WINDOW_PREFIX}{hash:016x}"),
        doc_path: raw,
        title: format!("Graffiti — {title}"),
        x: None,
        y: None,
        width: 860,
        height: 680,
        always_on_top: false,
        mode: "reading".to_string(),
    };
    upsert_standalone_window(db, &record)?;
    Ok(record)
}

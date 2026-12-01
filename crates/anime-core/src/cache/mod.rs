use std::fs;
use std::path::Path;

/// Prune oldest files in a cache directory when total size exceeds `max_bytes`.
pub fn prune_disk_cache(dir: &Path, max_bytes: u64) -> std::io::Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    let mut entries = Vec::new();
    let mut total: u64 = 0;

    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let meta = entry.metadata()?;
        if meta.is_file() {
            let len = meta.len();
            total += len;
            let modified = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
            entries.push((entry.path(), len, modified));
        }
    }

    if total <= max_bytes {
        return Ok(());
    }

    entries.sort_by_key(|(_, _, m)| *m);
    for (path, len, _) in entries {
        if total <= max_bytes {
            break;
        }
        if fs::remove_file(path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
    Ok(())
}

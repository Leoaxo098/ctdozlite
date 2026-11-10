use std::path::Path;

pub(super) fn clear_legacy_thread_cache(root: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(root.join("threads_cache.json")) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

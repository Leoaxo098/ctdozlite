#[path = "../src/gui/worker/legacy_cache.rs"]
mod legacy_cache;

#[test]
fn clearing_legacy_thread_cache_preserves_history_and_wal() {
    let root = std::env::temp_dir().join(format!(
        "ctdozlite-legacy-cache-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    ));
    std::fs::create_dir_all(&root).unwrap();
    for name in ["threads_cache.json", "zalo_history.db", "zalo_history.db-wal", "zalo_history.db-shm"] {
        std::fs::write(root.join(name), name.as_bytes()).unwrap();
    }
    legacy_cache::clear_legacy_thread_cache(&root).unwrap();
    assert!(!root.join("threads_cache.json").exists());
    for name in ["zalo_history.db", "zalo_history.db-wal", "zalo_history.db-shm"] {
        assert_eq!(std::fs::read(root.join(name)).unwrap(), name.as_bytes());
    }
    std::fs::remove_dir_all(root).unwrap();
}

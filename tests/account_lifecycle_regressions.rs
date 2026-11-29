use std::path::{Path, PathBuf};
use zalo_rust::account_manager::{logout_account_in, switch_to_account_in};

fn root() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "ctdozlite-account-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(path.join("accounts")).unwrap();
    path
}

fn session_file(path: &Path, uin: &str) {
    let session = zalo_rust::session::Session::new(false, false, false).unwrap();
    let saved = zalo_rust::session::SavedSession {
        imei: "synthetic-device".into(),
        computer_name: "fixture".into(),
        secret_key_b64: None,
        session_key: None,
        zpw_sek: None,
        login: Some(zalo_rust::session::LoginInfo {
            uin: uin.into(),
            ..Default::default()
        }),
        domains: session.domains,
        expired_at: None,
        proxy_url: None,
    };
    std::fs::write(path, serde_json::to_vec(&saved).unwrap()).unwrap();
}

#[test]
fn logout_removes_both_sessions_and_preserves_history() {
    let root = root();
    session_file(&root.join("session.json"), "user-a");
    session_file(&root.join("accounts/user-a.json"), "user-a");
    session_file(&root.join("accounts/user-b.json"), "user-b");
    std::fs::write(root.join("accounts/user-a_history.db"), b"retained history").unwrap();
    logout_account_in(&root, "user-a").unwrap();
    assert!(!root.join("session.json").exists());
    assert!(!root.join("accounts/user-a.json").exists());
    assert!(root.join("accounts/user-b.json").exists());
    assert_eq!(
        std::fs::read(root.join("accounts/user-a_history.db")).unwrap(),
        b"retained history"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn switch_preserves_current_session_when_target_is_missing_or_wrong_owner() {
    let root = root();
    session_file(&root.join("session.json"), "user-a");
    let original = std::fs::read(root.join("session.json")).unwrap();
    assert!(switch_to_account_in(&root, "user-a", "user-b").is_err());
    assert_eq!(std::fs::read(root.join("session.json")).unwrap(), original);
    session_file(&root.join("accounts/user-b.json"), "user-c");
    assert!(switch_to_account_in(&root, "user-a", "user-b").is_err());
    assert_eq!(std::fs::read(root.join("session.json")).unwrap(), original);
    assert!(!root.join("accounts/user-a.json").exists());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
/// Verify that malformed account IDs leave the account directory empty.
fn account_open_rejects_path_traversal_before_creating_files() {
    let root = root();
    for uin in ["", "../outside", "..\\outside", "C:outside", "user/a"] {
        assert!(zalo_rust::store::MessageStore::open_account_in(&root, uin).is_err());
    }
    assert_eq!(std::fs::read_dir(root.join("accounts")).unwrap().count(), 0);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn switch_claims_legacy_for_current_account_without_overwriting_canonical_history() {
    let root = root();
    session_file(&root.join("session.json"), "user-a");
    session_file(&root.join("accounts/user-b.json"), "user-b");
    for (path, msg_id) in [
        ("zalo_history.db", "msg-legacy-a"),
        ("accounts/user-a_history.db", "msg-canonical-a"),
        ("accounts/user-b_history.db", "msg-canonical-b"),
    ] {
        let store =
            zalo_rust::store::MessageStore::open(root.join(path).to_str().unwrap()).unwrap();
        store.conn.execute("INSERT INTO messages(msg_id, thread_id, ts, is_outgoing) VALUES (?1, 'thread-1', 1, 0)", [msg_id]).unwrap();
        if path == "zalo_history.db" {
            store.conn.execute("INSERT INTO account_store_metadata(key,value) VALUES ('legacy_owner','user-a')", []).unwrap();
        }
    }
    switch_to_account_in(&root, "user-a", "user-b").unwrap();
    let active: zalo_rust::session::SavedSession =
        serde_json::from_slice(&std::fs::read(root.join("session.json")).unwrap()).unwrap();
    assert_eq!(active.login.unwrap().uin, "user-b");
    let saved: zalo_rust::session::SavedSession =
        serde_json::from_slice(&std::fs::read(root.join("accounts/user-a.json")).unwrap())
            .unwrap();
    assert_eq!(saved.login.unwrap().uin, "user-a");
    let a = zalo_rust::store::MessageStore::open_account_in(&root, "user-a").unwrap();
    assert_eq!(a.messages_for("thread-1", 10).unwrap().len(), 2);
    let b = zalo_rust::store::MessageStore::open_account_in(&root, "user-b").unwrap();
    let b_messages = b.messages_for("thread-1", 10).unwrap();
    assert_eq!(b_messages.len(), 1);
    assert_eq!(b_messages[0].msg_id, "msg-canonical-b");
    drop(a);
    drop(b);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
/// Exercise a switch with preexisting history for both accounts and an owned legacy database.
fn switch_imports_owned_legacy_without_overwriting_canonical_history() {
    let root = root();
    session_file(&root.join("session.json"), "user-a");
    session_file(&root.join("accounts/user-b.json"), "user-b");
    for (path, msg_id) in [
        ("zalo_history.db", "msg-legacy-a"),
        ("accounts/user-a_history.db", "msg-canonical-a"),
        ("accounts/user-b_history.db", "msg-canonical-b"),
    ] {
        let store = zalo_rust::store::MessageStore::open(root.join(path).to_str().unwrap()).unwrap();
        store.conn.execute("INSERT INTO messages(msg_id, thread_id, ts, is_outgoing) VALUES (?1, 'thread-1', 1, 0)", [msg_id]).unwrap();
        if path == "zalo_history.db" {
            store.conn.execute("INSERT INTO account_store_metadata(key,value) VALUES ('legacy_owner','user-a')", []).unwrap();
        }
    }
    switch_to_account_in(&root, "user-a", "user-b").unwrap();
    let active: zalo_rust::session::SavedSession =
        serde_json::from_slice(&std::fs::read(root.join("session.json")).unwrap()).unwrap();
    assert_eq!(active.login.unwrap().uin, "user-b");
    let saved: zalo_rust::session::SavedSession =
        serde_json::from_slice(&std::fs::read(root.join("accounts/user-a.json")).unwrap()).unwrap();
    assert_eq!(saved.login.unwrap().uin, "user-a");
    let a = zalo_rust::store::MessageStore::open_account_in(&root, "user-a").unwrap();
    assert_eq!(a.messages_for("thread-1", 10).unwrap().len(), 2);
    let b = zalo_rust::store::MessageStore::open_account_in(&root, "user-b").unwrap();
    let b_messages = b.messages_for("thread-1", 10).unwrap();
    assert_eq!(b_messages.len(), 1);
    assert_eq!(b_messages[0].msg_id, "msg-canonical-b");
    drop(a);
    drop(b);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn add_account_preparation_keeps_active_session_when_snapshot_fails() {
    let root = root();
    session_file(&root.join("session.json"), "user-a");
    let original = std::fs::read(root.join("session.json")).unwrap();
    assert!(zalo_rust::account_manager::prepare_add_account_in(&root, "user-b").is_err());
    assert_eq!(std::fs::read(root.join("session.json")).unwrap(), original);
    assert!(!root.join("accounts/user-b.json").exists());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn add_account_preparation_saves_snapshot_before_removing_active_session() {
    let root = root();
    session_file(&root.join("session.json"), "user-a");
    let original = std::fs::read(root.join("session.json")).unwrap();
    zalo_rust::account_manager::prepare_add_account_in(&root, "user-a").unwrap();
    assert_eq!(std::fs::read(root.join("accounts/user-a.json")).unwrap(), original);
    assert!(!root.join("session.json").exists());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn add_account_preparation_keeps_active_session_when_history_open_fails() {
    let root = root();
    session_file(&root.join("session.json"), "user-a");
    let original = std::fs::read(root.join("session.json")).unwrap();
    std::fs::write(root.join("zalo_history.db"), b"not a sqlite database").unwrap();
    assert!(zalo_rust::account_manager::prepare_add_account_in(&root, "user-a").is_err());
    assert_eq!(std::fs::read(root.join("session.json")).unwrap(), original);
    assert!(!root.join("accounts/user-a.json").exists());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn delete_saved_account_removes_only_the_requested_account() {
    let root = root();
    session_file(&root.join("accounts/user-a.json"), "user-a");
    session_file(&root.join("accounts/user-b.json"), "user-b");
    std::fs::write(root.join("accounts/user-a_threads.json"), b"[]").unwrap();
    std::fs::create_dir_all(root.join("accounts/user-a")).unwrap();
    zalo_rust::account_manager::delete_saved_account_in(&root, "user-a").unwrap();
    assert!(!root.join("accounts/user-a.json").exists());
    assert!(!root.join("accounts/user-a_threads.json").exists());
    assert!(!root.join("accounts/user-a").exists());
    assert!(root.join("accounts/user-b.json").exists());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn delete_saved_account_reports_a_removal_failure() {
    let root = root();
    std::fs::create_dir(root.join("accounts/user-a.json")).unwrap();
    assert!(zalo_rust::account_manager::delete_saved_account_in(&root, "user-a").is_err());
    assert!(root.join("accounts/user-a.json").is_dir());
    std::fs::remove_dir_all(root).unwrap();
}

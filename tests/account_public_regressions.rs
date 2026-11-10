use std::path::{Path, PathBuf};
use zalo_rust::account_manager::{account_download_dir, is_safe_uin, media_cache_dir_for,
    sync_identity_path_for, sync_rsa_path_for, AccountProfile};

#[test]
fn media_cache_is_scoped_per_account() {
    let first = media_cache_dir_for("1001");
    let second = media_cache_dir_for("1002");
    assert_eq!(first.file_name().unwrap(), "1001");
    assert_eq!(second.file_name().unwrap(), "1002");
    assert_eq!(first.parent(), second.parent());
    assert_eq!(first.parent().unwrap().file_name().unwrap(), "cache");
}

#[test]
fn media_cache_falls_back_to_shared_dir_when_uin_is_empty_or_unsafe() {
    let shared = media_cache_dir_for("");
    assert_eq!(shared.file_name().unwrap(), "shared");
    assert_eq!(shared.parent().unwrap().file_name().unwrap(), "cache");
    assert_eq!(media_cache_dir_for("../escape"), shared);
}

#[test]
fn unsafe_uin_is_rejected_for_path_building() {
    assert!(is_safe_uin("user-1_a"));
    for bad in ["", "..", "a/b", "a\\b", "a b", "a.b"] {
        assert!(!is_safe_uin(bad), "accepted {bad:?}");
    }
    assert!(!is_safe_uin(&"9".repeat(65)));
}


#[test]
fn subtitle_shows_phone_only_when_it_is_not_already_the_label() {
    let mut profile = AccountProfile {
        uin: "1001".into(),
        display_name: "An".into(),
        phone: "0900000001".into(),
        avatar: None,
        last_active_ts: 0,
        is_current: false,
    };
    assert_eq!(profile.subtitle(), "0900000001");
    profile.display_name = "0900000001".into();
    assert_eq!(profile.subtitle(), "ID: 1001");
    profile.phone.clear();
    assert_eq!(profile.subtitle(), "ID: 1001");
}


#[test]
fn download_dir_is_nested_per_account() {
    let base = Path::new("downloads");
    assert_eq!(account_download_dir(base, "1001"), base.join("1001"));
    assert_eq!(account_download_dir(base, ""), base.to_path_buf());
    assert_eq!(account_download_dir(base, "../x"), base.to_path_buf());
}


#[test]
fn per_account_db_and_sync_key_paths_enforce_safe_uin() {
    assert_eq!(
        zalo_rust::store::db_path_for_account("../escape"),
        "zalo_history.db"
    );
    assert_eq!(zalo_rust::store::db_path_for_account(""), "zalo_history.db");
    assert_eq!(
        sync_identity_path_for("../escape"),
        PathBuf::from("sync_identity.json")
    );
    assert_eq!(
        sync_rsa_path_for("../escape"),
        PathBuf::from("sync_rsa_identity.json")
    );
    assert_eq!(sync_identity_path_for(""), PathBuf::from("sync_identity.json"));
    let test_uin = "test_isolation_999";
    let id_path = sync_identity_path_for(test_uin);
    let rsa_path = sync_rsa_path_for(test_uin);
    assert_eq!(
        id_path,
        PathBuf::from("accounts").join(test_uin).join("sync_identity.json")
    );
    assert_eq!(
        rsa_path,
        PathBuf::from("accounts").join(test_uin).join("sync_rsa_identity.json")
    );
}

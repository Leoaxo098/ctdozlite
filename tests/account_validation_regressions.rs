use zalo_rust::account_manager::{is_safe_uin, validate_uin};

#[test]
fn validation_matches_existing_account_path_policy() {
    for uin in ["user-1_a", "", ".", "../other", "with space", "é", &"9".repeat(64), &"9".repeat(65)] {
        assert_eq!(validate_uin(uin).is_ok(), is_safe_uin(uin), "{uin:?}");
    }
}

use zalo_rust::account_manager;
use zalo_rust::account_manager::AccountProfile;

#[path = "../src/gui/accounts.rs"]
mod accounts;

use accounts::SavedAccountsState;

/// Ensure repeated paints cannot start duplicate requests before or after a load.
///
/// # Panics
/// Panics if an initial load is skipped or a reload bypasses invalidation.
#[test]
fn repaint_requests_are_coalesced_until_explicit_refresh() {
    let mut state = SavedAccountsState::default();
    let first = state.request().unwrap();
    for _ in 0..100 {
        assert!(state.request().is_none());
    }
    state.finish(first, Ok(vec![]));
    for _ in 0..100 {
        assert!(state.request().is_none());
    }
    state.invalidate();
    assert!(state.request().is_some());
}

#[test]
fn late_account_response_cannot_replace_new_account_profiles() {
    let mut state = SavedAccountsState::default();
    let old = state.request().unwrap();
    state.invalidate();
    let current = state.request().unwrap();
    state.finish(old, Err("old account failure".into()));
    assert!(state.loading());
    assert!(state.error.is_none());
    let profile = AccountProfile {
        uin: "user-1".into(),
        display_name: "Test".into(),
        phone: String::new(),
        avatar: None,
        last_active_ts: 0,
        is_current: true,
    };
    state.finish(current, Ok(vec![profile.clone()]));
    assert_eq!(state.profiles, vec![profile]);
    assert!(!state.loading());
}

#[test]
fn failure_is_terminal_and_can_be_retried_explicitly() {
    let mut state = SavedAccountsState::default();
    let request = state.request().unwrap();
    state.finish(request, Err("Unavailable".into()));
    assert!(!state.loading());
    assert_eq!(state.error.as_deref(), Some("Unavailable"));
    assert!(state.request().is_none());
    state.invalidate();
    assert!(state.request().is_some());
}

#[test]
fn finish_reports_only_current_responses_as_accepted() {
    let mut state = SavedAccountsState::default();
    let old = state.request().unwrap();
    state.invalidate();
    let current = state.request().unwrap();
    assert!(!state.finish(old, Ok(vec![])));
    assert!(state.finish(current, Ok(vec![])));
}

#[test]
fn deletion_flag_stays_with_current_request() {
    let mut state = SavedAccountsState::default();
    let old = state.request().unwrap();
    state.invalidate();
    let current = state.request().unwrap();
    state.mark_deleting();
    assert!(!state.finish(old, Ok(vec![])));
    assert!(state.deleting());
    assert!(state.finish(current, Ok(vec![])));
    assert!(!state.deleting());
}

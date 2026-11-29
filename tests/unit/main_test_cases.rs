#[cfg(test)]
use super::*;

#[test]
fn optional_background_api_does_not_prevent_login_ui_startup() {
    let session = Session::new(false, false, false).unwrap();
    assert_eq!(api_startup_path(&session, false).unwrap(), None);
    assert!(api_startup_path(&session, true).is_err());
}

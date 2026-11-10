use std::path::{Path, PathBuf};

#[path = "../src/account_manager/formatting.rs"]
mod formatting;

use formatting::{account_label, parse_xdg_download_dir};

#[test]
fn xdg_download_dir_resolves_home_relative_and_absolute_values() {
    let home = Path::new("/home/u");
    let file = "# comment\nXDG_DESKTOP_DIR=\"$HOME/Desktop\"\nXDG_DOWNLOAD_DIR=\"$HOME/Tải về\"\n";
    assert_eq!(
        parse_xdg_download_dir(file, home),
        Some(PathBuf::from("/home/u/Tải về"))
    );
    assert_eq!(
        parse_xdg_download_dir("XDG_DOWNLOAD_DIR=\"/data/dl\"", home),
        Some(PathBuf::from("/data/dl"))
    );
}


#[test]
fn xdg_download_dir_ignores_missing_disabled_and_relative_values() {
    let home = Path::new("/home/u");
    assert_eq!(parse_xdg_download_dir("XDG_MUSIC_DIR=\"$HOME/Music\"", home), None);
    assert_eq!(parse_xdg_download_dir("XDG_DOWNLOAD_DIR=\"$HOME/\"", home), None);
    assert_eq!(parse_xdg_download_dir("XDG_DOWNLOAD_DIR=\"dl\"", home), None);
    assert_eq!(parse_xdg_download_dir("#XDG_DOWNLOAD_DIR=\"/x\"", home), None);
}





#[test]
fn account_label_prefers_name_then_phone_and_never_shows_the_id() {
    assert_eq!(account_label("1001", "An", "0900000001"), "An");
    assert_eq!(account_label("1001", "  ", "0900000001"), "0900000001");
    assert_eq!(account_label("1001", "1001", "0900000001"), "0900000001");
    assert_eq!(account_label("1001", "", ""), "Tài khoản Zalo");
    assert_eq!(account_label("1001", "1001", ""), "Tài khoản Zalo");
}

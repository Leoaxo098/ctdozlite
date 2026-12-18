//! Linux notify fallback icon: AppImage `$APPDIR` PNG vs theme name.

#![cfg(target_os = "linux")]

use std::path::Path;
use zalo_rust::os_notify::{resolve_linux_fallback_icon_in, DEFAULT_CHAT_ICON};

#[test]
fn linux_fallback_icon_uses_theme_name_without_appdir() {
    assert_eq!(
        resolve_linux_fallback_icon_in(None),
        DEFAULT_CHAT_ICON.to_string()
    );
    let empty = std::env::temp_dir().join(format!(
        "ctdozlite_no_icon_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&empty).expect("temp dir");
    assert_eq!(
        resolve_linux_fallback_icon_in(Some(&empty)),
        DEFAULT_CHAT_ICON.to_string()
    );
    let _ = std::fs::remove_dir_all(&empty);
}

#[test]
fn linux_fallback_icon_prefers_appdir_hicolor_then_root_png() {
    let root = std::env::temp_dir().join(format!(
        "ctdozlite_appdir_icon_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let hicolor = root.join("usr/share/icons/hicolor/256x256/apps");
    std::fs::create_dir_all(&hicolor).expect("hicolor dir");
    let root_png = root.join("ctdozlite.png");
    let hicolor_png = hicolor.join("ctdozlite.png");
    std::fs::write(&root_png, b"root").expect("root png");
    std::fs::write(&hicolor_png, b"hicolor").expect("hicolor png");

    let got = resolve_linux_fallback_icon_in(Some(&root));
    assert!(Path::new(&got).is_absolute());
    assert_eq!(
        std::fs::canonicalize(&got).ok(),
        hicolor_png.canonicalize().ok(),
        "hicolor path wins over AppDir root png"
    );

    std::fs::remove_file(&hicolor_png).expect("remove hicolor");
    let got_root = resolve_linux_fallback_icon_in(Some(&root));
    assert_eq!(
        std::fs::canonicalize(&got_root).ok(),
        root_png.canonicalize().ok()
    );

    let _ = std::fs::remove_dir_all(&root);
}

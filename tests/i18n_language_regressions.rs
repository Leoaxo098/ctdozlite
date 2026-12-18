//! Regression tests for Issue #261 UI language switching and persistence.

use zalo_rust::gui::{UiLang, roundtrip_settings_language_json};

#[test]
fn language_setting_parses_variants_and_defaults_to_vietnamese() {
    assert_eq!(UiLang::from_setting("Tiếng Việt"), UiLang::Vi);
    assert_eq!(UiLang::from_setting("English"), UiLang::En);
    assert_eq!(UiLang::from_setting("  english "), UiLang::En);
    assert_eq!(UiLang::from_setting("en"), UiLang::En);
    assert_eq!(UiLang::from_setting("en-US"), UiLang::En);
    assert_eq!(UiLang::from_setting("en_GB"), UiLang::En);
    assert_eq!(UiLang::from_setting(""), UiLang::Vi);
    assert_eq!(UiLang::from_setting("unknown-locale"), UiLang::Vi);

    assert!(!UiLang::Vi.is_english());
    assert!(UiLang::En.is_english());
    assert_eq!(UiLang::Vi.canonical_setting(), "Tiếng Việt");
    assert_eq!(UiLang::En.canonical_setting(), "English");
}

#[test]
fn settings_json_roundtrip_preserves_selected_language() {
    let en = roundtrip_settings_language_json(r#"{"language":"en-US"}"#);
    assert_eq!(en.ok(), Some((UiLang::En, "English".to_owned())));

    let vi_default = roundtrip_settings_language_json(r#"{}"#);
    assert_eq!(vi_default.ok(), Some((UiLang::Vi, "Tiếng Việt".to_owned())));

    let explicit_en = roundtrip_settings_language_json(r#"{"language":"English"}"#);
    assert_eq!(explicit_en.ok(), Some((UiLang::En, "English".to_owned())));
}

#[test]
fn english_and_vietnamese_labels_cover_settings_nav_filters_popovers_and_composer() {
    let vi = UiLang::Vi;
    let en = UiLang::En;

    let pairs = [
        (vi.settings_title(), en.settings_title(), "Cài đặt", "Settings"),
        (vi.settings_logout(), en.settings_logout(), "Đăng xuất", "Log out"),
        (vi.settings_tab_general(), en.settings_tab_general(), "Cài đặt chung", "General"),
        (vi.settings_tab_account(), en.settings_tab_account(), "Tài khoản", "Account"),
        (vi.settings_header_account(), en.settings_header_account(), "Quản lý tài khoản", "Account Management"),
        (vi.settings_tab_privacy(), en.settings_tab_privacy(), "Quyền riêng tư", "Privacy"),
        (vi.settings_tab_appearance(), en.settings_tab_appearance(), "Giao diện", "Appearance"),
        (vi.settings_tab_notifications(), en.settings_tab_notifications(), "Thông báo", "Notifications"),
        (vi.settings_tab_messages(), en.settings_tab_messages(), "Tin nhắn", "Messages"),
        (vi.settings_tab_utilities(), en.settings_tab_utilities(), "Tiện ích", "Utilities"),
        (vi.settings_tab_sync(), en.settings_tab_sync(), "Đồng bộ tin nhắn", "Message Sync"),
        (vi.settings_tab_data_storage(), en.settings_tab_data_storage(), "Quản lý dữ liệu", "Data & Storage"),
        (vi.settings_tab_update(), en.settings_tab_update(), "Cập nhật", "Updates"),
        (vi.nav_messages(), en.nav_messages(), "Tin nhắn", "Messages"),
        (vi.nav_cloud(), en.nav_cloud(), "Cloud của tôi", "My Cloud"),
        (vi.nav_feed(), en.nav_feed(), "Tường nhà / Nhật ký bạn bè", "Moments & Feed"),
        (vi.search_conversations_hint(), en.search_conversations_hint(), "Tìm kiếm", "Search"),
        (vi.filter_all(), en.filter_all(), "Tất cả", "All"),
        (vi.filter_priority(), en.filter_priority(), "Ưu tiên", "Focused"),
        (vi.filter_other(), en.filter_other(), "Khác", "Other"),
        (vi.filter_direct(), en.filter_direct(), "Cá nhân", "Direct"),
        (vi.filter_groups(), en.filter_groups(), "Nhóm", "Groups"),
        (vi.filter_strangers(), en.filter_strangers(), "Người lạ", "Strangers"),
        (vi.composer_send(), en.composer_send(), "Gửi", "Send"),
        (vi.profile_active(), en.profile_active(), "Đang hoạt động", "Active"),
        (
            vi.profile_signed_in_accounts(),
            en.profile_signed_in_accounts(),
            "Tài khoản đã đăng nhập",
            "Signed-in accounts",
        ),
        (vi.sync_center_title(), en.sync_center_title(), "Đồng bộ tin nhắn", "Message Sync"),
        (vi.sync_from_phone_title(), en.sync_from_phone_title(), "Đồng bộ từ điện thoại", "Sync from Phone"),
        (vi.sync_start_btn(), en.sync_start_btn(), "Bắt đầu đồng bộ", "Start Sync"),
        (
            vi.sync_groups_cloud_title(),
            en.sync_groups_cloud_title(),
            "Đồng bộ Nhóm & Cloud của tôi",
            "Sync Groups & My Cloud",
        ),
        (vi.sync_groups_cloud_btn(), en.sync_groups_cloud_btn(), "Đồng bộ Nhóm & Cloud", "Sync Groups & Cloud"),
        (vi.sync_refresh_list_btn(), en.sync_refresh_list_btn(), "Làm mới danh sách", "Refresh List"),
        (
            vi.sync_open_settings_btn(),
            en.sync_open_settings_btn(),
            "Mở Cài đặt đồng bộ & Nhập sao lưu…",
            "Open Sync Settings & Import Backup…",
        ),
    ];

    for (actual_vi, actual_en, expected_vi, expected_en) in pairs {
        assert!(!actual_vi.is_empty());
        assert!(!actual_en.is_empty());
        assert_eq!(actual_vi, expected_vi);
        assert_eq!(actual_en, expected_en);
        assert_ne!(actual_vi, actual_en);
    }

    assert!(!vi.settings_logout_tooltip().is_empty());
    assert!(!en.settings_logout_tooltip().is_empty());
    assert!(!vi.search_conversations_tooltip().is_empty());
    assert!(!en.search_conversations_tooltip().is_empty());

    assert_eq!(
        vi.nav_contacts_tooltip(12, 3),
        "Danh bạ (12 bạn bè · 3 nhóm)"
    );
    assert_eq!(
        en.nav_contacts_tooltip(12, 3),
        "Contacts (12 friends · 3 groups)"
    );

    assert_eq!(vi.nav_settings_tooltip("0.1.8", None), "Cài đặt Zalo (v0.1.8)");
    assert_eq!(en.nav_settings_tooltip("0.1.8", None), "Zalo Settings (v0.1.8)");
    assert_eq!(
        en.nav_settings_tooltip("0.1.8", Some("0.1.9")),
        "Zalo Settings (🚀 Update available: v0.1.9)"
    );

    assert_eq!(vi.composer_placeholder("Alice", false), "Nhắn tin tới Alice…");
    assert_eq!(en.composer_placeholder("Alice", false), "Message Alice…");
    assert_eq!(
        vi.composer_placeholder("Team", true),
        "Nhắn tin tới Team (gõ @ để nhắc tên)…"
    );
    assert_eq!(
        en.composer_placeholder("Team", true),
        "Message Team (type @ to mention)…"
    );
}

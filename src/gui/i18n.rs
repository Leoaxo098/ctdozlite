//! UI language localization helpers (`UiLang`) for Vietnamese and English views.

/// Supported interface display languages stored in `AppSettings.language`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiLang {
    Vi,
    En,
}

impl UiLang {
    /// Parses a persisted or user-selected language string into a [`UiLang`].
    pub fn from_setting(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "english" | "en" | "en-us" | "en_us" | "en-gb" | "en_gb" => Self::En,
            _ => Self::Vi,
        }
    }

    /// Returns the canonical serialized setting label (`"Tiếng Việt"` or `"English"`).
    pub const fn canonical_setting(self) -> &'static str {
        match self {
            Self::Vi => "Tiếng Việt",
            Self::En => "English",
        }
    }

    /// Returns `true` when English mode is active.
    pub const fn is_english(self) -> bool {
        matches!(self, Self::En)
    }

    /// Selects between Vietnamese (`vi`) and English (`en`) literals.
    pub const fn pick<'a>(self, vi: &'a str, en: &'a str) -> &'a str {
        match self {
            Self::Vi => vi,
            Self::En => en,
        }
    }

    pub const fn settings_title(self) -> &'static str {
        self.pick("Cài đặt", "Settings")
    }

    pub const fn settings_logout(self) -> &'static str {
        self.pick("Đăng xuất", "Log out")
    }

    pub const fn settings_logout_tooltip(self) -> &'static str {
        self.pick(
            "Đăng xuất khỏi tài khoản Zalo hiện tại",
            "Sign out of the current Zalo account",
        )
    }

    pub const fn settings_tab_general(self) -> &'static str {
        self.pick("Cài đặt chung", "General")
    }

    pub const fn settings_tab_account(self) -> &'static str {
        self.pick("Tài khoản", "Account")
    }

    pub const fn settings_header_account(self) -> &'static str {
        self.pick("Quản lý tài khoản", "Account Management")
    }

    pub const fn settings_tab_privacy(self) -> &'static str {
        self.pick("Quyền riêng tư", "Privacy")
    }

    pub const fn settings_tab_appearance(self) -> &'static str {
        self.pick("Giao diện", "Appearance")
    }

    pub const fn settings_tab_notifications(self) -> &'static str {
        self.pick("Thông báo", "Notifications")
    }

    pub const fn settings_tab_messages(self) -> &'static str {
        self.pick("Tin nhắn", "Messages")
    }

    pub const fn settings_tab_utilities(self) -> &'static str {
        self.pick("Tiện ích", "Utilities")
    }

    pub const fn settings_tab_sync(self) -> &'static str {
        self.pick("Đồng bộ tin nhắn", "Message Sync")
    }

    pub const fn settings_tab_data_storage(self) -> &'static str {
        self.pick("Quản lý dữ liệu", "Data & Storage")
    }

    pub const fn settings_tab_update(self) -> &'static str {
        self.pick("Cập nhật", "Updates")
    }

    pub const fn nav_messages(self) -> &'static str {
        self.pick("Tin nhắn", "Messages")
    }

    pub fn nav_contacts_tooltip(self, direct_cnt: usize, group_cnt: usize) -> String {
        match self {
            Self::Vi => format!("Danh bạ ({direct_cnt} bạn bè · {group_cnt} nhóm)"),
            Self::En => format!("Contacts ({direct_cnt} friends · {group_cnt} groups)"),
        }
    }

    pub const fn nav_cloud(self) -> &'static str {
        self.pick("Cloud của tôi", "My Cloud")
    }

    pub const fn nav_feed(self) -> &'static str {
        self.pick("Tường nhà / Nhật ký bạn bè", "Moments & Feed")
    }

    pub fn nav_settings_tooltip(self, version: &str, update_version: Option<&str>) -> String {
        match (self, update_version) {
            (Self::Vi, Some(new_ver)) => {
                format!("Cài đặt Zalo (🚀 Có bản cập nhật mới v{new_ver})")
            }
            (Self::En, Some(new_ver)) => {
                format!("Zalo Settings (🚀 Update available: v{new_ver})")
            }
            (Self::Vi, None) => format!("Cài đặt Zalo (v{version})"),
            (Self::En, None) => format!("Zalo Settings (v{version})"),
        }
    }

    pub const fn search_conversations_hint(self) -> &'static str {
        self.pick("Tìm kiếm", "Search")
    }

    pub const fn search_conversations_tooltip(self) -> &'static str {
        self.pick(
            "Tìm kiếm hội thoại & Tra cứu SĐT",
            "Search conversations & Phone lookup",
        )
    }

    pub const fn filter_all(self) -> &'static str {
        self.pick("Tất cả", "All")
    }

    pub const fn filter_priority(self) -> &'static str {
        self.pick("Ưu tiên", "Focused")
    }

    pub const fn filter_other(self) -> &'static str {
        self.pick("Khác", "Other")
    }

    pub const fn filter_direct(self) -> &'static str {
        self.pick("Cá nhân", "Direct")
    }

    pub const fn filter_groups(self) -> &'static str {
        self.pick("Nhóm", "Groups")
    }

    pub const fn filter_strangers(self) -> &'static str {
        self.pick("Người lạ", "Strangers")
    }

    pub const fn composer_send(self) -> &'static str {
        self.pick("Gửi", "Send")
    }

    pub fn composer_placeholder(self, name: &str, is_group: bool) -> String {
        match (self, is_group) {
            (Self::Vi, true) => format!("Nhắn tin tới {name} (gõ @ để nhắc tên)…"),
            (Self::Vi, false) => format!("Nhắn tin tới {name}…"),
            (Self::En, true) => format!("Message {name} (type @ to mention)…"),
            (Self::En, false) => format!("Message {name}…"),
        }
    }

    pub const fn profile_active(self) -> &'static str {
        self.pick("Đang hoạt động", "Active")
    }

    pub const fn profile_signed_in_accounts(self) -> &'static str {
        self.pick("Tài khoản đã đăng nhập", "Signed-in accounts")
    }

    pub const fn sync_center_title(self) -> &'static str {
        self.pick("Đồng bộ tin nhắn", "Message Sync")
    }

    pub const fn sync_from_phone_title(self) -> &'static str {
        self.pick("Đồng bộ từ điện thoại", "Sync from Phone")
    }

    pub const fn sync_start_btn(self) -> &'static str {
        self.pick("Bắt đầu đồng bộ", "Start Sync")
    }

    pub const fn sync_groups_cloud_title(self) -> &'static str {
        self.pick("Đồng bộ Nhóm & Cloud của tôi", "Sync Groups & My Cloud")
    }

    pub const fn sync_groups_cloud_btn(self) -> &'static str {
        self.pick("Đồng bộ Nhóm & Cloud", "Sync Groups & Cloud")
    }

    pub const fn sync_refresh_list_btn(self) -> &'static str {
        self.pick("Làm mới danh sách", "Refresh List")
    }

    pub const fn sync_open_settings_btn(self) -> &'static str {
        self.pick(
            "Mở Cài đặt đồng bộ & Nhập sao lưu…",
            "Open Sync Settings & Import Backup…",
        )
    }
}

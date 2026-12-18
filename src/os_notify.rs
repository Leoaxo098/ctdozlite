//! Fire-and-forget OS desktop banners + notification sound for chat events.
//!
//! The updater previously owned the only OS-notify path
//! (`updater::notify_os_new_update`: `osascript` / `notify-send` / PowerShell
//! `NotifyIcon`). Chat notifications reuse that exact delivery here so there is
//! a single banner backend. The `DailyNotifier` helper is intentionally NOT
//! used: its payload is a hardcoded generic string and cannot carry chat text.

#[cfg(any(target_os = "macos", target_os = "linux"))]
use std::path::Path;

/// Collapse whitespace/newlines and truncate to `max_chars` characters
/// (char boundary safe). Appends "…" when truncated.
pub(crate) fn compact_text(raw: &str, max_chars: usize) -> String {
    let collapsed = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string();
    if collapsed.chars().count() <= max_chars {
        return collapsed;
    }
    let mut out: String = collapsed.chars().take(max_chars).collect();
    out.push('…');
    out
}

/// Escape for embedding inside a double-quoted AppleScript string literal.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
pub(crate) fn escape_osascript(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Legacy single-quote escaper, kept for unit-test compatibility.
/// The Windows notifier no longer interpolates text into PowerShell code
/// (see `dispatch`); it passes title/body via environment variables instead.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn escape_powershell_single(s: &str) -> String {
    s.replace('\'', "''")
}

fn dispatch(title: &str, body: &str, linux_icon: &str, mac_sound: Option<&str>) {
    let title = compact_text(title, 80);
    let body = compact_text(body, 240);
    if title.is_empty() && body.is_empty() {
        return;
    }

    #[cfg(target_os = "macos")]
    {
        let _ = linux_icon;
        let script = match mac_sound {
            Some(sound) => format!(
                "display notification \"{}\" with title \"{}\" sound name \"{sound}\"",
                escape_osascript(&body),
                escape_osascript(&title),
            ),
            None => format!(
                "display notification \"{}\" with title \"{}\"",
                escape_osascript(&body),
                escape_osascript(&title),
            ),
        };
        let _ = std::process::Command::new("osascript")
            .args(["-e", &script])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }

    #[cfg(target_os = "linux")]
    {
        let _ = mac_sound;
        // `-a` brands the toast as ctdozlite. Do not pass `-n`/`--app-icon`:
        // libnotify before 0.8.8 rejects unknown `-n` and drops the banner.
        // `-i` is the large notification image: cached avatar when provided,
        // otherwise the same app icon via [`DEFAULT_CHAT_ICON`].
        let _ = std::process::Command::new("notify-send")
            .args([
                "-a",
                "ctdozlite",
                "-i",
                linux_icon,
                "--",
                &title,
                &body,
            ])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }

    #[cfg(target_os = "windows")]
    {
        let _ = (linux_icon, mac_sound);
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // Pass notification text as data (environment), never as PowerShell code:
        // even doubled `''` escaping is fragile against smart-quote/encoding
        // edge cases (`’; Start-Process calc; ’x`). The script below contains
        // no interpolated text; it reads the literal values from the environment.
        let ps_script =
            "Add-Type -AssemblyName System.Windows.Forms; \
             $n = New-Object System.Windows.Forms.NotifyIcon; \
             $n.Icon = [System.Drawing.SystemIcons]::Information; \
             $n.BalloonTipTitle = $env:CTDOZLITE_NOTIFY_TITLE; \
             $n.BalloonTipText = $env:CTDOZLITE_NOTIFY_BODY; \
             $n.Visible = $true; \
             $n.ShowBalloonTip(6000); \
             Start-Sleep -Seconds 6; \
             $n.Dispose();";
        let _ = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                ps_script,
            ])
            .env("CTDOZLITE_NOTIFY_TITLE", &title)
            .env("CTDOZLITE_NOTIFY_BODY", &body)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = (title, body, linux_icon, mac_sound);
    }
}

/// Fallback Linux icon name when no file path is available (RPM / host install).
/// Theme / desktop-entry name so the toast matches the app launcher icon.
pub const DEFAULT_CHAT_ICON: &str = "ctdozlite";

/// AppImage-bundled PNG paths under `$APPDIR` (see CI AppDir layout).
#[cfg(target_os = "linux")]
const APPIMAGE_ICON_RELS: &[&str] = &[
    "usr/share/icons/hicolor/256x256/apps/ctdozlite.png",
    "ctdozlite.png",
];

/// Prefer a real file under an AppImage mount; otherwise the theme name.
///
/// Bare AppImages do not install `ctdozlite` into the host hicolor theme, so
/// `notify-send -i ctdozlite` can fail to resolve. The Type-2 runtime sets
/// `APPDIR` to the mount that already ships these PNGs — use that path when
/// present. No `/tmp` copy.
#[cfg(target_os = "linux")]
pub fn resolve_linux_fallback_icon_in(appdir: Option<&Path>) -> String {
    if let Some(dir) = appdir {
        for rel in APPIMAGE_ICON_RELS {
            let path = dir.join(rel);
            if path.is_file() {
                let absolute = path
                    .canonicalize()
                    .or_else(|_| std::path::absolute(&path))
                    .unwrap_or(path);
                return absolute.to_string_lossy().into_owned();
            }
        }
    }
    DEFAULT_CHAT_ICON.to_string()
}

#[cfg(target_os = "linux")]
fn linux_fallback_icon() -> &'static str {
    use std::sync::OnceLock;
    static ICON: OnceLock<String> = OnceLock::new();
    ICON.get_or_init(|| {
        let appdir = std::env::var_os("APPDIR").map(std::path::PathBuf::from);
        resolve_linux_fallback_icon_in(appdir.as_deref())
    })
    .as_str()
}

#[cfg(not(target_os = "linux"))]
fn linux_fallback_icon() -> &'static str {
    DEFAULT_CHAT_ICON
}

/// Post a generic chat OS banner (no bundled sound; sound goes through
/// [`play_notification_sound`] so the settings toggle stays authoritative).
pub fn notify(title: &str, body: &str) {
    notify_with_icon(title, body, None);
}

/// Like [`notify`], but `icon` may be a local file path (preferred) or a theme
/// icon name. Empty / missing values fall back to [`linux_fallback_icon`]
/// (AppImage `$APPDIR` PNG when set, else [`DEFAULT_CHAT_ICON`]).
pub fn notify_with_icon(title: &str, body: &str, icon: Option<&str>) {
    let linux_icon = match icon.map(str::trim).filter(|s| !s.is_empty()) {
        Some(path) => path,
        None => linux_fallback_icon(),
    };
    dispatch(title, body, linux_icon, None);
}

/// Post the updater banner, preserving its historical `Glass` sound on macOS.
pub fn notify_update(title: &str, body: &str) {
    dispatch(title, body, "software-update-available", Some("Glass"));
}

/// Post one banner per new-message thread (at most 3), plus a summary banner
/// when more threads have unread mail. No-op on an empty slice.
///
/// Each entry is `(title, body, optional_linux_icon)` where the icon is a
/// cached avatar path when available.
pub fn notify_chat_batch(banners: &[(String, String, Option<String>)]) {
    if banners.is_empty() {
        return;
    }
    for (title, body, icon) in banners.iter().take(3) {
        notify_with_icon(title, body, icon.as_deref());
    }
    if banners.len() > 3 {
        notify(
            "ctdozlite",
            &format!("… và {} hội thoại khác có tin nhắn mới", banners.len() - 3),
        );
    }
}

/// Banner body for a reaction on one of my own messages.
/// `reactor` is the display name (or uid fallback), `emoji` the reaction glyph
/// (empty for legacy payloads → generic "cảm xúc"), `snippet` the reacted-to
/// message text (may be empty).
pub(crate) fn reaction_banner_body(reactor: &str, emoji: &str, snippet: &str) -> String {
    let reactor = reactor.trim();
    let what = {
        let e = emoji.trim();
        if e.is_empty() {
            "cảm xúc".to_string()
        } else {
            e.to_string()
        }
    };
    let mut body = format!("{reactor} đã thả {what} vào tin nhắn của bạn");
    let snippet = compact_text(snippet, 120);
    if !snippet.is_empty() {
        body.push_str(&format!(": {snippet}"));
    }
    body
}

/// Play the notification sound once, fire-and-forget. Only call when both
/// `enable_notifications` and `play_notification_sound` are on.
pub fn play_notification_sound() {
    #[cfg(target_os = "macos")]
    {
        for candidate in [
            "/System/Library/Sounds/Glass.aiff",
            "/System/Library/Sounds/Ping.aiff",
        ] {
            if Path::new(candidate).exists() {
                let _ = std::process::Command::new("afplay")
                    .arg(candidate)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn();
                break;
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        let mut played = false;
        let ogg = "/usr/share/sounds/freedesktop/stereo/message.oga";
        if Path::new(ogg).exists() {
            played = std::process::Command::new("paplay")
                .arg(ogg)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .is_ok();
        }
        if !played {
            let _ = std::process::Command::new("canberra-gtk-play")
                .args(["-i", "message"])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn();
        }
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                "[System.Media.SystemSounds]::Asterisk.Play();",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
}

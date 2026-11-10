# Historical comments from the PR #184 rebase

These comments are preserved verbatim from upstream source before the native video and account-state merge. They describe historical code, and do not necessarily describe the merged implementation. Line numbers identify the upstream version used for the rebase.

`src/chat.rs:1735`

```text
/// Load locally cached conversations scoped strictly to `uin` (`accounts/<uin>_threads.json`),
```

`src/chat.rs:1736`

```text
/// falling back to legacy `threads_cache.json` ONLY when `uin` is empty/unassigned.
```

`src/chat.rs:1840`

```text
/// Persist thread-list snapshot strictly to `accounts/<uin>_threads.json` when `uin` is known
```

`src/chat.rs:1841`

```text
/// (never touching a shared `threads_cache.json` across accounts).
```

`src/chat.rs:7543`

```text
/// and persist to `zalo_history.db` and `threads_cache.json`.
```

`src/history_sync.rs:4`

```text
//!   message already in `zalo_history.db`, so a second run resumes where the first stopped.
```

`src/history_sync.rs:5`

```text
//! - Phone message sync (`sync_phone_messages`, #68) triggers Zalo's mobile pull endpoints
```

`src/history_sync.rs:6`

```text
//!   (`/api/message/pull_mobile_msg` cmd `12000` & `/api/transfer-sync-v2/request-sync` cmd `12888`),
```

`src/history_sync.rs:8`

```text
//!   across all 1-1 and group threads in 25-thread chunks, and syncs recent cloud/group history into `zalo_history.db`.
```

`src/history_sync.rs:824`

```text
        // từ Sync V2/V1 trước khi ghi `accounts/<uin>_threads.json`.
```

`src/history_sync.rs:859`

```text
/// Download, decrypt, decompress and ingest a mobile backup container (.db.crypt)
```

`src/history_sync.rs:860`

```text
/// into `accounts/<uin>_history.db` and hydrate `accounts/<uin>_threads.json`.
```

`src/gui.rs:4237`

```text
                    // Worker đã snapshot DB acc cũ trước khi switch — flush pending
```

`src/gui.rs:4238`

```text
                    // ở đây phòng trường hợp GUI còn draft treo chưa kịp lưu.
```

`src/gui.rs:4255`

```text
                    // Acc mới mang vanish policy riêng — rebuild watch để sweep
```

`src/gui.rs:4256`

```text
                    // thread khôi phục từ SQLite, không giữ watch của acc cũ (#875).
```

`src/media.rs:346`

```text
/// Return cached `(mic_devices, camera_devices)` or enumerate once (with `refresh=true` to rescan).
```

`src/media.rs:362`

```text
/// Return cached `(mics, cams, is_scanning)` immediately without blocking the UI thread.
```

`src/media.rs:363`

```text
/// Spawns a background scan on cold cache or when `refresh` is true.
```

`src/media.rs:1193`

```text
/// Choose the active capture camera device, falling back to the first non-failed enumerated camera
```

`src/media.rs:1194`

```text
/// when `selected` is empty or refers to a disconnected device.
```

`src/media.rs:1233`

```text
/// Spawn a background webcam capture thread via `ffmpeg -f dshow` (on Windows) that encodes live 320x240 15fps
```

`src/media.rs:1234`

```text
/// Constrained Baseline H.264 access units for RTP transmission AND decodes a local PIP preview for the call window.
```

`src/media.rs:1255`

```text
        // Optional local preview decoder (`ffmpeg` H.264 -> 240x180 RGBA)
```

`src/media.rs:1861`

```text
/// Choose the outbound H.264 access unit for one 66ms video TX tick.
```

`src/media.rs:1862`

```text
/// Returns `None` whenever `cam_enabled` is false so disabled cameras do not emit placeholder video.
```

`src/media.rs:2247`

```text
            // Drain latest live webcam access unit if available (or read shared webcam stream for extra legs)
```

`src/media.rs:2860`

```text
/// Access Unit Delimiter NAL (`primary_pic_type=7`), written before every access unit sent to ffmpeg.
```

`src/media.rs:2863`

```text
/// Spawn a headless `ffmpeg` pipe to decode incoming H.264 Annex-B NAL units into `480×360` RGBA frames.
```

`src/media.rs:2864`

```text
/// Trim black letterbox/pillarbox borders added by `ffmpeg pad` so the returned RGBA buffer
```

`src/media.rs:3098`

```text
                    // Write the normalized access unit followed by an AUD delimiter so ffmpeg's
```

`src/media.rs:3099`

```text
                    // H.264 parser knows the access unit is complete and emits the frame immediately.
```

`src/media.rs:3139`

```text
/// Play a pleasant, zero-latency Zalo-style two-tone notification chime (`E5` -> `B5`) via a warm background thread.
```

`src/reactions.rs:905`

```text
    /// Store events by message and event id. Returns the subset actually
```

`src/reactions.rs:906`

```text
    /// inserted (replays and duplicates excluded) so callers can count each
```

`src/reactions.rs:907`

```text
    /// accepted event exactly once (#473, gui.rs:1773).
```

`src/store.rs:294`

```text
    /// One-time migration (`user_version = 2`): repairs Sync V2 messages that were previously
```

`src/store.rs:3084`

```text
/// Recover the 32-character XOR key from LevelDB in `Partitions/zalo/Local Storage/leveldb`.
```

`src/store.rs:3165`

```text
/// Decrypt single official Zalo PC database bytes using PBKDF2-HMAC-SHA512 + AES-256-CBC (SQLCipher v4 profile).
```

## Historical branch comments

These verbatim comments come from the incoming branch before rebasing. Line numbers refer to that version.

`src/call.rs:298`

```text
// ---------------------------------------------------------------------------
```

`src/call.rs:300`

```text
// ---------------------------------------------------------------------------
```

`src/call.rs:847`

```text
// ---------------------------------------------------------------------------
```

`src/call.rs:849`

```text
// ---------------------------------------------------------------------------
```

`src/call.rs:863`

```text
        //
```

`src/call.rs:1119`

```text
// ---------------------------------------------------------------------------
```

`src/call.rs:1121`

```text
// ---------------------------------------------------------------------------
```

`src/chat.rs:522`

```text
    // The parser layer wires this helper in the dependent protocol change.
```

`src/chat.rs:673`

```text
//
```

`src/chat.rs:681`

```text
//
```

`src/chat.rs:684`

```text
// hết hạn sau `duration_sec`. Tin cũ hơn lúc bật không bị ảnh hưởng.
```

`src/chat.rs:4884`

```text
    // `pointCate` ranking) and exclude legacy round-emoji/photo-meme packs when character packs exist.
```

`src/chat.rs:6898`

```text
    // 3. Resolve display names for any newly discovered threads
```

`src/chat.rs:7162`

```text
    // Zalo specific photo CDNs and subpaths
```

`src/chat.rs:8429`

```text
    // 2. 1-on-1 or self ("Cloud của tôi") message routing
```

`src/history_sync.rs:240`

```text
    // 1. Thử đọc key đã lưu.
```

`src/history_sync.rs:258`

```text
    // 2. Gen mới + lưu với quyền riêng tư.
```

`src/history_sync.rs:2898`

```text
        // Key cố định của máy (lưu file): 2 lần gọi phải TRÙNG nhau.
```

`src/gui.rs:154`

```text
    // leaving an unrendered black border on the top/left edges.
```

`src/gui.rs:547`

```text
            // Enable hardware-clipped rounded corners on Windows 11; Windows 10 ignores safely.
```

`src/gui.rs:1251`

```text
    // 1. Cài đặt chung
```

`src/gui.rs:1259`

```text
    // 2. Quyền riêng tư
```

`src/gui.rs:1272`

```text
    // 3. Giao diện
```

`src/gui.rs:1287`

```text
    // 4. Thông báo
```

`src/gui.rs:1290`

```text
    // 5. Tin nhắn
```

`src/gui.rs:1306`

```text
    // 6. Tiện ích
```

`src/gui.rs:1311`

```text
    // 7. Thiết bị cuộc gọi (Mic & Camera)
```

`src/gui.rs:1319`

```text
    // Nhãn phân loại thread (WaveA3 gán tay chuột phải). Sibling đang dùng nhưng thiếu khai báo.
```

`src/gui.rs:1327`

```text
    // 9. Cập nhật tự động qua GitHub Releases API
```

`src/gui.rs:1330`

```text
    // 10. Proxy & Đa tài khoản (#64)
```

`src/gui.rs:1745`

```text
    // Theme state
```

`src/gui.rs:1750`

```text
    // Session state
```

`src/gui.rs:1764`

```text
    // Login screen state
```

`src/gui.rs:1771`

```text
    // QR state
```

`src/gui.rs:1775`

```text
    // Chat screen state
```

`src/gui.rs:1786`

```text
    // Reply / forward state
```

`src/gui.rs:2020`

```text
    // Background channels
```

`src/gui.rs:3038`

```text
                        // Group Workspace: flush ghi chú đang treo (debounce) trước khi merge —
```

`src/gui.rs:3039`

```text
                        // đổi nhóm nhanh (drawer chưa mở/đóng) không mất chữ đã gõ.
```

`src/gui.rs:3062`

```text
                        // Group Workspace: toast khớp keyword gom ở đây để bắn sau merge
```

`src/gui.rs:3063`

```text
                        // (tránh borrow `existing` + `self` cùng lúc trong vòng lặp).
```

`src/gui.rs:3065`

```text
                        // Script on_message: (thread_id, tin mới) chờ chạy sau merge (tránh borrow).
```

`src/gui.rs:3105`

```text
                                    // Empty thread receiving its initial history snapshot must not fire alerts.
```

`src/gui.rs:4246`

```text
                    // Avatars and thumbnails are drawn far below their pixel size; without
```

`src/gui.rs:4247`

```text
                    // mipmaps the downscale aliases into a grainy image. Live call frames are
```

`src/gui.rs:4248`

```text
                    // replaced every frame, so they skip the mipmap generation cost.
```

`src/gui.rs:5285`

```text
// ---------------------------------------------------------------------------
```

`src/gui.rs:5287`

```text
// ---------------------------------------------------------------------------
```

`src/gui.rs:5289`

```text
// ---------------------------------------------------------------------------
```

`src/gui.rs:5291`

```text
// ---------------------------------------------------------------------------
```

`src/gui.rs:5326`

```text
        // Ctrl+Q and the tray's "Thoát" quit; closing the window only hides it to the
```

`src/gui.rs:5327`

```text
        // tray while a tray icon is shown, so the app keeps receiving messages.
```

`src/gui.rs:5526`

```text
        // Dev Inspector Panel
```

`src/gui.rs:5570`

```text
        // Main Workspace
```

`src/gui.rs:5605`

```text
// ---------------------------------------------------------------------------
```

`src/gui.rs:5606`

```text
// Screen Renderers
```

`src/gui.rs:5607`

```text
// ---------------------------------------------------------------------------
```

`src/gui.rs:5827`

```text
        // Keep the top-right window control buttons (Close / Max / Min / Theme) clickable
```

`src/gui.rs:5828`

```text
        // even right up to the top-right corner of the frameless window.
```

`src/gui.rs:5924`

```text
                    // 1. App Logo (20x20)
```

`src/gui.rs:5966`

```text
                    // 2. Right-side Window Control Buttons
```

`src/gui.rs:5970`

```text
                        // Close Button (46x32)
```

`src/gui.rs:6013`

```text
                        // Maximize / Restore Button (46x32)
```

`src/gui.rs:6064`

```text
                        // Minimize Button (46x32)
```

`src/gui.rs:6085`

```text
                        // Quick Theme Toggle (36x32)
```

`src/gui.rs:6755`

```text
    // Query HKCU\...\Personalize\AppsUseLightTheme without extra crate deps (0 = dark, 1 = light).
```

`src/gui/messages.rs:3`

```text
// ---------------------------------------------------------------------------
```

`src/gui/messages.rs:5`

```text
// ---------------------------------------------------------------------------
```

`src/gui/messages.rs:2339`

```text
    // 1. Optional user comment above the link
```

`src/gui/messages.rs:5413`

```text
                    // 0. Hàng emoji thả cảm xúc (giống Zalo gốc khi chuột phải)
```

`src/gui/messages.rs:5462`

```text
                    // 1. Trả lời (Quote)
```

`src/gui/messages.rs:5470`

```text
                    // 2. Chia sẻ (Forward)
```

`src/gui/messages.rs:5478`

```text
                    // 3. Copy tin nhắn
```

`src/gui/messages.rs:5486`

```text
                    // 3b. Dịch tin nhắn (qua MyMemory). Có bản dịch → "Ẩn bản
```

`src/gui/messages.rs:5547`

```text
                    // 5. Lưu tin (đồng bộ 2 chiều với star) — WaveA2.
```

`src/gui/messages.rs:5558`

```text
                    // 5b. Nhắc tôi về tin này (WaveA1 nhắc hẹn trên tin nhắn).
```

`src/gui/messages.rs:5567`

```text
                    // 5b. Hẹn giờ / Nhắc hẹn cho tin nhắn này (#94)
```

`src/gui/messages.rs:5576`

```text
                    // 6. Nếu là ảnh: Xem ảnh phóng to
```

`src/gui/messages.rs:5679`

```text
                    // 7b. Sửa tin (WaveA3): chỉ text của mình trong 15 phút.
```

`src/gui/messages.rs:5718`

```text
                    // 9. Xóa chỉ ở phía tôi
```

`src/gui/messages.rs:5739`

```text
                    // Hovering another row of the main menu closes the flyout.
```

`src/gui/messages.rs:5772`

```text
            // Content rect -> frame edge is the 10 px inner margin.
```

`src/gui/messages.rs:6068`

```text
                        // 1. Quick Reply (Quote)
```

`src/gui/messages.rs:6089`

```text
                        // 2. Quick Forward / Share
```

`src/media.rs:505`

```text
// Valid libx264-encoded H.264 Constrained Baseline (320x240, 15 fps) SPS/PPS/IDR/P-slice NAL units
```

`src/media.rs:1377`

```text
    // Shared 16kHz mono buffers
```

`src/media.rs:1463`

```text
    // Opus codecs
```

`src/media.rs:1543`

```text
        // --- Capture: take 320 samples (or emit comfort-noise every 20ms so peer never sees 0kbps) ---
```

`src/media.rs:1614`

```text
        // --- Video: synthetic H.264 stream (90 kHz clock, 15 fps) in the Zalo wire format ---
```

`src/media.rs:1805`

```text
        // --- RTCP from the keepalive task's socket reader: PLI / FIR -> force a keyframe ---
```

`src/media.rs:1806`

```text
        // --- Drain datagrams from the RTCP socket inbox + up to 64 datagrams from the RTP socket ---
```

`src/media.rs:2173`

```text
        // --- send-side health: result counters of every UDP send + longest stall of this loop ---
```

`src/store.rs:1371`

```text
        // Mỗi điều kiện thêm 1 placeholder `?` để rusqlite bind đúng thứ tự.
```

`src/store.rs:2976`

```text
    // 4. Import all message databases in Core/Message
```

`src/tui.rs:1`

```text
//! Responsive TUI interface powered by Ratatui & Crossterm.
```

`src/tui.rs:3`

```text
//! Design goals:
```

`src/tui.rs:4`

```text
//! - Non-blocking: every network call runs in a `tokio::spawn` worker and reports
```

`src/tui.rs:5`

```text
//!   back over an mpsc channel, so the 30 ms render loop never stalls.
```

`src/tui.rs:6`

```text
//! - ASCII-safe chrome (single-width borders and tags) for Windows consoles while
```

`src/tui.rs:7`

```text
//!   keeping original UTF-8 message content.
```

`src/tui.rs:8`

```text
//! - GUI parity: search/filter/unread, scrollback, quote, reactions, delete,
```

`src/tui.rs:9`

```text
//!   attachments, sticker store, group history and the dev log inspector.
```

`src/tui.rs:2792`

```text
    // 1. Header bar
```

`src/tui.rs:2865`

```text
    // 2. Body: thread list | chat area
```

`src/tui.rs:3280`

```text
    // 4. Overlays
```

`src/tui.rs:3306`

```text
                        // URL ends at whitespace
```

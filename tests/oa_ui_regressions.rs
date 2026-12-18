use base64::Engine;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde_json::json;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use zalo_rust::chat::{
    extract_oa_rich_card, is_generic_thread_name, is_placeholder_thread_name, profile_is_oa,
};
use zalo_rust::store::{MessageStore, StoredThread};

fn temp_db(tag: &str) -> std::path::PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "ctdz-oa-ui-{tag}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("history.db")
}

#[test]
fn hoi_thoai_placeholder_is_recognized_and_upgraded_in_sqlite() {
    assert!(is_generic_thread_name("Hội thoại 10000000"));
    assert!(is_placeholder_thread_name(
        "Hội thoại 10000000",
        "1000000000000000001"
    ));
    assert!(!is_placeholder_thread_name(
        "Hội thoại công việc",
        "1000000000000000001"
    ));

    let db_path = temp_db("upgrade");
    let mut store = MessageStore::open(db_path.to_str().unwrap()).unwrap();
    store
        .upsert_thread(&StoredThread {
            thread_id: "1000000000000000001".to_string(),
            name: "Hội thoại 10000000".to_string(),
            is_group: false,
            last_ts: 100,
            vanish_duration_sec: 0,
            vanish_started_at_sec: 0,
            last_read_msg_id: String::new(),
        })
        .unwrap();

    store
        .upsert_thread(&StoredThread {
            thread_id: "1000000000000000001".to_string(),
            name: "Trang Demo".to_string(),
            is_group: false,
            last_ts: 200,
            vanish_duration_sec: 0,
            vanish_started_at_sec: 0,
            last_read_msg_id: String::new(),
        })
        .unwrap();

    store
        .upsert_thread(&StoredThread {
            thread_id: "1000000000000000001".to_string(),
            name: "Hội thoại 10000000".to_string(),
            is_group: false,
            last_ts: 300,
            vanish_duration_sec: 0,
            vanish_started_at_sec: 0,
            last_read_msg_id: String::new(),
        })
        .unwrap();

    let rows = store.all_threads().unwrap();
    let row = rows
        .iter()
        .find(|t| t.thread_id == "1000000000000000001")
        .unwrap();
    assert_eq!(row.name, "Trang Demo");
    let _ = std::fs::remove_dir_all(db_path.parent().unwrap());
}

#[test]
fn profile_is_oa_distinguishes_users_from_official_accounts() {
    assert_eq!(
        profile_is_oa(&json!({ "type": 0, "oaInfo": null })),
        Some(false)
    );
    assert_eq!(profile_is_oa(&json!({ "type": 5 })), Some(true));
    assert_eq!(profile_is_oa(&json!({ "type": "7" })), Some(true));
    assert_eq!(profile_is_oa(&json!({ "oaInfo": { "id": 1 } })), Some(true));
    assert_eq!(profile_is_oa(&json!({ "displayName": "Alice" })), None);
}

#[test]
fn extract_oa_rich_card_decodes_compressed_zinstant_data() {
    let payload_json = json!({
        "pcItem": {
            "data_type": 4,
            "data_url": "https://fixture.zadn.vn/static/fixture/demo?data=html"
        },
        "customMsg": { "msg": { "vi": "Tin từ OA" } }
    })
    .to_string();

    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    enc.write_all(payload_json.as_bytes()).unwrap();
    let compressed = enc.finish().unwrap();
    let b64u = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&compressed);

    let raw = json!({
        "zinstant_data": { "data": b64u }
    });
    let card = extract_oa_rich_card("chat.webcontent.v2", Some(&raw)).unwrap();
    assert_eq!(
        card.zinstant_html_url.as_deref(),
        Some("https://fixture.zadn.vn/static/fixture/demo?data=html")
    );
    assert!(card.needs_zinstant_hydrate());
}

#[test]
fn hidden_chat_pin_create_verify_and_requirement_gate() {
    use zalo_rust::app_lock::{
        create_hidden_pin_digest, hidden_chat_requires_pin, verify_hidden_pin_digest,
    };

    assert!(create_hidden_pin_digest("123").is_err());
    assert!(create_hidden_pin_digest("abcd").is_err());
    assert!(create_hidden_pin_digest("12345").is_err());

    let (salt_a, hash_a) = create_hidden_pin_digest("2580").unwrap();
    let (salt_b, hash_b) = create_hidden_pin_digest("2580").unwrap();
    assert_ne!(salt_a, salt_b);
    assert_ne!(hash_a, hash_b);

    assert!(verify_hidden_pin_digest("2580", &salt_a, &hash_a));
    assert!(!verify_hidden_pin_digest("0000", &salt_a, &hash_a));
    assert!(!verify_hidden_pin_digest("2581", &salt_a, &hash_a));

    assert!(!hidden_chat_requires_pin(false, &salt_a, &hash_a));
    assert!(!hidden_chat_requires_pin(true, "", &hash_a));
    assert!(!hidden_chat_requires_pin(true, &salt_a, ""));
    assert!(hidden_chat_requires_pin(true, &salt_a, &hash_a));
}

#[test]
fn opaque_hoi_thoai_codes_detected_as_placeholder() {
    assert!(is_placeholder_thread_name("Hội thoại SI3CK2AF", "si3ck2af"));
    assert!(is_placeholder_thread_name("Hội thoại VT5FKOEG", "123456"));
    assert!(is_placeholder_thread_name("Hội thoại LKUTCNMS", "999999"));
    assert!(!is_placeholder_thread_name("Hội thoại công việc", "123456"));
}

#[test]
fn reply_to_thumb_persists_across_store_roundtrip() {
    use zalo_rust::chat::ChatMessage;
    use zalo_rust::store::StoredMessage;

    let mut store = MessageStore::open(":memory:").unwrap();
    let tid = "1000000000000000002".to_string();
    store
        .upsert_thread(&StoredThread {
            thread_id: tid.clone(),
            name: "Nhóm test".to_string(),
            is_group: true,
            last_ts: 1_795_977_500_000,
            vanish_duration_sec: 0,
            vanish_started_at_sec: 0,
            last_read_msg_id: String::new(),
        })
        .unwrap();

    let expected_thumb = "https://example.invalid/gr/jpg/abc/def.jpg".to_string();
    let msg = ChatMessage {
        id: "msg_quote_thumb_1".to_string(),
        sender: "User A".to_string(),
        text: "@User B ok".to_string(),
        ts: 1_795_977_500_000,
        is_outgoing: false,
        reply_to_id: Some("orig_1".to_string()),
        reply_to_sender: Some("User B".to_string()),
        reply_to_text: Some("[Hình ảnh]".to_string()),
        reply_to_thumb: Some(expected_thumb.clone()),
        ..Default::default()
    };
    let mut sm = StoredMessage::from(&msg);
    sm.thread_id = tid.clone();
    store.upsert_message(&sm).unwrap();

    let mut threads = Vec::new();
    store.hydrate_threads(&mut threads, 50).unwrap();
    let t = threads.iter().find(|t| t.id == tid).unwrap();
    let loaded = t
        .messages
        .iter()
        .find(|m| m.id == "msg_quote_thumb_1")
        .unwrap();
    assert_eq!(loaded.reply_to_thumb.as_deref(), Some(expected_thumb.as_str()));
}

#[test]
fn oa_card_and_clamped_banners_do_not_shift_stream_left() {
    use eframe::egui;
    use zalo_rust::chat::{ChatMessage, OaCardButton, OaRichCard};
    use zalo_rust::gui::{
        render_chat_stream_frame, render_clamped_centered_banner, render_oa_card_for_test,
        ChatStreamFrameOpts,
    };

    let oa_msg = ChatMessage {
        id: "oa_msg_1".to_string(),
        sender: "Trợ lý Kiki".to_string(),
        text: "Kiki Auto ra mắt 2 tính năng mới".to_string(),
        ts: 1_797_400_000_000,
        is_outgoing: false,
        ..Default::default()
    };
    let oa_card = OaRichCard {
        card_type: "zinstant".to_string(),
        source_label: Some("Zalo Official Account • Rất dài không ngắt dòng để thử tràn khung".to_string()),
        title: Some("Kiki Auto ra mắt 2 tính năng mới trên xe hơi".to_string()),
        description: Some("Mô tả chi tiết bài viết OA với nội dung đủ dài để wrap gọn trong thẻ.".to_string()),
        buttons: vec![
            OaCardButton {
                label: "Xem video".to_string(),
                action: Some("oa.open.url".to_string()),
                url: Some("https://example.invalid/video".to_string()),
            },
            OaCardButton {
                label: "Xem bài viết".to_string(),
                action: Some("oa.open.url".to_string()),
                url: Some("https://example.invalid/post".to_string()),
            },
        ],
        ..Default::default()
    };

    for (viewport_w, label) in [(1000.0_f32, "standard"), (240.0_f32, "narrow")] {
        let ctx = egui::Context::default();
        let raw_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(viewport_w, 720.0),
            )),
            ..Default::default()
        };
        let mut host_rect = egui::Rect::NOTHING;
        let mut stream_min_x = 0.0_f32;
        let mut card_rect = egui::Rect::NOTHING;
        let _ = ctx.run(raw_input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let central_rect = ui.max_rect();
                let tid = format!("oa_{label}");
                let (hr, smx, _) = render_chat_stream_frame(
                    ui,
                    ChatStreamFrameOpts {
                        central_rect,
                        thread_id: &tid,
                        msg_area_height: 600.0,
                        force_snap: true,
                        jump_active: false,
                    },
                    |ui, stream_w| {
                        render_clamped_centered_banner(ui, stream_w, |ui| {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(
                                        "Không tìm thấy tin nhắn nào khớp từ khóa \"khong_tim_thay_chuoi_rat_dai_khong_dau_cach_1234567890_abcdefghijklmnopqrstuvwxyz\".",
                                    ),
                                )
                                .wrap(),
                            );
                        });
                    },
                    |ui| {
                        card_rect = render_oa_card_for_test(ui, &oa_msg, &oa_card, true);
                    },
                );
                host_rect = hr;
                stream_min_x = smx;
            });
        });

        assert!(
            stream_min_x >= host_rect.min.x + 17.5,
            "[{label}] stream_min_x ({stream_min_x}) shifted left of host_rect.min.x + margin ({})",
            host_rect.min.x + 18.0
        );
        assert!(
            card_rect.min.x >= host_rect.min.x + 17.5,
            "[{label}] OA card rect min.x ({}) shifted left and clipped at {}",
            card_rect.min.x,
            host_rect.min.x
        );
    }
}

#[test]
fn jxl_and_jpg_share_canonical_thumb_url() {
    let jxl = "https://example.invalid/gr/jxl/test/fixture.jxl";
    let jpg = "https://example.invalid/gr/jpg/test/fixture.jpg";
    assert_eq!(zalo_rust::store::jxl_to_jpg_url(jxl), jpg);
    assert_eq!(zalo_rust::store::jxl_to_jpg_url(jpg), jpg);
}

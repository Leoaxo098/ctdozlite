#[cfg(test)]
use super::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::ChatMessage;

    #[test]
    fn android_sender_identity_uses_each_accounts_backup_mapping() {
        let mappings = std::collections::HashMap::from([
            ("101.db".into(), "web-account-a".into()),
            ("202.db".into(), "web-account-b".into()),
            ("group_303.db".into(), "web-account-b".into()),
        ]);
        assert_eq!(
            android_self_sender_id("web-account-a", &mappings).unwrap(),
            101
        );
        assert_eq!(
            android_self_sender_id("web-account-b", &mappings).unwrap(),
            202
        );
    }

    #[test]
    fn android_sender_identity_rejects_missing_mapping_even_for_decimal_web_uin() {
        assert!(android_self_sender_id("1234567890123456789", &Default::default()).is_err());
    }

    #[test]
    fn android_sender_identity_rejects_ambiguous_backup_mapping() {
        let mappings = std::collections::HashMap::from([
            ("101.db".into(), "web-account-a".into()),
            ("202.db".into(), "web-account-a".into()),
        ]);
        assert!(android_self_sender_id("web-account-a", &mappings).is_err());
    }

    fn thread_with(ids: &[&str]) -> Thread {
        Thread {
            id: "g1".into(),
            name: "Nhóm".into(),
            preview: String::new(),
            time: String::new(),
            avatar: None,
            is_group: true,
            messages: ids
                .iter()
                .map(|id| ChatMessage {
                    id: (*id).into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn history_sync_requires_an_advancing_cursor_when_more_pages_exist() {
        assert_eq!(require_next_cursor(Some("20".into()), "10").unwrap(), "20");
        assert!(require_next_cursor(None, "10").is_err());
        assert!(require_next_cursor(Some("10".into()), "10").is_err());
    }

    #[test]
    fn sync_error_summary_does_not_expose_session_details() {
        let error: anyhow::Error = crate::session::SessionError::new(600, "private message")
            .at("https://example.test/?params=private-token")
            .into();

        let summary = sync_error_summary(&error);
        assert_eq!(summary, "Zalo trả mã lỗi 600");
        assert!(!summary.contains("private"));
    }

    #[test]
    fn cursor_moves_to_the_oldest_server_message() {
        assert_eq!(
            next_cursor(&thread_with(&["5", "9"]), "9").as_deref(),
            Some("5")
        );
        assert_eq!(
            next_cursor(&thread_with(&["out_1", "7", "9"]), "9").as_deref(),
            Some("7")
        );
    }

    #[tokio::test]
    async fn wake_phone_sync_v2_rejects_logged_out_sessions_before_key_generation() {
        let session = Session::new(false, false, false).unwrap();
        let error = chat::wake_phone_sync_v2(&session)
            .await
            .expect_err("logged-out Sync v2 must not generate keys or queue a wakeup");
        assert!(error.to_string().contains("chưa đăng nhập"));
    }

    #[tokio::test]
    async fn sync_v2_import_checks_local_prerequisites_before_building_http_requests() {
        let session = Session::new(false, false, false).unwrap();
        let meta = import_sync_v2_meta(&session, "invalid-url")
            .await
            .unwrap_err();
        assert!(meta.to_string().contains("khóa Sync V2"), "{meta}");
        let messages = import_sync_v2_messages(&session, "invalid-url", false)
            .await
            .unwrap_err();
        assert!(messages.to_string().contains("metadata"), "{messages}");
    }

    #[test]
    fn cursor_stops_when_page_brought_nothing_older() {
        assert_eq!(next_cursor(&thread_with(&["5", "9"]), "5"), None);
        assert_eq!(next_cursor(&thread_with(&[]), "5"), None);
        assert_eq!(next_cursor(&thread_with(&["", "out_2"]), "5"), None);
    }

    #[cfg(test)]
    fn assert_sync_public_key_identity() {
        use base64::Engine;
        // Key cố định của máy (lưu file): 2 lần gọi phải TRÙNG nhau.
        // This helper only runs in a child process whose CWD is a fresh temporary directory.
        let k1 = generate_sync_public_key();
        assert!(std::path::Path::new("sync_rsa_identity.json").is_file());
        let k2 = generate_sync_public_key();
        assert_eq!(k1, k2);
        assert!(
            k1.starts_with("MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEA"),
            "must have valid ASN.1 RSA-2048 SPKI DER prefix: {k1}"
        );
        let raw = base64::engine::general_purpose::STANDARD
            .decode(&k1)
            .expect("valid base64");
        assert_eq!(raw.len(), 294);
        assert_eq!(&raw[raw.len() - 5..], &[0x02, 0x03, 0x01, 0x00, 0x01]);
    }

    #[test]
    fn generate_sync_public_key_produces_valid_rsa2048_spki_der_base64() {
        const CHILD_FLAG: &str = "CTDOZLITE_RSA_TEST_CHILD";
        if std::env::var_os(CHILD_FLAG).is_some() {
            assert_sync_public_key_identity();
            return;
        }

        let root = std::env::temp_dir().join(format!(
            "ctdozlite-rsa-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("generate_sync_public_key_produces_valid_rsa2048_spki_der_base64")
            .env(CHILD_FLAG, "1")
            .current_dir(&root)
            .output();
        std::fs::remove_dir_all(&root).unwrap();
        let output = output.expect("spawn isolated RSA identity test");
        assert!(
            output.status.success(),
            "isolated RSA identity test failed:
{}
{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn extract_mobile_sync_controls_parses_v1_and_v2_events() {
        let payload = serde_json::json!({
            "controls": [
                {
                    "content": {
                        "act_type": "transfer_sync2",
                        "act": "transfer_status",
                        "data": "{\"syncId\":\"abc123\",\"fromDevice\":0,\"status\":3}"
                    }
                },
                {
                    "content": {
                        "act_type": "syncmsgmb",
                        "act": "user_confirm",
                        "data": "{\"user_action\":2,\"pc_name\":\"ADMIN-PC\"}"
                    }
                },
                {
                    "content": {
                        "act_type": "transfer_sync2",
                        "act": "upload_batch",
                        "data": "{\"syncId\":\"abc123\",\"err\":0,\"msgUrl\":\"https://f.zalo.me/batch1\"}"
                    }
                }
            ]
        });
        let evs = crate::chat::extract_mobile_sync_controls(&payload);
        assert_eq!(
            evs,
            vec![
                crate::chat::MobileSyncControlEvent::WaitingConfirmOnPhone {
                    sync_id: "abc123".into()
                },
                crate::chat::MobileSyncControlEvent::MobileBusyRestoring,
                crate::chat::MobileSyncControlEvent::SyncV2Batch {
                    url: "https://f.zalo.me/batch1".into(),
                    sync_id: "abc123".into(),
                    batch_type: 0,
                    is_last: false,
                },
            ]
        );
    }

    #[test]
    fn decompress_sync_payload_detects_zlib_gzip_and_raw() {
        use std::io::Write;
        let raw = b"hello sync";
        // zlib
        let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        enc.write_all(raw).unwrap();
        let zlib_bytes = enc.finish().unwrap();
        assert_eq!(decompress_sync_payload(&zlib_bytes), raw);
        // gzip
        let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        enc.write_all(raw).unwrap();
        let gzip_bytes = enc.finish().unwrap();
        assert_eq!(decompress_sync_payload(&gzip_bytes), raw);
        // raw passthrough
        assert_eq!(decompress_sync_payload(raw), raw);
        // zstd (encode bằng crate zstd đã có)
        let zstd_bytes = zstd::encode_all(std::io::Cursor::new(raw), 1).unwrap();
        assert_eq!(decompress_sync_payload(&zstd_bytes), raw);
    }

    #[test]
    fn sync_v2_session_registry_gates_batches() {
        assert!(!has_sync_v2_session("nope-sync"));
        record_sync_v2_session("sync-1", "sess-aaa");
        assert!(has_sync_v2_session("sync-1"));
        assert!(!has_sync_v2_session("sync-2"));
        // Ghi đè cùng sync_id không trùng lặp.
        record_sync_v2_session("sync-1", "sess-bbb");
        assert!(has_sync_v2_session("sync-1"));
    }

    #[test]
    fn partition_id_mapping_resolves_noised_oneone_and_group_ids() {
        record_sync_v2_partition_map(&[
            ("noised_user_1".into(), "3247153953".into(), false),
            ("noised_grp_9".into(), "9988776655".into(), true),
        ]);
        assert_eq!(
            map_sync_v2_partition_id("oneone/noised_user_1"),
            ("3247153953".into(), Some(false))
        );
        assert_eq!(
            map_sync_v2_partition_id("group/noised_grp_9"),
            ("9988776655".into(), Some(true))
        );
        assert_eq!(
            map_sync_v2_partition_id("noised_grp_9"),
            ("9988776655".into(), Some(true))
        );
        assert_eq!(
            map_sync_v2_partition_id("oneone/unmapped_id"),
            ("unmapped_id".into(), Some(false))
        );
    }

    #[test]
    fn sync_v2_batch_dedup_marks_each_url_once() {
        assert!(mark_sync_v2_batch_seen(
            "s_dedup_1",
            2,
            "https://f.zalo.me/meta"
        ));
        assert!(!mark_sync_v2_batch_seen(
            "s_dedup_1",
            2,
            "https://f.zalo.me/meta"
        ));
        assert!(mark_sync_v2_batch_seen(
            "s_dedup_1",
            1,
            "https://f.zalo.me/msg1"
        ));
        assert!(!mark_sync_v2_batch_seen(
            "s_dedup_1",
            1,
            "https://f.zalo.me/msg1"
        ));
    }

    #[test]
    fn backup_v1_url_dedup_and_reset_work() {
        assert!(!mark_backup_url_seen("   "));
        assert!(mark_backup_url_seen("https://f.zalo.me/v1_backup.db.crypt"));
        assert!(!mark_backup_url_seen(
            "https://f.zalo.me/v1_backup.db.crypt"
        ));
        set_latest_mobile_temp_key("tmp_k");
        set_last_mobile_sync_status(Some("ok".into()));
        reset_for_account_switch();
        assert_eq!(latest_mobile_temp_key(), "");
        assert_eq!(last_mobile_sync_status(), None);
        assert!(mark_backup_url_seen("https://f.zalo.me/v1_backup.db.crypt"));
    }

    #[test]
    fn sync_v2_call_bubbles_and_archive_msg_types_decode_accurately() {
        // 1. Incoming answered voice call with bare "0:18" duration and sendBubbleMessage
        let call_in = decode_sync_v2_proto_message(
            ParsedProtoMsg {
                sender_id: "peer_1".into(),
                global_id: "c1".into(),
                msg_type: 12,
                timestamp: 1_730_450_000_000,
                content: "0:18".into(),
                attaches: vec![ParsedProtoAttach {
                    action: Some("recommened.calltime".into()),
                    title: Some("sendBubbleMessage".into()),
                    description: Some("Cuộc gọi".into()),
                    ..Default::default()
                }],
                ..Default::default()
            },
            "peer_1",
            "me_99",
            "Tôi",
            "Đỗ Thành",
        );
        assert_eq!(call_in.msg_type, "chat.ecall");
        assert_eq!(call_in.text, "📞 Cuộc gọi thoại đến (18s)");
        assert!(!call_in.raw_json.contains("sendBubbleMessage"));

        // 2. Outgoing cancelled voice call (empty content, reason=4)
        let call_cancel = decode_sync_v2_proto_message(
            ParsedProtoMsg {
                sender_id: "me_99".into(),
                global_id: "c2".into(),
                msg_type: 12,
                timestamp: 1_730_450_010_000,
                content: String::new(),
                attaches: vec![ParsedProtoAttach {
                    action: Some("recommened.misscall".into()),
                    params: Some(r#"{"calltype":0,"duration":0,"reason":4,"isCaller":1}"#.into()),
                    title: Some("sendBubbleMessage".into()),
                    description: Some("Cuộc gọi".into()),
                    ..Default::default()
                }],
                ..Default::default()
            },
            "peer_1",
            "me_99",
            "Tôi",
            "Đỗ Thành",
        );
        assert_eq!(call_cancel.msg_type, "chat.ecall");
        assert_eq!(call_cancel.text, "📞 Cuộc gọi thoại đi (0s) — Bạn đã hủy");

        // 3. Incoming missed voice call (empty content)
        let call_miss = decode_sync_v2_proto_message(
            ParsedProtoMsg {
                sender_id: "peer_1".into(),
                global_id: "c3".into(),
                msg_type: 12,
                timestamp: 1_730_450_020_000,
                content: String::new(),
                attaches: vec![ParsedProtoAttach {
                    action: Some("recommened.misscall".into()),
                    title: Some("sendBubbleMessage".into()),
                    description: Some("Cuộc gọi".into()),
                    ..Default::default()
                }],
                ..Default::default()
            },
            "peer_1",
            "me_99",
            "Tôi",
            "Đỗ Thành",
        );
        assert_eq!(call_miss.msg_type, "chat.ecall");
        assert_eq!(call_miss.text, "📞 Cuộc gọi thoại đến (0s) — Bạn bị nhỡ");

        // 4. Archive Photo (msg_type = 3) must NOT be misdecoded as Voice
        let photo = decode_sync_v2_proto_message(
            ParsedProtoMsg {
                sender_id: "peer_1".into(),
                global_id: "p1".into(),
                msg_type: 3,
                timestamp: 1_730_450_030_000,
                content: String::new(),
                attaches: vec![ParsedProtoAttach {
                    href: Some("https://photo-stal-27.zdn.vn/no/test.jpg".into()),
                    thumb: Some("https://photo-stal-27.zdn.vn/no/test_t.jpg".into()),
                    ..Default::default()
                }],
                ..Default::default()
            },
            "peer_1",
            "me_99",
            "Tôi",
            "Đỗ Thành",
        );
        assert_eq!(photo.msg_type, "chat.photo");
        assert_eq!(photo.text, "[Hình ảnh]");
        assert!(photo.raw_json.contains("Hình ảnh Zalo"));

        // 5. Archive ChatInfo (msg_type = 20) must NOT be misdecoded as Undo
        let sys_pin = decode_sync_v2_proto_message(
            ParsedProtoMsg {
                sender_id: "me_99".into(),
                global_id: "s1".into(),
                msg_type: 20,
                timestamp: 1_730_450_040_000,
                content: String::new(),
                attaches: vec![ParsedProtoAttach {
                    title: Some("Đtc đã ghim tin nhắn hi.".into()),
                    ..Default::default()
                }],
                ..Default::default()
            },
            "peer_1",
            "me_99",
            "Tôi",
            "Đỗ Thành",
        );
        assert_eq!(sys_pin.msg_type, "chat.system");
        assert_eq!(sys_pin.text, "Đtc đã ghim tin nhắn hi.");
    }

    #[test]
    fn sync_v2_oa_list_action_and_webcontent_preserve_oa_card() {
        let oa_list = decode_sync_v2_proto_message(
            ParsedProtoMsg {
                sender_id: "6091808854554923872".into(),
                global_id: "oa1".into(),
                msg_type: 15,
                timestamp: 1_794_571_926_938,
                content: String::new(),
                attaches: vec![
                    ParsedProtoAttach {
                        attach_type: Some("l.a.header.full".into()),
                        title: Some("⚡Siêu Ưu Đãi: Mua 1 Tặng 1".into()),
                        description: Some("Ưu đãi độc quyền zStyle".into()),
                        thumb: Some("https://cdn.zalo.me/zstyle_banner.jpg".into()),
                        href: Some("https://zalo.me/zstyle/promo".into()),
                        ..Default::default()
                    },
                    ParsedProtoAttach {
                        attach_type: Some("l.a.child.full".into()),
                        title: Some("Gói chủ đề mới".into()),
                        description: Some("Áp dụng hôm nay".into()),
                        thumb: Some("https://cdn.zalo.me/zstyle_item1.jpg".into()),
                        href: Some("https://zalo.me/zstyle/theme".into()),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            "6091808854554923872",
            "me_99",
            "Tôi",
            "zStyle – Phong cách Zalo",
        );
        assert_eq!(oa_list.msg_type, "chat.list.action");
        assert!(oa_list.raw_json.contains("oa_card"));
        assert!(oa_list.raw_json.contains("Gói chủ đề mới"));
        assert!(oa_list
            .raw_json
            .contains("https://cdn.zalo.me/zstyle_banner.jpg"));

        let webcontent = decode_sync_v2_proto_message(
            ParsedProtoMsg {
                sender_id: "5128600805588494022".into(),
                global_id: "wc1".into(),
                msg_type: 53,
                timestamp: 1_795_306_210_316,
                content: "Chúc một ngày tốt lành, thời tiết TP. Hà Nội hôm nay 22/11: Nhiều mây.".into(),
                attaches: vec![ParsedProtoAttach {
                    thumb: Some("https://cdn.zalo.me/weather_banner.jpg".into()),
                    title: Some("TP. Hà Nội 19° - 25°".into()),
                    params: Some(r#"{"zinstant_msg":{"elements":[{"type":"article","title":"Tin ngày 22/11","thumb":"https://cdn.zalo.me/news1.jpg","href":"https://zalo.me/news1"}],"actions":[{"label":"LỊCH ÂM","href":"https://zalo.me/licham"}]}}"#.into()),
                    ..Default::default()
                }],
                ..Default::default()
            },
            "5128600805588494022",
            "me_99",
            "Tôi",
            "Thời Tiết",
        );
        assert_eq!(webcontent.msg_type, "chat.webcontent.v2");
        assert!(webcontent.raw_json.contains("oa_card"));
        assert!(webcontent
            .raw_json
            .contains("https://cdn.zalo.me/weather_banner.jpg"));
        assert!(webcontent.raw_json.contains("Tin ngày 22/11"));
        assert!(webcontent.raw_json.contains("LỊCH ÂM"));
    }

    #[test]
    fn sync_v2_out_of_order_last_batch_completes_when_inflight_drains() {
        reset_sync_v2_imported_count();
        assert!(!is_sync_v2_last_seen());
        assert_eq!(sync_v2_inflight_count(), 0);

        let batch_a = SyncV2InflightGuard::enter();
        let batch_b = SyncV2InflightGuard::enter();
        assert_eq!(sync_v2_inflight_count(), 2);

        mark_sync_v2_last_seen();
        drop(batch_a);
        assert!(is_sync_v2_last_seen());
        assert_eq!(sync_v2_inflight_count(), 1);

        drop(batch_b);
        assert!(is_sync_v2_last_seen());
        assert_eq!(sync_v2_inflight_count(), 0);

        reset_sync_v2_imported_count();
        assert!(!is_sync_v2_last_seen());
        assert_eq!(sync_v2_inflight_count(), 0);
    }
}

#[cfg(test)]
use super::*;

#[cfg(test)]
mod tests {
    use super::{is_newer_semver, phone_sync_completion_message};

    #[test]
    fn file_uri_percent_encodes_spaces_unicode_and_quotes() {
        assert_eq!(
            super::file_uri("/home/u/Tải về/a b'c.jpg"),
            "file:///home/u/T%E1%BA%A3i%20v%E1%BB%81/a%20b%27c.jpg"
        );
    }

    fn unread_fixture(seen: Option<&str>, ids: &[(&str, bool)]) -> crate::chat::Thread {
        let mut thread = crate::chat::Thread {
            presentation: Default::default(),
            unread: Default::default(),
            id: "thread-1".into(),
            name: "Thread 1".into(),
            preview: String::new(),
            time: String::new(),
            avatar: None,
            is_group: false,
            messages: Vec::new(),
            vanish: None,
        };
        thread.unread.last_seen_id = seen.map(str::to_string);
        for (id, outgoing) in ids {
            thread.messages.push(crate::chat::ChatMessage {
                id: (*id).to_string(),
                is_outgoing: *outgoing,
                ..Default::default()
            });
        }
        thread
    }

    #[test]
    fn unread_rebuild_counts_incoming_messages_after_read_point() {
        let thread = unread_fixture(
            Some("100"),
            &[("99", false), ("101", false), ("102", true), ("103", false)],
        );
        let counts = super::unread_counts_from_read_points(&[thread]);
        assert_eq!(counts.get("thread-1"), Some(&2));
    }

    #[test]
    fn unread_rebuild_skips_threads_without_read_point() {
        let thread = unread_fixture(None, &[("101", false)]);
        assert!(super::unread_counts_from_read_points(&[thread]).is_empty());
    }

    #[test]
    fn collect_fresh_incoming_unread_filters_read_backfill_and_non_numeric() {
        let mut old_ids = std::collections::HashSet::new();
        old_ids.insert("199".to_string());
        let msgs = vec![
            crate::chat::ChatMessage {
                id: "190".into(),
                is_outgoing: false,
                ts: 900,
                ..Default::default()
            },
            crate::chat::ChatMessage {
                id: "199".into(),
                is_outgoing: false,
                ts: 1000,
                ..Default::default()
            },
            crate::chat::ChatMessage {
                id: "200".into(),
                is_outgoing: false,
                ts: 1000,
                ..Default::default()
            },
            crate::chat::ChatMessage {
                id: "msg_1050".into(),
                is_outgoing: false,
                ts: 1050,
                ..Default::default()
            },
            crate::chat::ChatMessage {
                id: "205".into(),
                is_outgoing: false,
                ts: 950, // backfilled older ts than old_max_ts=1000
                ..Default::default()
            },
            crate::chat::ChatMessage {
                id: "210".into(),
                is_outgoing: true,
                ts: 1100,
                ..Default::default()
            },
            crate::chat::ChatMessage {
                id: "215".into(),
                is_outgoing: false,
                ts: 1150,
                ..Default::default()
            },
        ];
        let fresh = super::collect_fresh_incoming_unread(&msgs, "200", &old_ids, 1000);
        let ids: Vec<&str> = fresh.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["215"]);

        let mut thread = unread_fixture(Some("200"), &[("199", false), ("215", false)]);
        thread.messages.push(crate::chat::ChatMessage {
            id: "out_1234".into(),
            is_outgoing: true,
            ..Default::default()
        });
        assert_eq!(
            super::advance_thread_read_point(&mut thread).as_deref(),
            Some("215")
        );
    }

    fn video_frame(color: eframe::egui::Color32) -> eframe::egui::ColorImage {
        eframe::egui::ColorImage::new([1, 1], color)
    }

    #[test]
    /// Exercise a stalled GUI across all supported streams and verify that draining
    /// the mailbox allows the next frame to schedule a new wake.
    ///
    /// # Panics
    /// Panics if the stream limit, frame coalescing or wake behavior regresses.
    fn video_mailbox_keeps_only_latest_frame_per_bounded_stream_when_ui_stalls() {
        let (tx, rx) = std::sync::mpsc::channel();
        let sender = super::GuiTx::new(tx, eframe::egui::Context::default());
        let generation = sender.begin_video_generation();
        let keys = [
            "call_local_video",
            "call_remote_video",
            "call_remote_video_1",
            "call_remote_video_2",
            "call_remote_video_3",
            "call_remote_video_4",
            "call_remote_video_5",
        ];
        for value in 0..=255 {
            for key in keys {
                assert!(sender.send_video_frame(
                    generation,
                    key,
                    video_frame(eframe::egui::Color32::from_gray(value))
                ));
            }
        }
        assert!(!sender.send_video_frame(
            generation,
            "call_remote_video_6",
            video_frame(eframe::egui::Color32::BLACK)
        ));
        let super::GuiEvent::VideoFramesReady(mailbox) = rx.try_recv().unwrap() else {
            panic!("expected video wake");
        };
        assert!(rx.try_recv().is_err());
        let (clear, frames, _) = mailbox.take();
        assert!(clear);
        assert_eq!(frames.len(), 7);
        assert!(frames
            .values()
            .all(|image| image.pixels == [eframe::egui::Color32::WHITE]));
        assert!(sender.send_video_frame(
            generation,
            keys[0],
            video_frame(eframe::egui::Color32::BLACK)
        ));
        assert!(matches!(
            rx.try_recv(),
            Ok(super::GuiEvent::VideoFramesReady(_))
        ));
    }

    #[test]
    fn video_mailbox_rejects_old_call_frames_and_late_stop_when_new_call_starts() {
        let (tx, rx) = std::sync::mpsc::channel();
        let sender = super::GuiTx::new(tx, eframe::egui::Context::default());
        let old = sender.begin_video_generation();
        assert!(sender.send_video_frame(
            old,
            "call_local_video",
            video_frame(eframe::egui::Color32::BLACK)
        ));
        let current = sender.begin_video_generation();
        sender.end_video_generation(old);
        assert!(!sender.send_video_frame(
            old,
            "call_local_video",
            video_frame(eframe::egui::Color32::BLACK)
        ));
        assert!(sender.send_video_frame(
            current,
            "call_local_video",
            video_frame(eframe::egui::Color32::WHITE)
        ));
        let super::GuiEvent::VideoFramesReady(mailbox) = rx.try_recv().unwrap() else {
            panic!("expected video wake");
        };
        assert_eq!(
            mailbox.take().1["call_local_video"].pixels,
            [eframe::egui::Color32::WHITE]
        );
        sender.end_video_generation(current);
        assert!(!sender.send_video_frame(
            current,
            "call_local_video",
            video_frame(eframe::egui::Color32::BLACK)
        ));
        let super::GuiEvent::VideoFramesReady(mailbox) = rx.try_recv().unwrap() else {
            panic!("expected clear wake");
        };
        let (clear, frames, _) = mailbox.take();
        assert!(clear);
        assert!(frames.is_empty());
    }

    #[test]
    fn video_mailbox_rejects_previous_account_and_reuses_pending_wake_after_switch() {
        let (tx, rx) = std::sync::mpsc::channel();
        let root = super::GuiTx::new(tx, eframe::egui::Context::default());
        let old_sender = root.scoped();
        let old_generation = old_sender.begin_video_generation();
        assert!(old_sender.send_video_frame(
            old_generation,
            "call_remote_video",
            video_frame(eframe::egui::Color32::BLACK)
        ));
        let current_sender = root.advance_account();
        assert_eq!(old_sender.begin_video_generation(), 0);
        let current_generation = current_sender.begin_video_generation();
        old_sender.end_video_generation(current_generation);
        assert!(!old_sender.send_video_frame(
            current_generation,
            "call_remote_video",
            video_frame(eframe::egui::Color32::BLACK)
        ));
        assert!(current_sender.send_video_frame(
            current_generation,
            "call_remote_video",
            video_frame(eframe::egui::Color32::WHITE)
        ));
        let super::GuiEvent::VideoFramesReady(mailbox) = rx.try_recv().unwrap() else {
            panic!("expected video wake");
        };
        assert!(rx.try_recv().is_err());
        assert_eq!(
            mailbox.take().1["call_remote_video"].pixels,
            [eframe::egui::Color32::WHITE]
        );
    }

    #[test]
    /// Verify that repeated removal of one peer replaces that peer's pending frame
    /// with a single texture removal, while an earlier call's request is discarded.
    ///
    /// # Panics
    /// Panics if stale removal is accepted or the GUI receives an unexpected mailbox update.
    fn video_mailbox_coalesces_peer_removal_and_rejects_old_call_removal() {
        let (tx, rx) = std::sync::mpsc::channel();
        let sender = super::GuiTx::new(tx, eframe::egui::Context::default());
        let old = sender.begin_video_generation();
        let current = sender.begin_video_generation();
        assert!(!sender.clear_video_frame(old, "call_remote_video"));
        assert!(sender.send_video_frame(
            current,
            "call_remote_video",
            video_frame(eframe::egui::Color32::WHITE)
        ));
        for _ in 0..1000 {
            assert!(sender.clear_video_frame(current, "call_remote_video"));
        }
        let super::GuiEvent::VideoFramesReady(mailbox) = rx.try_recv().unwrap() else {
            panic!("expected video wake");
        };
        assert!(rx.try_recv().is_err());
        let (_, frames, removed) = mailbox.take();
        assert!(frames.is_empty());
        assert_eq!(
            removed,
            std::collections::HashSet::from(["call_remote_video".to_owned()])
        );
        assert!(sender.clear_video_frame(current, "call_remote_video"));
        assert!(sender.send_video_frame(
            current,
            "call_remote_video",
            video_frame(eframe::egui::Color32::WHITE)
        ));
        let super::GuiEvent::VideoFramesReady(mailbox) = rx.try_recv().unwrap() else {
            panic!("expected video wake");
        };
        let (_, frames, removed) = mailbox.take();
        assert_eq!(frames.len(), 1);
        assert!(removed.is_empty());
    }

    #[test]
    fn account_generation_rejects_queued_and_late_completions() {
        let (tx, rx) = std::sync::mpsc::channel();
        let root = super::GuiTx::new(tx, eframe::egui::Context::default());
        let old = root.scoped();
        assert!(old
            .send(super::GuiEvent::ThreadsUpdated(Vec::new()))
            .is_ok());
        let current = root.advance_account();
        assert!(!old.is_current());
        assert!(current.is_current());
        assert!(old
            .send(super::GuiEvent::StatusUpdate("old account".into()))
            .is_ok());
        assert!(rx.recv().unwrap().for_current_account().is_none());
        assert!(rx.recv().unwrap().for_current_account().is_none());
        assert!(current
            .send(super::GuiEvent::ThreadsUpdated(Vec::new()))
            .is_ok());
        assert!(matches!(
            rx.recv().unwrap().for_current_account(),
            Some(super::GuiEvent::ThreadsUpdated(_))
        ));
    }

    #[test]
    fn sent_message_reconciles_when_server_push_arrives_first() {
        let mut thread = crate::chat::Thread::default();
        let server = crate::chat::ChatMessage {
            id: "server-a".into(),
            client_message_id: "client-a".into(),
            text: "Server push".into(),
            is_outgoing: true,
            delivery: crate::message_model::DeliveryState::Delivered,
            ..Default::default()
        };
        super::merge_sent_message(&mut thread, server.clone());
        for local_id in ["out_client-a", "server-a"] {
            super::merge_sent_message(
                &mut thread,
                crate::chat::ChatMessage {
                    id: local_id.into(),
                    client_message_id: "client-a".into(),
                    text: "Local echo".into(),
                    is_outgoing: true,
                    ..Default::default()
                },
            );
            assert_eq!(thread.messages.len(), 1);
            assert_eq!(thread.messages[0].id, "server-a");
            assert_eq!(thread.messages[0].delivery, server.delivery);
        }
    }

    #[test]
    fn delayed_local_ack_preserves_server_chronology() {
        let mut thread = crate::chat::Thread::default();
        for (id, client, ts) in [
            ("server-a", "client-a", 1000),
            ("server-b", "client-b", 2000),
        ] {
            thread.messages.push(crate::chat::ChatMessage {
                id: id.into(),
                client_message_id: client.into(),
                ts,
                time: ts.to_string(),
                is_outgoing: true,
                ..Default::default()
            });
        }
        for ack_id in ["out_client-a", "server-a"] {
            super::merge_sent_message(
                &mut thread,
                crate::chat::ChatMessage {
                    id: ack_id.into(),
                    client_message_id: "client-a".into(),
                    ts: 3000,
                    time: "3000".into(),
                    is_outgoing: true,
                    ..Default::default()
                },
            );
            let chronology: Vec<_> = thread
                .messages
                .iter()
                .map(|message| (message.id.as_str(), message.ts, message.time.as_str()))
                .collect();
            assert_eq!(
                chronology,
                [("server-a", 1000, "1000"), ("server-b", 2000, "2000")]
            );
        }
    }

    #[test]
    fn semver_comparison_handles_v_prefix_and_prerelease() {
        assert!(is_newer_semver("v0.0.2", "0.0.1"));
        assert!(is_newer_semver("0.1.0", "0.0.9"));
        assert!(is_newer_semver("V1.0.0-beta.1", "0.9.9"));
        assert!(!is_newer_semver("v0.0.1", "0.0.1"));
        assert!(!is_newer_semver("0.0.1", "0.0.2"));
    }

    #[test]
    fn phone_sync_completion_does_not_claim_phone_messages_were_imported() {
        let none = phone_sync_completion_message(0, 0, false, None, None, &[]);
        assert!(none.contains("Lịch sử điện thoại chưa được tải vào ứng dụng"));
        assert!(none.contains("0 tin mới từ Cloud/Nhóm"));

        let cloud = phone_sync_completion_message(12, 3, false, None, None, &[]);
        assert!(cloud.contains("12 tin mới từ Cloud/Nhóm (3 hội thoại)"));
        assert!(cloud.contains("Lịch sử điện thoại chưa được tải vào ứng dụng"));

        let failed = phone_sync_completion_message(0, 0, false, Some("network"), None, &[]);
        assert!(failed.contains("Đồng bộ thất bại: network"));
    }

    #[test]
    fn phone_sync_completion_keeps_phone_step_error_visible() {
        let msg = phone_sync_completion_message(
            5,
            2,
            false,
            None,
            Some("Không tìm thấy Zalo PC trên máy này"),
            &[],
        );
        assert!(msg.contains("5 tin mới từ Cloud/Nhóm (2 hội thoại)"));
        assert!(
            msg.contains("Không đồng bộ được từ điện thoại: Không tìm thấy Zalo PC trên máy này")
        );
        assert!(!msg.contains("Lịch sử điện thoại chưa được tải"));
    }

    #[test]
    fn phone_sync_completion_marks_partial_fetch_failures() {
        let warnings = vec!["Tải lịch sử Cloud/Nhóm: lỗi kết nối đến Zalo".into()];
        let msg = phone_sync_completion_message(2, 1, false, None, None, &warnings);

        assert!(msg.contains("Đồng bộ chưa đầy đủ"));
        assert!(msg.contains("1 lỗi tải dữ liệu"));
        assert!(msg.contains("lỗi kết nối đến Zalo"));
        assert!(!msg.contains("Đã hoàn tất"));
    }

    #[test]
    fn test_app_settings_font_and_color_defaults_and_serde() {
        let default_settings = super::AppSettings::default();
        assert_eq!(default_settings.font_family, "default");
        assert_eq!(default_settings.font_scale, 1.0);
        assert!(default_settings.animations_enabled);
        assert_eq!(default_settings.animation_speed, 1.0);
        assert_eq!(default_settings.custom_primary_color, None);
        assert_eq!(default_settings.custom_accent_color, None);
        assert_eq!(default_settings.custom_bubble_out_bg, None);
        assert_eq!(default_settings.custom_bubble_in_bg, None);

        let mut custom = default_settings.clone();
        custom.font_family = "segoe_ui".into();
        custom.font_scale = 1.15;
        custom.animations_enabled = false;
        custom.animation_speed = 1.5;
        custom.custom_primary_color = Some("#0068FF".into());
        custom.custom_accent_color = Some("#059669".into());
        custom.custom_bubble_out_bg = Some("#25374D".into());
        custom.custom_bubble_in_bg = Some("#323842".into());

        let json = serde_json::to_string(&custom).expect("serialize settings");
        let loaded: super::AppSettings = serde_json::from_str(&json).expect("deserialize settings");
        assert_eq!(loaded.font_family, "segoe_ui");
        assert_eq!(loaded.font_scale, 1.15);
        assert!(!loaded.animations_enabled);
        assert_eq!(loaded.animation_speed, 1.5);
        assert_eq!(loaded.custom_primary_color.as_deref(), Some("#0068FF"));
        assert_eq!(loaded.custom_accent_color.as_deref(), Some("#059669"));
        assert_eq!(loaded.custom_bubble_out_bg.as_deref(), Some("#25374D"));
        assert_eq!(loaded.custom_bubble_in_bg.as_deref(), Some("#323842"));
    }

    #[test]
    fn compute_resized_rect_handles_edges_and_clamps_minimums() {
        let base = super::WinRect {
            left: 100,
            top: 100,
            right: 1100,
            bottom: 800,
        };
        assert_eq!(base.width(), 1000);
        assert_eq!(base.height(), 700);

        let expanded = super::compute_resized_rect(
            base,
            eframe::egui::ResizeDirection::NorthWest,
            -40,
            -20,
            480,
            360,
        );
        assert_eq!(
            expanded,
            super::WinRect {
                left: 60,
                top: 80,
                right: 1100,
                bottom: 800,
            }
        );

        let clamped_nw = super::compute_resized_rect(
            base,
            eframe::egui::ResizeDirection::NorthWest,
            900,
            600,
            480,
            360,
        );
        assert_eq!(clamped_nw.width(), 480);
        assert_eq!(clamped_nw.height(), 360);
        assert_eq!(clamped_nw.right, 1100);
        assert_eq!(clamped_nw.bottom, 800);

        let clamped_se = super::compute_resized_rect(
            base,
            eframe::egui::ResizeDirection::SouthEast,
            -900,
            -600,
            480,
            360,
        );
        assert_eq!(clamped_se.width(), 480);
        assert_eq!(clamped_se.height(), 360);
        assert_eq!(clamped_se.left, 100);
        assert_eq!(clamped_se.top, 100);
    }

    #[test]
    fn sticker_fetch_retry_respects_cooldown_and_max_attempts() {
        let mut failures = std::collections::HashMap::new();
        let t0 = std::time::Instant::now();
        assert!(super::can_attempt_sticker_fetch(&failures, "stk_1", t0));

        // 1st failure -> blocked during 30s cooldown, allowed after 30s.
        super::record_sticker_fetch_failure(&mut failures, "stk_1", t0);
        assert!(!super::can_attempt_sticker_fetch(
            &failures,
            "stk_1",
            t0 + std::time::Duration::from_secs(10)
        ));
        let t1 = t0 + std::time::Duration::from_secs(30);
        assert!(super::can_attempt_sticker_fetch(&failures, "stk_1", t1));

        // 2nd failure -> allowed once more after cooldown.
        super::record_sticker_fetch_failure(&mut failures, "stk_1", t1);
        let t2 = t1 + std::time::Duration::from_secs(30);
        assert!(super::can_attempt_sticker_fetch(&failures, "stk_1", t2));

        // 3rd failure reaches MAX_STICKER_FETCH_ATTEMPTS -> permanently stops auto-retry.
        super::record_sticker_fetch_failure(&mut failures, "stk_1", t2);
        assert!(!super::can_attempt_sticker_fetch(
            &failures,
            "stk_1",
            t2 + std::time::Duration::from_secs(3600)
        ));
    }

    #[test]
    fn truncate_chars_vietnamese_utf8_safety() {
        let s = "Nguyễn Thị Hồng Nhung — Tiếng Việt có dấu";
        let cut = super::truncate_chars(s, 16);
        assert_eq!(cut.chars().count(), 17);
        assert!(cut.ends_with('…'));
        assert!(cut.starts_with("Nguyễn Thị Hồng"));
        assert_eq!(super::truncate_chars("Ngắn", 16).as_ref(), "Ngắn");
    }

    #[test]
    fn app_settings_animations_serde_defaults_and_clamping() {
        let legacy: super::AppSettings = serde_json::from_str("{}").unwrap();
        assert!(legacy.animations_enabled);
        assert!((legacy.animation_speed - 1.0).abs() < f32::EPSILON);
        assert!((legacy.normalized_animation_speed() - 1.0).abs() < f32::EPSILON);

        let mut custom = super::AppSettings {
            animations_enabled: false,
            animation_speed: 3.5,
            ..Default::default()
        };
        assert!((custom.normalized_animation_speed() - 2.0).abs() < f32::EPSILON);
        custom.animation_speed = 0.1;
        assert!((custom.normalized_animation_speed() - 0.5).abs() < f32::EPSILON);

        let roundtrip: super::AppSettings =
            serde_json::from_str(&serde_json::to_string(&custom).unwrap()).unwrap();
        assert!(!roundtrip.animations_enabled);
        assert!((roundtrip.animation_speed - 0.1).abs() < 1e-4);
        assert!((legacy.normalized_scroll_speed() - 2.2).abs() < f32::EPSILON);

        let mut fast_scroll = super::AppSettings {
            scroll_speed: 9.0,
            ..Default::default()
        };
        assert!((fast_scroll.normalized_scroll_speed() - 4.0).abs() < f32::EPSILON);
        fast_scroll.scroll_speed = -1.0;
        assert!((fast_scroll.normalized_scroll_speed() - 2.2).abs() < f32::EPSILON);
    }
    #[test]
    fn cached_history_is_preserved_only_for_its_authenticated_owner() {
        assert!(super::same_history_owner("account-a", "account-a"));
        assert!(!super::same_history_owner("account-a", "account-b"));
        assert!(!super::same_history_owner("", "account-b"));
        assert!(!super::same_history_owner("", ""));
    }

    fn video_frame(color: eframe::egui::Color32) -> eframe::egui::ColorImage {
        eframe::egui::ColorImage::new([1, 1], color)
    }

    #[test]
    fn wiping_history_rejects_old_work_without_interrupting_call_frames() {
        let (tx, rx) = std::sync::mpsc::channel();
        let root = super::GuiTx::new(tx, eframe::egui::Context::default());
        let old = root.scoped();
        let call = old.for_call();
        let video = call.begin_video_generation();
        // Drain the initial video wake before testing the queued history completion.
        rx.try_recv().unwrap();
        old.send(super::GuiEvent::ThreadsUpdated(Vec::new()))
            .unwrap();
        let current = root.advance_work();
        assert!(!old.is_current());
        assert!(call.is_current());
        assert!(rx.recv().unwrap().for_current_account().is_none());
        old.send(super::GuiEvent::ThreadsUpdated(Vec::new()))
            .unwrap();
        assert!(rx.recv().unwrap().for_current_account().is_none());
        current.send(super::GuiEvent::LocalDataWiped).unwrap();
        assert!(matches!(
            rx.recv().unwrap().for_current_account(),
            Some(super::GuiEvent::LocalDataWiped)
        ));
        assert!(call.send_video_frame(
            video,
            "call_remote_video",
            video_frame(eframe::egui::Color32::WHITE)
        ));
        root.advance_account();
        assert!(!call.is_current());
    }


}

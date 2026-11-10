#[cfg(test)]
use super::*;

#[cfg(test)]
mod quote_navigation_tests {
    use super::*;

    #[test]
    fn reaction_bar_handles_narrow_and_empty_chat_panes() {
        for width in [0.0, 180.0, 251.0, 252.0, 600.0] {
            for outgoing in [false, true] {
                let ctx = egui::Context::default();
                let _ = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.set_clip_rect(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 300.0)));
                        let _ = render_hover_reaction_bar(
                            ui,
                            Rect::from_min_size(Pos2::new(10.0, 50.0), Vec2::new(120.0, 40.0)),
                            &ChatMessage::default(),
                            0,
                            outgoing,
                            &ThemePalette::light(),
                            &HashMap::new(),
                        );
                    });
                });
            }
        }
    }

    #[test]
    fn quote_navigation_bubble_propagates_action_for_both_directions() {
        for is_outgoing in [false, true] {
            let ctx = egui::Context::default();
            let msg = ChatMessage {
                id: "reply-1".into(),
                text: "Reply body".into(),
                sender: "Sender".into(),
                reply_to_id: Some("original-1".into()),
                reply_to_text: Some("Original text".into()),
                is_outgoing,
                ..Default::default()
            };
            let mut position = egui::pos2(30.0, 30.0);
            let mut action = None;
            for frame in 0..4 {
                let mut events = vec![egui::Event::PointerMoved(position)];
                if frame >= 2 {
                    events.push(egui::Event::PointerButton {
                        pos: position,
                        button: egui::PointerButton::Primary,
                        pressed: frame == 2,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            Vec2::new(600.0, 400.0),
                        )),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            action = render_chat_bubble(
                                ui,
                                &msg,
                                false,
                                false,
                                false,
                                false,
                                "Thread",
                                None,
                                &ThemePalette::light(),
                                &HashMap::new(),
                                &mut HashSet::new(),
                                &HashMap::new(),
                                &HashMap::new(),
                                0,
                                &[],
                                None,
                                false,
                                None,
                                false,
                                None,
                                MdOptions::default(),
                            );
                        });
                    },
                );
                if frame == 0 {
                    position = output
                        .shapes
                        .iter()
                        .find_map(|shape| match &shape.shape {
                            egui::Shape::Text(text) if text.galley.job.text == "Original text" => {
                                Some(text.pos + Vec2::new(4.0, 4.0))
                            }
                            _ => None,
                        })
                        .expect("Quote must be rendered in the bubble");
                }
            }
            assert!(
                matches!(action, Some(BubbleAction::JumpToQuoted(ref reference)) if reference == "original-1"),
                "is_outgoing={is_outgoing} position={position:?} got_reply={} got_fwd={}",
                matches!(action, Some(BubbleAction::Reply)),
                matches!(action, Some(BubbleAction::Forward)),
            );
        }
    }

    #[test]
    fn quote_navigation_emits_exact_reference_when_clicked() {
        let ctx = egui::Context::default();
        let msg = ChatMessage {
            reply_to_id: Some("00123".into()),
            reply_to_text: Some("Original text".into()),
            ..Default::default()
        };
        let mut action = None;
        for pressed in [None, Some(true), Some(false)] {
            let mut events = vec![egui::Event::PointerMoved(egui::pos2(30.0, 30.0))];
            if let Some(pressed) = pressed {
                events.push(egui::Event::PointerButton {
                    pos: egui::pos2(30.0, 30.0),
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        action = render_quote_block_with_media(
                            ui,
                            &msg,
                            &ThemePalette::light(),
                            false,
                            300.0,
                            &[],
                            None,
                            None,
                            None,
                        );
                    });
                },
            );
        }
        assert!(
            matches!(action, Some(BubbleAction::JumpToQuoted(reference)) if reference == "00123")
        );
    }

    #[test]
    fn quote_navigation_advertises_click_when_reference_exists() {
        let ctx = egui::Context::default();
        let msg = ChatMessage {
            reply_to_id: Some("original-1".into()),
            reply_to_text: Some("Original text".into()),
            ..Default::default()
        };
        for _ in 0..2 {
            let output = ctx.run(
                egui::RawInput {
                    events: vec![egui::Event::PointerMoved(egui::pos2(30.0, 30.0))],
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        render_quote_block_with_media(
                            ui,
                            &msg,
                            &ThemePalette::light(),
                            false,
                            300.0,
                            &[],
                            None,
                            None,
                            None,
                        );
                    });
                },
            );
            if output.platform_output.cursor_icon == egui::CursorIcon::PointingHand {
                return;
            }
        }
        panic!("Quote with an exact reference must advertise a clickable target");
    }

    #[test]
    fn bubble_context_menu_opens_on_secondary_click_and_emits_reply_action() {
        let ctx = egui::Context::default();
        let msg = ChatMessage {
            id: "msg-ctx-test".into(),
            text: "Hello right click test".into(),
            sender: "Tester".into(),
            is_outgoing: false,
            ts: 123456789,
            ..Default::default()
        };

        let bubble_rect = Rect::from_min_size(Pos2::new(50.0, 50.0), Vec2::new(120.0, 40.0));
        let click_pos = Pos2::new(60.0, 60.0);
        let screen = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0)));

        // Frame 1: Pointer moved to bubble
        let _ = ctx.run(
            egui::RawInput {
                events: vec![egui::Event::PointerMoved(click_pos)],
                screen_rect: screen,
                time: Some(1.0),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let bubble_resp =
                        ui.interact(bubble_rect, Id::new("dummy_bubble"), Sense::hover());
                    let _ = bubble_context_menu(
                        ui,
                        &bubble_resp,
                        &msg,
                        0,
                        &ThemePalette::light(),
                        &HashMap::new(),
                        false,
                        "Tester",
                        false,
                    );
                });
            },
        );

        // Frame 2: Secondary button pressed
        let _ = ctx.run(
            egui::RawInput {
                events: vec![egui::Event::PointerButton {
                    pos: click_pos,
                    button: egui::PointerButton::Secondary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                }],
                screen_rect: screen,
                time: Some(1.05),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let bubble_resp =
                        ui.interact(bubble_rect, Id::new("dummy_bubble"), Sense::hover());
                    let _ = bubble_context_menu(
                        ui,
                        &bubble_resp,
                        &msg,
                        0,
                        &ThemePalette::light(),
                        &HashMap::new(),
                        false,
                        "Tester",
                        false,
                    );
                });
            },
        );

        // Frame 3: Secondary button released -> Context menu is created in ctx.data
        let _ = ctx.run(
            egui::RawInput {
                events: vec![egui::Event::PointerButton {
                    pos: click_pos,
                    button: egui::PointerButton::Secondary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                screen_rect: screen,
                time: Some(1.1),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let bubble_resp =
                        ui.interact(bubble_rect, Id::new("dummy_bubble"), Sense::hover());
                    let _ = bubble_context_menu(
                        ui,
                        &bubble_resp,
                        &msg,
                        0,
                        &ThemePalette::light(),
                        &HashMap::new(),
                        false,
                        "Tester",
                        false,
                    );
                });
            },
        );

        // Frame 4: Next frame where Area shapes are painted
        let output = ctx.run(
            egui::RawInput {
                screen_rect: screen,
                time: Some(1.15),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let bubble_resp =
                        ui.interact(bubble_rect, Id::new("dummy_bubble"), Sense::hover());
                    let _ = bubble_context_menu(
                        ui,
                        &bubble_resp,
                        &msg,
                        0,
                        &ThemePalette::light(),
                        &HashMap::new(),
                        false,
                        "Tester",
                        false,
                    );
                });
            },
        );

        // Find "Trả lời" menu item position from output shapes
        let mut reply_pos = None;
        for shape in &output.shapes {
            if let egui::Shape::Text(text) = &shape.shape {
                if text.galley.job.text.contains("Trả lời") {
                    reply_pos = Some(text.pos + Vec2::new(10.0, 5.0));
                    break;
                }
            }
        }
        let reply_pos = reply_pos.expect("Context menu should be open with 'Trả lời' text");

        // Frame 5: Move mouse to "Trả lời" and press Primary
        let _ = ctx.run(
            egui::RawInput {
                events: vec![
                    egui::Event::PointerMoved(reply_pos),
                    egui::Event::PointerButton {
                        pos: reply_pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                screen_rect: screen,
                time: Some(1.2),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let bubble_resp =
                        ui.interact(bubble_rect, Id::new("dummy_bubble"), Sense::hover());
                    let _ = bubble_context_menu(
                        ui,
                        &bubble_resp,
                        &msg,
                        0,
                        &ThemePalette::light(),
                        &HashMap::new(),
                        false,
                        "Tester",
                        false,
                    );
                });
            },
        );

        // Frame 6: Release Primary -> Reply action triggered!
        let mut action = None;
        let _ = ctx.run(
            egui::RawInput {
                events: vec![egui::Event::PointerButton {
                    pos: reply_pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                screen_rect: screen,
                time: Some(1.25),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let bubble_resp =
                        ui.interact(bubble_rect, Id::new("dummy_bubble"), Sense::hover());
                    action = bubble_context_menu(
                        ui,
                        &bubble_resp,
                        &msg,
                        0,
                        &ThemePalette::light(),
                        &HashMap::new(),
                        false,
                        "Tester",
                        false,
                    );
                });
            },
        );

        assert!(matches!(action, Some(BubbleAction::Reply)));
    }

    #[test]
    fn extract_photo_user_caption_filters_raw_image_filenames() {
        let raw_filename_msg = ChatMessage {
            text: "[Hình ảnh] msedge_uuRZ2mxGXV.png".into(),
            ..Default::default()
        };
        assert_eq!(extract_photo_user_caption(&raw_filename_msg), None);

        let clipboard_msg = ChatMessage {
            text: "[Hình ảnh] clipboard_1730932200000.png".into(),
            ..Default::default()
        };
        assert_eq!(extract_photo_user_caption(&clipboard_msg), None);

        let real_caption_msg = ChatMessage {
            text: "[Hình ảnh] Xem ảnh này nè".into(),
            ..Default::default()
        };
        assert_eq!(
            extract_photo_user_caption(&real_caption_msg),
            Some("Xem ảnh này nè")
        );
    }
}

#[cfg(test)]
mod album_grid_tests {
    use super::*;

    /// Photo message fixture, optionally in album `group` at the given index.
    fn album_photo(id: &str, group: Option<(&str, u32)>, outgoing: bool) -> ChatMessage {
        ChatMessage {
            id: id.into(),
            sender: if outgoing { "Tôi".into() } else { "An".into() },
            text: "[Hình ảnh]".into(),
            is_outgoing: outgoing,
            link_src: Some("Hình ảnh Zalo".into()),
            link_url: Some(format!("https://b-f17-zpcloud.zdn.vn/1/{id}.jpg")),
            media_group: group.map(|(g, i)| crate::chat::MediaGroupLayout::new(g, i, 3)),
            ..Default::default()
        }
    }

    #[test]
    fn album_tile_right_click_targets_that_photo() {
        let msgs = [
            album_photo("a", Some(("L1", 0)), true),
            album_photo("b", Some(("L1", 1)), true),
            album_photo("c", Some(("L1", 2)), true),
        ];
        let album: Vec<(usize, &ChatMessage)> =
            msgs.iter().enumerate().map(|(i, m)| (10 + i, m)).collect();
        let ctx = egui::Context::default();
        let mut second_tile = None;
        for frame in 0..4 {
            let mut events = Vec::new();
            if let Some(pos) = second_tile {
                events.push(egui::Event::PointerMoved(pos));
                if frame >= 2 {
                    events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Secondary,
                        pressed: frame == 2,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
            }
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(600.0, 400.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let origin = ui.cursor().min;
                        let _ = render_photo_album_grid(
                            ui,
                            &album,
                            "Bạn",
                            &ThemePalette::light(),
                            Color32::BLACK,
                            300.0,
                            &HashMap::new(),
                            &mut HashSet::new(),
                            &HashMap::new(),
                        );
                        // Three 98 pt tiles with 3 pt gaps; aim at the middle of the second.
                        second_tile = Some(origin + Vec2::new(98.0 + 3.0 + 49.0, 49.0));
                    });
                },
            );
        }
        let active: Option<(String, Pos2, usize)> =
            ctx.data(|d| d.get_temp(Id::new("active_bubble_context_menu")));
        let (key, _, idx) = active.expect("right-click opens a tile menu");
        assert_eq!(idx, 11);
        assert!(key.starts_with("b_"), "menu belongs to photo b, got {key}");
    }

    #[test]
    fn album_runs_group_consecutive_photos_of_one_layout() {
        let msgs = [
            album_photo("a", Some(("L1", 0)), true),
            album_photo("b", Some(("L1", 1)), true),
            album_photo("c", Some(("L1", 2)), true),
            album_photo("d", None, true),
            album_photo("e", Some(("L2", 0)), false),
            album_photo("f", Some(("L2", 1)), false),
        ];
        let refs: Vec<&ChatMessage> = msgs.iter().collect();
        assert_eq!(album_run_lengths(&refs), vec![3, 0, 0, 1, 2, 0]);
    }

    #[test]
    fn album_runs_need_two_members_and_same_side() {
        let msgs = [
            album_photo("a", Some(("L1", 0)), true),
            album_photo("b", Some(("L1", 1)), false),
            album_photo("c", Some(("L3", 0)), true),
        ];
        let refs: Vec<&ChatMessage> = msgs.iter().collect();
        assert_eq!(album_run_lengths(&refs), vec![1, 1, 1]);
        assert!(album_run_lengths(&[]).is_empty());
    }

    #[test]
    fn album_runs_skip_recalled_photos() {
        for marker in ["[Tin nhắn đã thu hồi]", "[Đã thu hồi] [Hình ảnh]"] {
            let mut recalled = album_photo("a", Some(("L1", 0)), true);
            recalled.text = marker.into();
            let msgs = [
                recalled,
                album_photo("b", Some(("L1", 1)), true),
                album_photo("c", Some(("L1", 2)), true),
            ];
            let refs: Vec<&ChatMessage> = msgs.iter().collect();
            // The recalled photo stands alone; the other two still form a grid.
            assert_eq!(album_run_lengths(&refs), vec![1, 2, 0], "marker {marker}");
        }
    }

    #[test]
    fn album_runs_group_consecutive_burst_photos_without_media_group() {
        let mut p1 = album_photo("b1", None, true);
        p1.ts = 1_794_737_677_727;
        let mut p2 = album_photo("b2", None, true);
        p2.ts = 1_794_737_677_845;
        let refs_pair: Vec<&ChatMessage> = [&p1, &p2].into_iter().collect();
        assert_eq!(album_run_lengths(&refs_pair), vec![2, 0]);

        let mut p_far = album_photo("b3", None, true);
        p_far.ts = p1.ts + 60_000;
        let refs_far: Vec<&ChatMessage> = [&p1, &p_far].into_iter().collect();
        assert_eq!(album_run_lengths(&refs_far), vec![1, 1]);

        let mut p_other = album_photo("b4", None, false);
        p_other.ts = p1.ts + 100;
        let refs_side: Vec<&ChatMessage> = [&p1, &p_other].into_iter().collect();
        assert_eq!(album_run_lengths(&refs_side), vec![1, 1]);

        let mut p_recalled = album_photo("b5", None, true);
        p_recalled.ts = p1.ts + 50;
        p_recalled.text = "[Tin nhắn đã thu hồi]".into();
        let mut p_after = album_photo("b6", None, true);
        p_after.ts = p1.ts + 120;
        let refs_recall: Vec<&ChatMessage> = [&p1, &p_recalled, &p_after].into_iter().collect();
        assert_eq!(album_run_lengths(&refs_recall), vec![1, 1, 1]);
    }

    #[test]
    fn album_runs_ignore_outgoing_sender_label_drift() {
        let mut p1 = album_photo("8491490488676", Some(("1794737677688", 0)), true);
        p1.sender = "Hoang".into();
        let mut p2 = album_photo("8491490497180", Some(("1794737677688", 1)), true);
        p2.sender = "Đỗ Thành".into();
        let refs: Vec<&ChatMessage> = [&p1, &p2].into_iter().collect();
        assert_eq!(album_run_lengths(&refs), vec![2, 0]);
    }

    #[test]
    fn album_grid_columns_and_cover_crop() {
        assert_eq!(album_columns(2), 2);
        assert_eq!(album_columns(3), 3);
        assert_eq!(album_columns(4), 2);
        assert_eq!(album_columns(7), 3);
        let wide = cover_uv(200.0, 100.0);
        assert!((wide.min.x - 0.25).abs() < 1e-6 && (wide.max.x - 0.75).abs() < 1e-6);
        assert_eq!((wide.min.y, wide.max.y), (0.0, 1.0));
        let tall = cover_uv(100.0, 400.0);
        assert!((tall.min.y - 0.375).abs() < 1e-6 && (tall.max.y - 0.625).abs() < 1e-6);
    }

    #[test]
    fn album_rendered_width_computes_exact_span() {
        // count = 2 with max_text_width = 500: grid_w = 360, cols = 2, tile = floor((360-3)/2) = 178
        // span = 178 * 2 + 3 = 359
        let w = album_rendered_width(2, 500.0);
        assert_eq!(w, 359.0);
        // count = 1 with max_text_width = 500: cols = 2, actual_cols = 1, span = 178
        let w1 = album_rendered_width(1, 500.0);
        assert_eq!(w1, 178.0);
        // count = 3 with max_text_width = 300: grid_w = 300, cols = 3, tile = floor((300-6)/3) = 98
        // span = 98 * 3 + 6 = 300
        let w3 = album_rendered_width(3, 300.0);
        assert_eq!(w3, 300.0);
    }
}

#[cfg(test)]
mod attachment_card_tests {
    use super::*;

    fn file_msg(text: &str, title: Option<&str>, url: &str) -> ChatMessage {
        ChatMessage {
            text: text.into(),
            link_url: Some(url.into()),
            link_title: title.map(str::to_string),
            link_src: Some("Tập tin Zalo".into()),
            ..Default::default()
        }
    }

    #[test]
    fn classifies_video_voice_and_office_docs() {
        let video = ChatMessage {
            text: "[Video] clip.mp4".into(),
            link_src: Some("Video Zalo".into()),
            ..Default::default()
        };
        assert_eq!(classify_attachment(&video), Some(AttachmentKind::Video));

        let voice = ChatMessage {
            text: "[Tin nhắn thoại]".into(),
            kind: crate::message_model::MessageKind::Voice,
            ..Default::default()
        };
        assert_eq!(classify_attachment(&voice), Some(AttachmentKind::Voice));

        let pdf = file_msg(
            "[Tập tin] Bao_cao.pdf",
            Some("Bao_cao.pdf"),
            "https://f16-zpc.zdn.vn/renewMedia?p=abc",
        );
        assert_eq!(classify_attachment(&pdf), Some(AttachmentKind::Pdf));

        let docx = file_msg(
            "[Tập tin] De_cuong.docx",
            Some("De_cuong.docx"),
            "https://f16-zpc.zdn.vn/renewMedia?p=def",
        );
        assert_eq!(classify_attachment(&docx), Some(AttachmentKind::Word));

        let xlsx = file_msg(
            "[Tập tin] Bang.xlsx",
            Some("Bang.xlsx"),
            "https://f16-zpc.zdn.vn/renewMedia?p=ghi",
        );
        assert_eq!(classify_attachment(&xlsx), Some(AttachmentKind::Excel));

        let pptx = file_msg(
            "[Tập tin] Slide.pptx",
            Some("Slide.pptx"),
            "https://f16-zpc.zdn.vn/renewMedia?p=jkl",
        );
        assert_eq!(classify_attachment(&pptx), Some(AttachmentKind::PowerPoint));
    }

    #[test]
    fn classifies_audio_from_filename_when_url_is_opaque() {
        let audio = file_msg(
            "[Tập tin] opaque-token.mp3",
            Some("opaque-token.mp3"),
            "https://files.example/download/opaque-token",
        );
        assert_eq!(classify_attachment(&audio), Some(AttachmentKind::Audio));
    }

    #[test]
    fn voice_duration_and_format_helpers() {
        assert_eq!(format_duration_mmss(Some(75)), "01:15");
        assert_eq!(format_duration_mmss(None), "--:--");
        let no_dur = ChatMessage {
            text: "[Tin nhắn thoại]".into(),
            ..Default::default()
        };
        assert_eq!(voice_duration_secs(&no_dur), None);
        let with_dur = ChatMessage {
            text: "[Tin nhắn thoại]".into(),
            history_source: Some(serde_json::json!({"duration": 12})),
            ..Default::default()
        };
        assert_eq!(voice_duration_secs(&with_dur), Some(12));
    }

    #[test]
    fn video_thumb_key_is_stable_and_namespaced() {
        let url = "https://example.com/video.mp4";
        let k1 = video_thumb_key(url);
        assert!(k1.starts_with("vid_"));
        assert_eq!(k1, video_thumb_key(url));
        assert_ne!(k1, format!("thumb_{}", crate::crypto::md5_hex(url)));
    }

    #[test]
    fn doc_labels_cover_office_kinds() {
        assert_eq!(attachment_kind_label(AttachmentKind::Pdf).1, "Tài liệu PDF");
        assert_eq!(
            attachment_kind_label(AttachmentKind::Word).1,
            "Tài liệu Word"
        );
        assert_eq!(
            attachment_kind_label(AttachmentKind::Excel).1,
            "Bảng tính Excel"
        );
        assert_eq!(
            attachment_kind_label(AttachmentKind::PowerPoint).1,
            "Bài thuyết trình"
        );
    }
}

#[cfg(test)]
mod md_block_tests {
    use super::*;

    #[test]
    fn splits_code_fence_with_lang() {
        let blocks = split_md_blocks("hello\n```rust\nlet x = 1;\nlet y = 2;\n```\nbye");
        assert_eq!(blocks.len(), 3);
        assert!(matches!(&blocks[0], MdBlock::Lines(l) if l == &vec!["hello".to_string()]));
        match &blocks[1] {
            MdBlock::Code { lang, body } => {
                assert_eq!(lang, "rust");
                assert!(body.contains("let x = 1;") && body.contains("let y = 2;"));
            }
            other => panic!("expected code, got {other:?}"),
        }
        assert!(matches!(&blocks[2], MdBlock::Lines(l) if l == &vec!["bye".to_string()]));
    }

    #[test]
    fn unterminated_fence_keeps_content_as_text() {
        let blocks = split_md_blocks("```py\nprint(1)");
        assert_eq!(blocks.len(), 1);
        match &blocks[0] {
            MdBlock::Lines(l) => assert!(l.iter().any(|s| s.contains("print(1)"))),
            other => panic!("expected lines fallback, got {other:?}"),
        }
    }

    #[test]
    fn parses_table_and_rejects_col_mismatch() {
        let good = "| a | b |\n| --- | --- |\n| 1 | 2 |\n| 3 | 4 |";
        match &split_md_blocks(good)[..] {
            [MdBlock::Table { headers, rows }] => {
                assert_eq!(headers, &vec!["a".to_string(), "b".to_string()]);
                assert_eq!(rows.len(), 2);
                assert_eq!(rows[0], vec!["1".to_string(), "2".to_string()]);
            }
            other => panic!("expected table, got {other:?}"),
        }
        let bad_sep = "| a | b |\n| xxx | yyy |\n| 1 | 2 |";
        assert!(matches!(&split_md_blocks(bad_sep)[..], [MdBlock::Lines(_)]));
        let mismatch = "| a | b |\n| --- | --- |\n| 1 | 2 |\n| 3 |";
        let blocks = split_md_blocks(mismatch);
        assert!(matches!(&blocks[0], MdBlock::Table { rows, .. } if rows.len() == 1));
        assert!(matches!(&blocks[1], MdBlock::Lines(_)));
    }

    #[test]
    fn parses_ordered_list_items() {
        assert_eq!(
            parse_ordered_item("1. mua sữa"),
            Some(("1".to_string(), 0, "mua sữa".to_string()))
        );
        assert_eq!(
            parse_ordered_item("  12. indent"),
            Some(("12".to_string(), 2, "indent".to_string()))
        );
        assert_eq!(parse_ordered_item("- bullet"), None);
        assert_eq!(parse_ordered_item("1.missing space"), None);
        assert_eq!(parse_ordered_item("1234. too long"), None);
    }

    #[test]
    fn parses_inline_mentions_italic_snake_case_and_multi_links() {
        let runs = parse_inline_md_runs("Chào @All và @An, mail a@b.com nhé!", false);
        assert!(runs.contains(&InlineMdRun::Mention("@All".into())));
        assert!(runs.contains(&InlineMdRun::Mention("@An".into())));
        assert!(!runs.contains(&InlineMdRun::Mention("@b.com".into())));

        let style_runs = parse_inline_md_runs("_nghiêng_ foo_bar_baz *đậm* `code`", true);
        assert!(style_runs.contains(&InlineMdRun::Italic("nghiêng".into())));
        assert!(style_runs.contains(&InlineMdRun::Bold("đậm".into())));
        assert!(style_runs.contains(&InlineMdRun::Code("code".into())));
        assert!(!style_runs
            .iter()
            .any(|r| matches!(r, InlineMdRun::Italic(s) if s == "bar")));

        let link_runs = parse_inline_md_runs("Xem https://a.vn/1 và https://b.vn/2 nhé.", false);
        let urls: Vec<&str> = link_runs
            .iter()
            .filter_map(|r| match r {
                InlineMdRun::Link { url, .. } => Some(url.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(urls, vec!["https://a.vn/1", "https://b.vn/2"]);
    }

    #[test]
    fn outgoing_doc_and_link_bubbles_stay_within_narrow_scroll_width() {
        let ctx = egui::Context::default();
        let pal = ThemePalette::dark();
        pal.apply_to_ctx_with_anim(&ctx, false, 1.0);

        let doc_msg = ChatMessage {
            id: "doc-test-msg".into(),
            text: "GIGABYTE GA-H61M-DS2 REV. 4.01.rar".into(),
            sender: "Me".into(),
            is_outgoing: true,
            kind: crate::message_model::MessageKind::File,
            link_title: Some("GIGABYTE GA-H61M-DS2 REV. 4.01.rar".to_string()),
            link_url: Some("https://example.invalid/files/board.rar".to_string()),
            link_src: Some("Tập tin Zalo".into()),
            ts: 1730932200000,
            ..Default::default()
        };

        let link_msg = ChatMessage {
            id: "link-test-msg".into(),
            text: "05. [Coding] Computer Scientist - Google Drive".into(),
            sender: "Me".into(),
            is_outgoing: true,
            link_title: Some("05. [Coding] Computer Scientist - Google Drive".to_string()),
            link_url: Some(
                "https://drive.google.com/drive/mobile/folders/1LzMJCdxaZnQFkfm4M1_0o".to_string(),
            ),
            ts: 1730932200000,
            ..Default::default()
        };

        let screen = Some(egui::Rect::from_min_size(
            Pos2::ZERO,
            Vec2::new(320.0, 500.0),
        ));
        let empty_tex = HashMap::new();
        let mut loading = HashSet::new();
        let failed = HashMap::new();
        let mut seen_widths = Vec::new();

        for frame in 0..5 {
            let out = ctx.run(
                egui::RawInput {
                    screen_rect: screen,
                    time: Some(frame as f64 * 0.05),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let stream_w = (ui.available_width() - 36.0).max(160.0);
                        egui::ScrollArea::vertical()
                            .max_width(ui.available_width())
                            .show(ui, |ui| {
                                egui::Frame::none()
                                    .inner_margin(Margin::symmetric(18.0, 12.0))
                                    .show(ui, |ui| {
                                        ui.set_width(stream_w);
                                        ui.set_max_width(stream_w);
                                        let _ = render_chat_bubble(
                                            ui,
                                            &doc_msg,
                                            false,
                                            false,
                                            true,
                                            false,
                                            "Cloud của tôi",
                                            None,
                                            &pal,
                                            &empty_tex,
                                            &mut loading,
                                            &failed,
                                            &empty_tex,
                                            0,
                                            &[],
                                            None,
                                            false,
                                            None,
                                            false,
                                            None,
                                            MdOptions::default(),
                                        );
                                        let _ = render_chat_bubble(
                                            ui,
                                            &link_msg,
                                            false,
                                            false,
                                            false,
                                            false,
                                            "Cloud của tôi",
                                            None,
                                            &pal,
                                            &empty_tex,
                                            &mut loading,
                                            &failed,
                                            &empty_tex,
                                            1,
                                            &[],
                                            None,
                                            false,
                                            None,
                                            false,
                                            None,
                                            MdOptions::default(),
                                        );
                                        seen_widths.push(ui.min_rect().width());
                                    });
                            });
                    });
                },
            );
            // Buttons in Dark Mode must never paint bright white/light-gray fill (#FFFFFF / #E6E6E6).
            let white_button_rects = out
                .shapes
                .iter()
                .filter(|s| {
                    matches!(
                        &s.shape,
                        egui::Shape::Rect(r)
                            if r.fill.r() > 210 && r.fill.g() > 210 && r.fill.b() > 210
                    )
                })
                .count();
            assert_eq!(
                white_button_rects, 0,
                "Dark mode doc card must not render white buttons"
            );
        }
        assert!(
            seen_widths.iter().all(|&w| w <= 290.0),
            "Bubbles must not ratchet past narrow stream width: {seen_widths:?}"
        );
        assert!(
            (seen_widths[4] - seen_widths[0]).abs() < 1.0,
            "Bubble width must stay stable across frames without ratcheting: {seen_widths:?}"
        );
    }

    #[test]
    fn test_compute_video_thumb_size_portrait_and_landscape() {
        // Portrait 9:16 (e.g. 720x1280)
        let (pw, ph) = compute_video_thumb_size(720, 1280, 300.0);
        assert!(
            ph > pw,
            "Portrait video must have height > width: ({pw}, {ph})"
        );
        assert!(
            pw >= 140.0 && pw <= 220.0,
            "Portrait width within bounds: {pw}"
        );
        assert!(ph <= 260.0, "Portrait height capped at 260: {ph}");

        // Landscape 16:9 (e.g. 1280x720)
        let (lw, lh) = compute_video_thumb_size(1280, 720, 300.0);
        assert!(
            lw > lh,
            "Landscape video must have width > height: ({lw}, {lh})"
        );
        assert!(
            lw >= 160.0 && lw <= 280.0,
            "Landscape width within bounds: {lw}"
        );
        assert!(lh <= 180.0, "Landscape height capped at 180: {lh}");
    }

    #[test]
    fn compute_video_thumb_size_never_panics_on_tiny_width() {
        for tiny in [0.0_f32, 50.0, 120.0] {
            let (pw, ph) = compute_video_thumb_size(720, 1280, tiny);
            assert!(
                pw >= 1.0 && ph >= 1.0,
                "portrait ok for {tiny}: ({pw}, {ph})"
            );
            let (lw, lh) = compute_video_thumb_size(1280, 720, tiny);
            assert!(
                lw >= 1.0 && lh >= 1.0,
                "landscape ok for {tiny}: ({lw}, {lh})"
            );
        }
    }

    #[test]
    fn extract_call_card_view_parses_sync_v2_and_legacy_call_bubbles() {
        // 1. Legacy unhealed Sync V2 incoming call "0:18" + sendBubbleMessage
        let legacy_in = ChatMessage {
            id: "1001".into(),
            text: "0:18".into(),
            is_outgoing: false,
            link_title: Some("sendBubbleMessage".into()),
            link_desc: Some("Cuộc gọi".into()),
            ..Default::default()
        };
        let card1 = extract_call_card_view(&legacy_in).expect("must detect legacy call bubble");
        assert_eq!(card1.title, "Cuộc gọi thoại đến");
        assert_eq!(card1.status_badge, "↙ 0 phút 18 giây");
        assert!(!card1.is_missed_or_failed);
        assert!(!card1.is_video);

        // 2. Legacy outgoing cancelled call (empty text + sendBubbleMessage)
        let legacy_cancel = ChatMessage {
            id: "1002".into(),
            text: String::new(),
            is_outgoing: true,
            link_title: Some("sendBubbleMessage".into()),
            link_desc: Some("Cuộc gọi".into()),
            ..Default::default()
        };
        let card2 = extract_call_card_view(&legacy_cancel).expect("must detect cancelled call");
        assert_eq!(card2.title, "Bạn đã hủy");
        assert_eq!(card2.status_badge, "↗ Cuộc gọi thoại");
        assert!(card2.is_missed_or_failed);

        // 3. Canonical healed Sync V2 incoming call (74s -> 1 phút 14 giây)
        let canonical_in = ChatMessage {
            id: "1003".into(),
            text: "📞 Cuộc gọi thoại đến (74s)".into(),
            is_outgoing: false,
            ..Default::default()
        };
        let card3 = extract_call_card_view(&canonical_in).expect("must detect canonical call");
        assert_eq!(card3.title, "Cuộc gọi thoại đến");
        assert_eq!(card3.status_badge, "↙ 1 phút 14 giây");
        assert!(!card3.is_missed_or_failed);

        // 4. Plain chat message with colon time ("9:30") must NEVER be treated as a call
        let plain_time = ChatMessage {
            id: "1004".into(),
            text: "9:30".into(),
            is_outgoing: false,
            ..Default::default()
        };
        assert!(extract_call_card_view(&plain_time).is_none());
    }

    #[test]
    fn compute_oa_card_width_and_banner_size_stay_safe_across_narrow_and_invalid_widths() {
        for w in [
            -20.0_f32,
            0.0,
            80.0,
            200.0,
            310.0,
            520.0,
            f32::NAN,
            f32::INFINITY,
        ] {
            let cw = compute_oa_card_width(w, true, true);
            assert!(cw.is_finite() && cw >= 0.0);
            if w.is_finite() && w > 0.0 {
                assert!(cw <= w);
                assert!(cw <= 340.0);
            } else {
                assert_eq!(cw, 0.0);
            }
            let (bw, bh) = compute_oa_banner_size(1200, 600, cw);
            assert!(bw.is_finite() && bh.is_finite() && bw >= 0.0 && bh >= 0.0 && bh <= 210.0);
        }
        let (bw_wide, bh_wide) = compute_oa_banner_size(2000, 200, 340.0);
        assert!((bw_wide - 340.0).abs() < 0.01);
        assert!((bh_wide - 340.0 * 0.38).abs() < 0.5);

        let (bw_tall, bh_tall) = compute_oa_banner_size(200, 2000, 340.0);
        assert!((bw_tall - 340.0).abs() < 0.01);
        assert!((bh_tall - 210.0).abs() < 0.01);

        let (bw_zero, bh_zero) = compute_oa_banner_size(0, 0, 300.0);
        assert!((bw_zero - 300.0).abs() < 0.01);
        assert!((bh_zero - 156.0).abs() < 0.5);
    }

    #[test]
    fn oa_card_header_promotion_url_validation_and_vanish_guard() {
        assert!(is_openable_oa_url("https://zalo.me/s/12345"));
        assert!(is_openable_oa_url("http://example.com/a"));
        assert!(!is_openable_oa_url("javascript:alert(1)"));
        assert!(!is_openable_oa_url("zalo://miniapp"));
        assert!(!is_openable_oa_url(""));

        let list_card = crate::chat::OaRichCard {
            card_type: "oa_list".into(),
            items: vec![
                crate::chat::OaCardItem {
                    is_header: true,
                    title: "⚡Siêu Ưu Đãi: Mua 1 Tặng 1".into(),
                    description: "Ưu đãi độc quyền zStyle".into(),
                    thumb: Some("https://cdn.zalo.me/banner.jpg".into()),
                    url: Some("https://zalo.me/zstyle/promo".into()),
                },
                crate::chat::OaCardItem {
                    is_header: false,
                    title: "Gói chủ đề mới".into(),
                    description: "Tải ngay".into(),
                    thumb: Some("https://cdn.zalo.me/item1.jpg".into()),
                    url: Some("https://zalo.me/zstyle/theme".into()),
                },
            ],
            buttons: vec![crate::chat::OaCardButton {
                label: "Xem ngay".into(),
                url: Some("https://zalo.me/zstyle".into()),
                action: Some("oa.open.url".into()),
            }],
            ..Default::default()
        };
        let (banner, title, desc, skip_first) = resolve_oa_card_header(&list_card);
        assert_eq!(banner, Some("https://cdn.zalo.me/banner.jpg"));
        assert_eq!(title, Some("⚡Siêu Ưu Đãi: Mua 1 Tặng 1"));
        assert_eq!(desc, Some("Ưu đãi độc quyền zStyle"));
        assert!(skip_first);
        assert_eq!(
            resolve_oa_card_primary_url(&list_card),
            Some("https://zalo.me/zstyle/promo")
        );

        let vanished_msg = ChatMessage {
            id: "oa_vanish".into(),
            text: crate::chat::VANISH_EXPIRED_TEXT.into(),
            oa_card: Some(list_card.clone()),
            ..Default::default()
        };
        assert!(extract_oa_card_view(&vanished_msg).is_none());

        let active_msg = ChatMessage {
            id: "oa_active".into(),
            text: "⚡Siêu Ưu Đãi: Mua 1 Tặng 1".into(),
            oa_card: Some(list_card),
            ..Default::default()
        };
        assert!(extract_oa_card_view(&active_msg).is_some());
    }

    #[test]
    fn hover_reaction_bar_suppressed_when_modal_open_or_occluded() {
        let msg = ChatMessage {
            id: "hover-test-1".into(),
            ts: 1_700_000_000,
            text: "Test bubble".into(),
            ..Default::default()
        };
        let bubble_rect = Rect::from_min_size(Pos2::new(140.0, 120.0), Vec2::new(160.0, 44.0));
        let hover_point = bubble_rect.center();
        let hover_id = Id::new("active_hover_reaction_bubble");

        {
            let ctx = egui::Context::default();
            ctx.data_mut(|d| {
                d.insert_temp(hover_id, format!("{}_{}", msg.id, msg.ts));
                d.insert_temp(Id::new("chat_overlay_modal_open"), true);
            });
            let mut result = Some(BubbleAction::Reply);
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 400.0))),
                    events: vec![egui::Event::PointerMoved(hover_point)],
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        result = render_hover_reaction_bar(
                            ui,
                            bubble_rect,
                            &msg,
                            0,
                            false,
                            &ThemePalette::light(),
                            &HashMap::new(),
                        );
                    });
                },
            );
            assert!(result.is_none());
            let active: Option<String> = ctx.data(|d| d.get_temp(hover_id));
            assert!(active.is_none());
        }

        {
            let ctx = egui::Context::default();
            for occlude in [true, false] {
                for _ in 0..2 {
                    let _ = ctx.run(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(
                                Pos2::ZERO,
                                Vec2::new(600.0, 400.0),
                            )),
                            events: vec![egui::Event::PointerMoved(hover_point)],
                            ..Default::default()
                        },
                        |ctx| {
                            egui::CentralPanel::default().show(ctx, |ui| {
                                let _ = render_hover_reaction_bar(
                                    ui,
                                    bubble_rect,
                                    &msg,
                                    0,
                                    false,
                                    &ThemePalette::light(),
                                    &HashMap::new(),
                                );
                            });
                            if occlude {
                                egui::Area::new(Id::new("settings_modal_test_cover"))
                                    .order(egui::Order::Foreground)
                                    .fixed_pos(Pos2::new(100.0, 80.0))
                                    .show(ctx, |ui| {
                                        let _ = ui.allocate_exact_size(
                                            Vec2::new(300.0, 200.0),
                                            egui::Sense::click_and_drag(),
                                        );
                                    });
                            }
                        },
                    );
                }
                let active: Option<String> = ctx.data(|d| d.get_temp(hover_id));
                if occlude {
                    assert!(active.is_none());
                } else {
                    assert_eq!(active.as_deref(), Some("hover-test-1_1700000000"));
                }
            }
        }
    }
}

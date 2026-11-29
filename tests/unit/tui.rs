#[cfg(test)]
use super::*;

#[cfg(test)]
mod tests {
    #[test]
    fn wipe_preserves_migration_marker_and_removes_only_owned_caches() {
        let root = std::env::temp_dir().join(format!(
            "ctdozlite-tui-wipe-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(root.join("accounts")).unwrap();
        let legacy =
            crate::store::MessageStore::open(root.join("zalo_history.db").to_str().unwrap())
                .unwrap();
        legacy.conn.execute("INSERT INTO messages(msg_id, thread_id, ts, is_outgoing) VALUES ('old', 'thread-a', 1, 0)", []).unwrap();
        drop(legacy);
        for cache in [
            "threads_cache.json",
            "accounts/user-a_threads.json",
            "accounts/user-b_threads.json",
        ] {
            std::fs::write(root.join(cache), b"[]").unwrap();
        }
        super::wipe_account_history_in(&root, "user-a").unwrap();
        let store = crate::store::MessageStore::open_account_in(&root, "user-a").unwrap();
        assert!(store.messages_for("thread-a", 10).unwrap().is_empty());
        assert!(!root.join("accounts/user-a_threads.json").exists());
        assert!(!root.join("threads_cache.json").exists());
        assert!(root.join("accounts/user-b_threads.json").exists());
        drop(store);
        std::fs::remove_dir_all(root).unwrap();
    }
    use super::*;

    #[test]
    fn wraps_words_to_width() {
        assert_eq!(
            wrap_text("a b c", 3),
            vec!["a b".to_string(), "c".to_string()]
        );
    }

    #[test]
    fn breaks_long_words() {
        assert_eq!(
            wrap_text("abcdef", 4),
            vec!["abcd".to_string(), "ef".to_string()]
        );
    }

    #[test]
    fn message_day_skips_missing_ts() {
        assert_eq!(message_day(0), None);
        assert!(message_day(1_700_000_000_000).is_some());
    }

    #[test]
    fn draws_thread_and_messages_without_panicking() {
        let mut session = crate::session::Session::new(false, false, false).unwrap();
        let (tx, rx) = channel();
        let thread = Thread {
            presentation: Default::default(),
            unread: Default::default(),
            id: "u1".into(),
            name: "Test".into(),
            preview: "xin chao".into(),
            time: "12:00".into(),
            avatar: None,
            is_group: true,
            messages: vec![
                ChatMessage {
                    id: "m1".into(),
                    sender: "An".into(),
                    text: "xin chao".into(),
                    time: "12:00".into(),
                    is_outgoing: false,
                    ts: 1_700_000_000_000,
                    ..Default::default()
                },
                ChatMessage {
                    id: "m2".into(),
                    sender: "Tôi".into(),
                    text: "chao ban".into(),
                    time: "12:01".into(),
                    is_outgoing: true,
                    ts: 1_700_000_060_000,
                    reply_to_sender: Some("An".into()),
                    reply_to_text: Some("xin chao".into()),
                    reactions: vec!["/-strong".into()],
                    ..Default::default()
                },
            ],
            vanish: None,
        };
        let mut app = TuiApp {
            session: &mut session,
            threads: vec![thread],
            list_state: ListState::default(),
            selected_thread: 0,
            input_text: "hello".into(),
            focus: Focus::Messages,
            status: "test".into(),
            should_quit: false,
            store: None,
            poll_state: chat::PollState::default(),
            filtered: vec![0],
            filter: FilterTab::All,
            search: String::new(),
            search_mode: false,
            unread: HashMap::new(),
            selected_msg: Some(1),
            msg_scroll: 0,
            follow_tail: true,
            msg_ranges: Vec::new(),
            chat_view_h: 10,
            pinned_ids: TuiApp::load_pinned_ids(),
            find_query: String::new(),
            find_hits: Vec::new(),
            find_pos: 0,
            find_mode: false,
            slash_sel: 0,
            threads_width: 0,
            reply_target: None,
            overlay: Overlay::None,
            log_scroll: 0,
            help_scroll: 0,
            sticker: StickerState::default(),
            prompt: None,
            confirm: None,
            poll_inflight: false,
            busy: false,
            boot_at: std::time::Instant::now(),
            boot_done: true,
            llm_label: None,
            llm_override: None,
            cached_models: None,
            sidebar: SidebarMode::default(),
            bg_rx: rx,
            bg_tx: tx,
            background_tasks: std::cell::RefCell::new(Vec::new()),
            local_reset_pending: false,
            reset_generation: 0,
        };
        let backend = ratatui::backend::TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| ui_draw(f, &mut app)).unwrap();
        assert!(app.msg_ranges.len() >= 2);
    }

    /// In-chat find: recompute hits, jump next/prev with wraparound, exit clears.
    #[test]
    fn find_hits_jump_wraps_and_exits() {
        let mut session = crate::session::Session::new(false, false, false).unwrap();
        let (tx, rx) = channel();
        let mkmsg = |sender: &str, text: &str| ChatMessage {
            id: format!("m_{text}"),
            sender: sender.into(),
            text: text.into(),
            time: "09:00".into(),
            is_outgoing: false,
            ts: 1_700_000_000_000,
            ..Default::default()
        };
        let thread = Thread {
            presentation: Default::default(),
            unread: Default::default(),
            id: "t1".into(),
            name: "Alpha".into(),
            preview: String::new(),
            time: String::new(),
            avatar: None,
            is_group: false,
            messages: vec![
                mkmsg("An", "xin chao"),
                mkmsg("Tôi", "chao ban"),
                mkmsg("An", "bao gia san pham"),
            ],
            vanish: None,
        };
        let mut app = TuiApp {
            session: &mut session,
            threads: vec![thread],
            list_state: ListState::default(),
            selected_thread: 0,
            input_text: String::new(),
            focus: Focus::Messages,
            status: String::new(),
            should_quit: false,
            store: None,
            poll_state: chat::PollState::default(),
            filtered: vec![0],
            filter: FilterTab::All,
            search: String::new(),
            search_mode: false,
            unread: HashMap::new(),
            selected_msg: None,
            msg_scroll: 0,
            follow_tail: true,
            msg_ranges: Vec::new(),
            chat_view_h: 10,
            pinned_ids: TuiApp::load_pinned_ids(),
            find_query: "chao".into(),
            find_hits: Vec::new(),
            find_pos: 0,
            find_mode: true,
            slash_sel: 0,
            threads_width: 0,
            reply_target: None,
            overlay: Overlay::None,
            log_scroll: 0,
            help_scroll: 0,
            sticker: StickerState::default(),
            prompt: None,
            confirm: None,
            poll_inflight: false,
            busy: false,
            boot_at: std::time::Instant::now(),
            boot_done: true,
            llm_label: None,
            llm_override: None,
            cached_models: None,
            sidebar: SidebarMode::default(),
            bg_rx: rx,
            bg_tx: tx,
            background_tasks: std::cell::RefCell::new(Vec::new()),
            local_reset_pending: false,
            reset_generation: 0,
        };
        app.recompute_find_hits();
        assert_eq!(app.find_hits, vec![0, 1]);
        app.jump_find(1);
        assert_eq!(app.find_pos, 1);
        assert_eq!(app.selected_msg, Some(1));
        app.jump_find(1); // wrap to first
        assert_eq!(app.find_pos, 0);
        app.jump_find(-1); // wrap to last
        assert_eq!(app.find_pos, 1);
        app.exit_find_mode();
        assert!(app.find_hits.is_empty() && app.find_query.is_empty() && !app.find_mode);
        // empty query clears hits
        app.find_query = String::new();
        app.recompute_find_hits();
        assert!(app.find_hits.is_empty());
    }

    /// Pinned threads stay on top in GUI pin order, then recency.
    #[test]
    fn sort_threads_pins_first() {
        let mut session = crate::session::Session::new(false, false, false).unwrap();
        let (tx, rx) = channel();
        let mk = |id: &str, ts: i64| Thread {
            presentation: Default::default(),
            unread: Default::default(),
            id: id.into(),
            name: id.into(),
            preview: String::new(),
            time: String::new(),
            avatar: None,
            is_group: false,
            messages: if ts > 0 {
                vec![ChatMessage {
                    id: format!("m_{id}"),
                    sender: "A".into(),
                    text: "hi".into(),
                    time: String::new(),
                    is_outgoing: false,
                    ts,
                    ..Default::default()
                }]
            } else {
                Vec::new()
            },
            vanish: None,
        };
        let mut app = TuiApp {
            session: &mut session,
            threads: vec![mk("new", 200), mk("old", 100), mk("pinned-old", 50)],
            list_state: ListState::default(),
            selected_thread: 0,
            input_text: String::new(),
            focus: Focus::Threads,
            status: String::new(),
            should_quit: false,
            store: None,
            poll_state: chat::PollState::default(),
            filtered: vec![0, 1, 2],
            filter: FilterTab::All,
            search: String::new(),
            search_mode: false,
            unread: HashMap::new(),
            selected_msg: None,
            msg_scroll: 0,
            follow_tail: true,
            msg_ranges: Vec::new(),
            chat_view_h: 10,
            find_query: String::new(),
            find_hits: Vec::new(),
            find_pos: 0,
            find_mode: false,
            slash_sel: 0,
            threads_width: 0,
            reply_target: None,
            overlay: Overlay::None,
            log_scroll: 0,
            help_scroll: 0,
            sticker: StickerState::default(),
            prompt: None,
            confirm: None,
            poll_inflight: false,
            busy: false,
            boot_at: std::time::Instant::now(),
            boot_done: true,
            llm_label: None,
            llm_override: None,
            cached_models: None,
            sidebar: SidebarMode::default(),
            pinned_ids: vec!["pinned-old".into()],
            bg_rx: rx,
            bg_tx: tx,
            background_tasks: std::cell::RefCell::new(Vec::new()),
            local_reset_pending: false,
            reset_generation: 0,
        };
        app.sort_threads();
        let ids: Vec<&str> = app.threads.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["pinned-old", "new", "old"]);
    }

    /// Recency sort puts newest-message threads first, keeping selection.
    #[test]
    fn sort_threads_orders_by_newest() {
        let mut session = crate::session::Session::new(false, false, false).unwrap();
        let (tx, rx) = channel();
        let mk = |id: &str, ts: i64| Thread {
            presentation: Default::default(),
            unread: Default::default(),
            id: id.into(),
            name: id.into(),
            preview: String::new(),
            time: String::new(),
            avatar: None,
            is_group: false,
            messages: if ts > 0 {
                vec![ChatMessage {
                    id: format!("m_{id}"),
                    sender: "A".into(),
                    text: "hi".into(),
                    time: String::new(),
                    is_outgoing: false,
                    ts,
                    ..Default::default()
                }]
            } else {
                Vec::new()
            },
            vanish: None,
        };
        let mut app = TuiApp {
            session: &mut session,
            threads: vec![mk("old", 100), mk("empty", 0), mk("new", 200)],
            list_state: ListState::default(),
            selected_thread: 1,
            input_text: String::new(),
            focus: Focus::Threads,
            status: String::new(),
            should_quit: false,
            store: None,
            poll_state: chat::PollState::default(),
            filtered: vec![0, 1, 2],
            filter: FilterTab::All,
            search: String::new(),
            search_mode: false,
            unread: HashMap::new(),
            selected_msg: None,
            msg_scroll: 0,
            follow_tail: true,
            msg_ranges: Vec::new(),
            chat_view_h: 10,
            pinned_ids: TuiApp::load_pinned_ids(),
            find_query: String::new(),
            find_hits: Vec::new(),
            find_pos: 0,
            find_mode: false,
            slash_sel: 0,
            threads_width: 0,
            reply_target: None,
            overlay: Overlay::None,
            log_scroll: 0,
            help_scroll: 0,
            sticker: StickerState::default(),
            prompt: None,
            confirm: None,
            poll_inflight: false,
            busy: false,
            boot_at: std::time::Instant::now(),
            boot_done: true,
            llm_label: None,
            llm_override: None,
            cached_models: None,
            sidebar: SidebarMode::default(),
            bg_rx: rx,
            bg_tx: tx,
            background_tasks: std::cell::RefCell::new(Vec::new()),
            local_reset_pending: false,
            reset_generation: 0,
        };
        app.sort_threads();
        let ids: Vec<&str> = app.threads.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["new", "old", "empty"]);
        // selection follows the same thread ("empty"), not the same index
        assert_eq!(app.threads[app.selected_thread].id, "empty");
    }

    /// Slash popup: prefix filter, Tab/Enter completion, Up/Down cycling.
    #[test]
    fn slash_popup_completes_and_cycles() {
        let mut session = crate::session::Session::new(false, false, false).unwrap();
        let (tx, rx) = channel();
        let thread = Thread {
            presentation: Default::default(),
            unread: Default::default(),
            id: "t1".into(),
            name: "Alpha".into(),
            preview: String::new(),
            time: String::new(),
            avatar: None,
            is_group: false,
            messages: Vec::new(),
            vanish: None,
        };
        let mut app = TuiApp {
            session: &mut session,
            threads: vec![thread],
            list_state: ListState::default(),
            selected_thread: 0,
            input_text: "/s".into(),
            focus: Focus::Input,
            status: String::new(),
            should_quit: false,
            store: None,
            poll_state: chat::PollState::default(),
            filtered: vec![0],
            filter: FilterTab::All,
            search: String::new(),
            search_mode: false,
            unread: HashMap::new(),
            selected_msg: None,
            msg_scroll: 0,
            follow_tail: true,
            msg_ranges: Vec::new(),
            chat_view_h: 10,
            find_query: String::new(),
            find_hits: Vec::new(),
            find_pos: 0,
            find_mode: false,
            slash_sel: 0,
            threads_width: 0,
            reply_target: None,
            overlay: Overlay::None,
            log_scroll: 0,
            help_scroll: 0,
            sticker: StickerState::default(),
            prompt: None,
            confirm: None,
            poll_inflight: false,
            busy: false,
            boot_at: std::time::Instant::now(),
            boot_done: true,
            llm_label: None,
            llm_override: None,
            cached_models: None,
            sidebar: SidebarMode::default(),
            pinned_ids: Vec::new(),
            bg_rx: rx,
            bg_tx: tx,
            background_tasks: std::cell::RefCell::new(Vec::new()),
            local_reset_pending: false,
            reset_generation: 0,
        };
        let cands = app.slash_candidates();
        let names: Vec<&str> = cands.iter().map(|(c, _)| c.as_str()).collect();
        assert!(
            names.iter().any(|c| c.starts_with("/stats")),
            "stats in {:?}",
            names
        );
        assert!(
            names.iter().any(|c| c.starts_with("/sum")),
            "sum in {:?}",
            names
        );
        assert!(
            names.iter().any(|c| c.starts_with("/script")),
            "script in {:?}",
            names
        );
        // cycle + complete first item
        assert!(app.cycle_slash(1));
        assert!(app.apply_slash_completion());
        assert!(app.input_text.starts_with('/'));
        // non-slash input: no popup
        app.input_text = "hello".into();
        assert!(app.slash_candidates().is_empty());
        assert!(!app.apply_slash_completion());
    }

    #[test]
    fn split_links_finds_urls() {
        let segs = super::split_links("xem https://a.vn/b và www.c.com nhé");
        assert_eq!(segs.len(), 5);
        assert!(segs[1].0 && segs[1].1 == "https://a.vn/b");
        assert!(segs[3].0 && segs[3].1 == "www.c.com");
        assert!(!segs[4].0 && segs[4].1 == " nhé");
        assert!(super::split_links("không có gì").iter().all(|(l, _)| !l));
    }

    /// `--thread` preselects by exact id, falls back to name substring, rejects unknown.
    #[test]
    fn select_thread_by_id_matches_exact_then_name() {
        let mut session = crate::session::Session::new(false, false, false).unwrap();
        let (tx, rx) = channel();
        let mk = |id: &str, name: &str| Thread {
            presentation: Default::default(),
            unread: Default::default(),
            id: id.into(),
            name: name.into(),
            preview: String::new(),
            time: String::new(),
            avatar: None,
            is_group: false,
            messages: Vec::new(),
            vanish: None,
        };
        let mut app = TuiApp {
            session: &mut session,
            threads: vec![mk("t1", "Alpha"), mk("t2", "Beta Cloud")],
            list_state: ListState::default(),
            selected_thread: 0,
            input_text: String::new(),
            focus: Focus::Threads,
            status: String::new(),
            should_quit: false,
            store: None,
            poll_state: chat::PollState::default(),
            filtered: vec![0, 1],
            filter: FilterTab::All,
            search: String::new(),
            search_mode: false,
            unread: HashMap::new(),
            selected_msg: None,
            msg_scroll: 0,
            follow_tail: true,
            msg_ranges: Vec::new(),
            chat_view_h: 10,
            pinned_ids: TuiApp::load_pinned_ids(),
            find_query: String::new(),
            find_hits: Vec::new(),
            find_pos: 0,
            find_mode: false,
            slash_sel: 0,
            threads_width: 0,
            reply_target: None,
            overlay: Overlay::None,
            log_scroll: 0,
            help_scroll: 0,
            sticker: StickerState::default(),
            prompt: None,
            confirm: None,
            poll_inflight: false,
            busy: false,
            boot_at: std::time::Instant::now(),
            boot_done: true,
            llm_label: None,
            llm_override: None,
            cached_models: None,
            sidebar: SidebarMode::default(),
            bg_rx: rx,
            bg_tx: tx,
            background_tasks: std::cell::RefCell::new(Vec::new()),
            local_reset_pending: false,
            reset_generation: 0,
        };
        assert!(app.select_thread_by_id("t2"));
        assert_eq!(app.selected_thread, 1);
        assert_eq!(app.focus, Focus::Messages);
        // name substring fallback
        app.focus = Focus::Threads;
        assert!(app.select_thread_by_id("alpha"));
        assert_eq!(app.selected_thread, 0);
        // unknown
        assert!(!app.select_thread_by_id("no-such-thread"));
    }

    /// `/help` and unknown commands are consumed locally; plain text is not.
    #[test]
    fn slash_commands_consumed_plain_text_passes_through() {
        let mut session = crate::session::Session::new(false, false, false).unwrap();
        let (tx, rx) = channel();
        let thread = Thread {
            presentation: Default::default(),
            unread: Default::default(),
            id: "t1".into(),
            name: "Alpha".into(),
            preview: String::new(),
            time: String::new(),
            avatar: None,
            is_group: false,
            messages: Vec::new(),
            vanish: None,
        };
        let mut app = TuiApp {
            session: &mut session,
            threads: vec![thread],
            list_state: ListState::default(),
            selected_thread: 0,
            input_text: String::new(),
            focus: Focus::Input,
            status: String::new(),
            should_quit: false,
            store: None,
            poll_state: chat::PollState::default(),
            filtered: vec![0],
            filter: FilterTab::All,
            search: String::new(),
            search_mode: false,
            unread: HashMap::new(),
            selected_msg: None,
            msg_scroll: 0,
            follow_tail: true,
            msg_ranges: Vec::new(),
            chat_view_h: 10,
            pinned_ids: TuiApp::load_pinned_ids(),
            find_query: String::new(),
            find_hits: Vec::new(),
            find_pos: 0,
            find_mode: false,
            slash_sel: 0,
            threads_width: 0,
            reply_target: None,
            overlay: Overlay::None,
            log_scroll: 0,
            help_scroll: 0,
            sticker: StickerState::default(),
            prompt: None,
            confirm: None,
            poll_inflight: false,
            busy: false,
            boot_at: std::time::Instant::now(),
            boot_done: true,
            llm_label: None,
            llm_override: None,
            cached_models: None,
            sidebar: SidebarMode::default(),
            bg_rx: rx,
            bg_tx: tx,
            background_tasks: std::cell::RefCell::new(Vec::new()),
            local_reset_pending: false,
            reset_generation: 0,
        };
        // plain text: not a command
        assert!(!app.handle_slash("hello world"));
        assert_eq!(app.input_text, "");
        // /help writes a console line into the thread
        assert!(app.handle_slash("/help"));
        assert_eq!(app.threads[0].messages.len(), 1);
        assert_eq!(app.threads[0].messages[0].sender, "Console");
        assert!(app.threads[0].messages[0].text.contains("/note"));
        // unknown command also consumed with guidance
        assert!(app.handle_slash("/nope arg"));
        assert_eq!(app.threads[0].messages.len(), 2);
    }

    /// The "clear local data" confirmation must reach the terminal with its Vietnamese
    /// text intact — it is the only guard in front of an irreversible delete (#21).
    /// The "clear local data" confirmation must reach the terminal with its Vietnamese
    /// text intact — it is the only guard in front of an irreversible delete (#21).
    #[test]
    fn quit_during_reset_is_remembered_without_abandoning_the_reset() {
        let mut session = Session::new(false, false, false).unwrap();
        let mut app = TuiApp::new(&mut session, Vec::new());
        app.local_reset_pending = true;
        app.handle_key(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert!(app.should_quit);
        assert!(app.local_reset_pending);
        app.bg_tx
            .send(BgEvent::LocalResetDone { logout: false, result: Ok(super::LocalResetOutcome::Complete) })
            .unwrap();
        app.check_background_events();
        assert!(app.should_quit);
        assert!(!app.local_reset_pending);
    }

    #[test]
    fn wipe_confirmation_renders_its_vietnamese_text() {
        let mut session = crate::session::Session::new(false, false, false).unwrap();
        let (tx, rx) = channel();
        let mut app = TuiApp {
            session: &mut session,
            threads: Vec::new(),
            list_state: ListState::default(),
            selected_thread: 0,
            input_text: String::new(),
            focus: Focus::Threads,
            status: "test".into(),
            should_quit: false,
            store: None,
            poll_state: chat::PollState::default(),
            filtered: Vec::new(),
            filter: FilterTab::All,
            search: String::new(),
            search_mode: false,
            unread: HashMap::new(),
            selected_msg: None,
            msg_scroll: 0,
            follow_tail: true,
            msg_ranges: Vec::new(),
            chat_view_h: 10,
            pinned_ids: TuiApp::load_pinned_ids(),
            find_query: String::new(),
            find_hits: Vec::new(),
            find_pos: 0,
            find_mode: false,
            slash_sel: 0,
            threads_width: 0,
            reply_target: None,
            overlay: Overlay::None,
            log_scroll: 0,
            help_scroll: 0,
            sticker: StickerState::default(),
            prompt: None,
            confirm: Some(ConfirmAction {
                question: "Xoá lịch sử tin nhắn cục bộ (zalo_history.db, threads_cache.json)?"
                    .into(),
                detail: "Session đăng nhập giữ nguyên. Thao tác này không thể hoàn tác.".into(),
                kind: ConfirmKind::WipeLocalData,
                thread_id: String::new(),
                msg_id: String::new(),
            }),
            poll_inflight: false,
            busy: false,
            boot_at: std::time::Instant::now(),
            boot_done: true,
            llm_label: None,
            llm_override: None,
            cached_models: None,
            sidebar: SidebarMode::default(),
            bg_rx: rx,
            bg_tx: tx,
            background_tasks: std::cell::RefCell::new(Vec::new()),
            local_reset_pending: false,
            reset_generation: 0,
        };
        let backend = ratatui::backend::TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| ui_draw(f, &mut app)).unwrap();

        let screen: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert!(
            screen.contains("Xác nhận"),
            "confirmation title missing from the frame"
        );
        assert!(
            screen.contains("Xoá lịch sử tin nhắn cục bộ"),
            "confirmation question missing from the frame"
        );
    }

    #[test]
    fn search_mode_accepts_j_k_and_80x24_confirm_fits() {
        let mut session = crate::session::Session::new(false, false, false).unwrap();
        let (tx, rx) = channel();
        let make_thread = |id: &str, name: &str| Thread {
            presentation: Default::default(),
            unread: Default::default(),
            id: id.into(),
            name: name.into(),
            preview: String::new(),
            time: "12:00".into(),
            avatar: None,
            is_group: false,
            messages: Vec::new(),
            vanish: None,
        };
        let mut app = TuiApp {
            session: &mut session,
            threads: vec![
                make_thread("1", "An"),
                make_thread("2", "Khanh"),
                make_thread("3", "Jisoo"),
            ],
            list_state: ListState::default(),
            selected_thread: 0,
            input_text: String::new(),
            focus: Focus::Threads,
            status: "test".into(),
            should_quit: false,
            store: None,
            poll_state: chat::PollState::default(),
            filtered: vec![0, 1, 2],
            filter: FilterTab::All,
            search: String::new(),
            search_mode: true,
            unread: HashMap::new(),
            selected_msg: None,
            msg_scroll: 0,
            follow_tail: true,
            msg_ranges: Vec::new(),
            chat_view_h: 10,
            pinned_ids: Vec::new(),
            find_query: String::new(),
            find_hits: Vec::new(),
            find_pos: 0,
            find_mode: false,
            slash_sel: 0,
            threads_width: 0,
            reply_target: None,
            overlay: Overlay::None,
            log_scroll: 0,
            help_scroll: 0,
            sticker: StickerState::default(),
            prompt: None,
            confirm: None,
            poll_inflight: false,
            busy: false,
            boot_at: std::time::Instant::now(),
            boot_done: true,
            llm_label: None,
            llm_override: None,
            cached_models: None,
            sidebar: SidebarMode::Normal,
            bg_rx: rx,
            bg_tx: tx,
            background_tasks: std::cell::RefCell::new(Vec::new()),
            local_reset_pending: false,
            reset_generation: 0,
        };
        app.handle_key(KeyCode::Char('j'), KeyModifiers::NONE);
        app.handle_key(KeyCode::Char('k'), KeyModifiers::NONE);
        assert_eq!(app.search, "jk");
        app.search.clear();
        app.search_mode = false;
        app.confirm = Some(ConfirmAction {
            question: "Xoá tin nhắn này?".into(),
            detail: "Không thể hoàn tác.".into(),
            kind: ConfirmKind::DeleteMessage,
            thread_id: String::new(),
            msg_id: String::new(),
        });
        let backend = ratatui::backend::TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| ui_draw(f, &mut app)).unwrap();
        let screen: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert!(
            screen.contains("[y/Enter]"),
            "confirm footer clipped at 80x24"
        );
    }
    #[test]
    fn logout_without_an_account_reports_why_no_cleanup_was_started() {
        let mut session = Session::new(false, false, false).unwrap();
        let mut app = TuiApp::new(&mut session, Vec::new());
        app.run_confirm(ConfirmAction {
            question: String::new(),
            detail: String::new(),
            kind: ConfirmKind::Logout,
            thread_id: String::new(),
            msg_id: String::new(),
        });
        assert!(!app.local_reset_pending);
        assert!(app.status.contains("đăng nhập lại"));
    }

    #[tokio::test]
    async fn failed_logout_keeps_its_identity_until_cleanup_can_be_retried() {
        let root = std::env::temp_dir().join(format!(
            "ctdozlite-logout-retry-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(root.join("accounts/account-a.json")).unwrap();
        std::fs::write(root.join("session.json"), b"synthetic test fixture").unwrap();
        let mut session = Session::new(false, false, false).unwrap();
        let mut app = TuiApp::new(&mut session, Vec::new());
        app.session.login = Some(crate::session::LoginInfo {
            uin: "account-a".into(),
            ..Default::default()
        });
        let action = || ConfirmAction {
            question: String::new(),
            detail: String::new(),
            kind: ConfirmKind::Logout,
            thread_id: String::new(),
            msg_id: String::new(),
        };
        app.run_confirm_in(action(), &root);
        let kept_until_completion = app.account_uin().is_some();
        wait_for_test_reset(&mut app).await;
        let can_retry = app.account_uin().as_deref() == Some("account-a");
        let error_shown = app.status.contains("Không thể xoá");
        let credentials_remain = root.join("session.json").is_file();
        std::fs::remove_dir(root.join("accounts/account-a.json")).unwrap();
        app.run_confirm_in(action(), &root);
        let retry_started = app.local_reset_pending;
        wait_for_test_reset(&mut app).await;
        let cleanup_finished = app.session.login.is_none() && !root.join("session.json").exists();
        drop(app);
        std::fs::remove_dir_all(root).unwrap();
        assert!(
            kept_until_completion,
            "memory logout must follow successful disk cleanup"
        );
        assert!(can_retry && error_shown && credentials_remain);
        assert!(retry_started && cleanup_finished);
    }

    #[tokio::test]
    async fn committed_wipe_discards_old_messages_even_if_cache_cleanup_fails() {
        let root = std::env::temp_dir().join(format!(
            "ctdozlite-tui-wipe-cache-failure-{}-{}",
            std::process::id(),
            unix_now_ms()
        ));
        let cache = root.join("accounts/user-a_threads.json");
        std::fs::create_dir_all(&cache).unwrap();
        let mut store = crate::store::MessageStore::open_account_in(&root, "user-a").unwrap();
        let threads = vec![Thread {
            id: "thread-a".into(),
            preview: "Pre-wipe history".into(),
            messages: vec![ChatMessage {
                id: "msg-a".into(),
                text: "Pre-wipe history".into(),
                ts: 1,
                ..Default::default()
            }],
            ..Default::default()
        }];
        crate::store::persist_threads(&mut store, &threads).unwrap();
        let mut session = Session::new(false, false, false).unwrap();
        let mut app = TuiApp::new(&mut session, threads);
        app.session.login = Some(crate::session::LoginInfo {
            uin: "user-a".into(),
            ..Default::default()
        });
        app.store = Some(store);
        let action = || ConfirmAction {
            question: String::new(),
            detail: String::new(),
            kind: ConfirmKind::WipeLocalData,
            thread_id: String::new(),
            msg_id: String::new(),
        };
        app.run_confirm_in(action(), &root);
        wait_for_test_reset(&mut app).await;
        let cleanup_failed = app.status.contains("bộ nhớ đệm");
        let preview_cleared = app.threads[0].preview.is_empty();
        let store = crate::store::MessageStore::open_account_in(&root, "user-a").unwrap();
        assert!(store.messages_for("thread-a", 10).unwrap().is_empty());
        app.store = Some(store);
        app.persist_thread_by_id("thread-a");
        let history_stayed_empty = app
            .store
            .as_ref()
            .unwrap()
            .messages_for("thread-a", 10)
            .unwrap()
            .is_empty();

        std::fs::remove_dir(&cache).unwrap();
        std::fs::write(&cache, b"[]").unwrap();
        app.run_confirm_in(action(), &root);
        wait_for_test_reset(&mut app).await;
        let cache_removed = !cache.exists();
        drop(app);
        std::fs::remove_dir_all(root).unwrap();
        assert!(
            history_stayed_empty,
            "a new snapshot restored wiped history"
        );
        assert!(preview_cleared && cleanup_failed && cache_removed);
    }

    #[tokio::test]
    async fn summary_task_is_tracked_before_it_can_run() {
        let mut session = Session::new(false, false, false).unwrap();
        let mut app = TuiApp::new(
            &mut session,
            vec![Thread {
                id: "thread-a".into(),
                ..Default::default()
            }],
        );
        assert!(app.handle_slash("/sum"));
        let tasks = app.background_tasks.get_mut();
        assert_eq!(tasks.len(), 1);
        // The current-thread runtime has not polled the command yet.
        tasks[0].abort();
    }

    #[test]
    fn completion_from_before_reset_cannot_restore_console_output() {
        let mut session = Session::new(false, false, false).unwrap();
        let mut app = TuiApp::new(
            &mut session,
            vec![Thread {
                id: "thread-a".into(),
                ..Default::default()
            }],
        );
        app.session.login = Some(crate::session::LoginInfo {
            uin: "user-a".into(),
            ..Default::default()
        });
        app.store = Some(crate::store::MessageStore::open(":memory:").unwrap());
        let finish_old_command = app.console_completion("thread-a".into());
        app.reset_generation += 1;
        finish_old_command("Pre-wipe summary".into());
        app.check_background_events();
        assert!(app.threads[0].messages.is_empty());

        app.console_completion("thread-a".into())("New summary".into());
        app.check_background_events();
        assert_eq!(app.threads[0].messages[0].text, "New summary");
    }

    /// Drive the event queue until the asynchronous reset is reported to the terminal state.
    ///
    /// # Panics
    /// Panics if reset has not finished within three seconds.
    async fn wait_for_test_reset(app: &mut TuiApp<'_>) {
        tokio::time::timeout(Duration::from_secs(3), async {
            while app.local_reset_pending {
                app.check_background_events();
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap();
    }


}

#[cfg(test)]
use super::*;

#[cfg(test)]
mod tests {
    use super::*;

    fn pending_test_call() -> PureRustCallState {
        PureRustCallState {
            call_id: 1,
            thread_id: "thread-1".into(),
            partner_id: "peer-1".into(),
            partner_name: "Test".into(),
            is_video: true,
            cam_enabled: false,
            is_group: false,
            is_caller: true,
            is_connected: false,
            started_at: std::time::Instant::now(),
            sess_id: String::new(),
            rtp_ip: String::new(),
            rtcp_ip: String::new(),
            extend_data: String::new(),
            from_uid_u32: 1,
            partner_uid_u32: 2,
            relay_token: 0,
            group_id_u32: 0,
            group_host_call: String::new(),
            group_partners_str: String::new(),
            group_pending_uids: Vec::new(),
            group_active_uids: Vec::new(),
            server_tokens: BTreeMap::new(),
            udp_rtp_sock: None,
            udp_rtcp_sock: None,
            keepalive_abort: None,
            audio: None,
            media: None,
            extra_legs: Vec::new(),
            invite_payload: Value::Null,
            ringing_sent: false,
        }
    }

    #[test]
    /// Reject delayed answers for a replacement invite or an obsolete account.
    fn pending_answer_requires_same_call_and_current_account() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let root = crate::gui::GuiTx::new(tx, eframe::egui::Context::default());
        let events = root.scoped();
        let mut incoming = pending_test_call();
        incoming.is_caller = false;
        let identity = (incoming.call_id, incoming.started_at);
        assert!(incoming.matches_pending_answer(identity, events.is_current()));
        incoming.started_at += std::time::Duration::from_secs(1);
        assert!(!incoming.matches_pending_answer(identity, events.is_current()));
        incoming.started_at = identity.1;
        root.advance_account();
        assert!(!incoming.matches_pending_answer(identity, events.is_current()));
    }

    #[tokio::test]
    async fn late_dial_is_rejected_after_account_change_and_its_keepalive_stops() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let root = crate::gui::GuiTx::new(tx, eframe::egui::Context::default());
        let departing = root.scoped();
        let (abort, mut stopped) = tokio::sync::watch::channel(false);
        let mut state = pending_test_call();
        state.keepalive_abort = Some(abort);
        root.advance_account();
        let active = Mutex::new(None);
        let epoch = std::sync::atomic::AtomicU64::new(0);
        let rejected = try_install_dialed_call(&active, || departing.is_current(), &epoch, 0, state).await;
        assert!(active.lock().await.is_none());
        assert!(rejected.is_some());
        drop(rejected);
        stopped.changed().await.unwrap();
        assert!(*stopped.borrow());
    }

    #[tokio::test]
    async fn late_dial_cannot_replace_an_existing_call() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let events = crate::gui::GuiTx::new(tx, eframe::egui::Context::default()).scoped();
        let mut existing = pending_test_call();
        existing.call_id = 9;
        let active = Mutex::new(Some(existing));
        let epoch = std::sync::atomic::AtomicU64::new(0);
        let rejected =
            try_install_dialed_call(&active, || events.is_current(), &epoch, 0, pending_test_call()).await;
        assert_eq!(active.lock().await.as_ref().unwrap().call_id, 9);
        assert!(rejected.is_some());
    }

    #[tokio::test]
    async fn cancelled_dial_cannot_install_even_when_the_account_is_unchanged() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let events = crate::gui::GuiTx::new(tx, eframe::egui::Context::default()).scoped();
        let epoch = std::sync::atomic::AtomicU64::new(2);
        let active = Mutex::new(None);
        assert!(
            try_install_dialed_call(&active, || events.is_current(), &epoch, 1, pending_test_call())
                .await
                .is_some()
        );
        assert!(active.lock().await.is_none());
    }

    #[test]
    fn orphaned_dial_uses_existing_direct_and_group_cancel_payloads() {
        let mut state = pending_test_call();
        assert_eq!(
            pending_dial_cancel_signals(&state),
            vec![(405, json!({"toId":"peer-1","callId":1,"callType":3}))]
        );
        state.is_group = true;
        state.thread_id = "group_42".into();
        state.group_host_call = "17".into();
        state.group_partners_str = "[\"peer-1\"]".into();
        assert_eq!(
            pending_dial_cancel_signals(&state),
            vec![(
                12437,
                json!({
                    "calleeId":17,"callId":1,"callType":1,"hostCall":17,"data":"",
                    "partners":"[\"peer-1\"]","groupId":"42"
                })
            )]
        );
    }

    #[test]
    /// Verify per-member fallback sends direct cancellation for audio and video.
    fn fallback_group_dial_cancels_primary_as_a_direct_leg() {
        for is_video in [false, true] {
            let mut state = pending_test_call();
            state.is_group = true;
            state.is_video = is_video;
            state.thread_id = "group_42".into();
            assert!(!state.uses_group_protocol());
            assert_eq!(
                pending_dial_cancel_signals(&state),
                vec![(
                    405,
                    json!({"toId":"peer-1","callId":1,"callType":if is_video { 3 } else { 1 }})
                )],
            );
        }
    }

    #[test]
    fn queued_call_action_retains_its_originating_account() {
        let (cmd_tx, mut receiver) = mpsc::unbounded_channel();
        let bridge = CallBridge {
            cmd_tx,
            account_context: None,
        };
        let (event_tx, _events) = std::sync::mpsc::channel();
        let events = crate::gui::GuiTx::new(event_tx, eframe::egui::Context::default()).scoped();
        let mut original = Session::new(false, false, false).unwrap();
        original.zpw_sek = Some("fake-account-a".into());
        bridge
            .for_account(CallAccountContext::new(original.clone(), events))
            .make_call("thread-a", "Test", None, true, false);
        original.zpw_sek = Some("fake-account-b".into());
        let CallEngineCmd::AccountCommand(context) = receiver.try_recv().unwrap() else {
            panic!("user call actions must retain their account context");
        };
        let (context, command) = *context;
        assert_eq!(context.session.zpw_sek.as_deref(), Some("fake-account-a"));
        assert_eq!(original.zpw_sek.as_deref(), Some("fake-account-b"));
        assert!(
            matches!(command, CallEngineCmd::MakeCall { partner_id, .. } if partner_id == "thread-a")
        );
    }

    #[test]
    fn queued_account_hangup_keeps_departing_session_and_event_generation() {
        let (cmd_tx, mut rx) = mpsc::unbounded_channel();
        let bridge = CallBridge {
            cmd_tx,
            account_context: None,
        };
        let (event_tx, _events) = std::sync::mpsc::channel();
        let root = crate::gui::GuiTx::new(event_tx, eframe::egui::Context::default());
        let mut session = Session::new(false, false, false).unwrap();
        session.zpw_sek = Some("fake-departing-session".into());
        bridge.end_call_for_account(CallAccountContext::new(session.clone(), root.scoped()));
        session.logout();
        root.advance_account();
        let CallEngineCmd::EndCall {
            context: Some(context),
        } = rx.try_recv().unwrap()
        else {
            panic!("hangup must retain its originating account");
        };
        let context = *context;
        assert_eq!(context.session.zpw_sek.as_deref(), Some("fake-departing-session"));
        assert!(session.zpw_sek.is_none());
        assert!(!context.events.is_current());
    }

}

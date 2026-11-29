#[cfg(test)]
use super::*;


#[cfg(test)]
mod account_task_tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    struct RestoreWorkingDirectory {
        original: std::path::PathBuf,
        temp: std::path::PathBuf,
    }

    impl Drop for RestoreWorkingDirectory {
        fn drop(&mut self) {
            let _ = std::env::set_current_dir(&self.original);
            let _ = std::fs::remove_dir_all(&self.temp);
        }
    }

    #[tokio::test]
    async fn replacement_login_invalidates_expired_account_completions() {
        let session = Session::new(false, false, false).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let root = GuiTx::new(tx, egui::Context::default());
        let departing = root.scoped();
        let bridge = crate::call::CallBridge::spawn(
            std::sync::Arc::new(tokio::sync::Mutex::new(session.clone())),
            root.clone(),
            egui::Context::default(),
        )
        .for_account(crate::call::CallAccountContext::new(session, departing.clone()));
        let current = authentication_events(&WorkerCmd::RequestQr, departing.clone(), &bridge);
        assert!(!departing.is_current());
        assert!(current.is_current());
        assert!(matches!(
            rx.try_recv().unwrap().for_current_account(),
            Some(GuiEvent::AuthenticationRestarted)
        ));
    }

    #[test]
    fn explicit_logout_keeps_the_owner_after_runtime_session_expiration() {
        let session = Session::new(false, false, false).unwrap();
        let logout = QueuedWorkerCommand {
            command: WorkerCmd::Logout,
            origin_uin: Some("account-a".into()),
            origin_events: None,
        };
        assert!(logout.accepts_account(""));
        assert!(!logout.accepts_account("account-b"));
        assert_eq!(departing_account_uin(&session, "account-a"), "account-a");
    }

    #[tokio::test]
    async fn locked_login_session_does_not_block_app_wide_commands() {
        let live = std::sync::Arc::new(tokio::sync::Mutex::new(
            Session::new(false, false, false).unwrap(),
        ));
        let held = live.lock().await;
        assert!(try_command_snapshot(&WorkerCmd::RefreshThreads, &live).is_none());
        assert!(matches!(
            try_command_snapshot(&WorkerCmd::CheckForUpdates { silent: true }, &live),
            Some(None)
        ));
        drop(held);
        assert!(matches!(
            try_command_snapshot(&WorkerCmd::RefreshThreads, &live),
            Some(Some(_))
        ));
    }

    #[tokio::test]
    async fn priority_commands_bypass_deferred_actions_without_reordering_them() {
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        let mut deferred = std::collections::VecDeque::from([QueuedWorkerCommand {
            command: WorkerCmd::RefreshThreads,
            origin_uin: None,
            origin_events: None,
        }]);
        sender
            .send(QueuedWorkerCommand {
                command: WorkerCmd::RefreshThreadsManual,
                origin_uin: None,
                origin_events: None,
            })
            .unwrap();
        sender
            .send(QueuedWorkerCommand {
                command: WorkerCmd::CheckForUpdates { silent: true },
                origin_uin: None,
                origin_events: None,
            })
            .unwrap();
        let priority = tokio::time::timeout(
            Duration::from_millis(500),
            next_worker_command(&mut receiver, &mut deferred),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(matches!(
            priority.command,
            WorkerCmd::CheckForUpdates { .. }
        ));
        sender
            .send(QueuedWorkerCommand {
                command: WorkerCmd::Logout,
                origin_uin: None,
                origin_events: None,
            })
            .unwrap();
        assert!(matches!(
            next_worker_command(&mut receiver, &mut deferred)
                .await
                .unwrap()
                .command,
            WorkerCmd::Logout
        ));
        assert!(matches!(
            next_worker_command(&mut receiver, &mut deferred)
                .await
                .unwrap()
                .command,
            WorkerCmd::RefreshThreads
        ));
        assert!(matches!(
            next_worker_command(&mut receiver, &mut deferred)
                .await
                .unwrap()
                .command,
            WorkerCmd::RefreshThreadsManual
        ));
    }

    #[test]
    fn queued_actions_keep_the_visible_account_until_dispatch() {
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        let (events, _events_rx) = std::sync::mpsc::channel();
        let root = GuiTx::new(events, egui::Context::default());
        let tx = WorkerTx::new(sender, "account-a".into(), &root);
        tx.send(WorkerCmd::SendMessage {
            to_id: "thread-a".into(),
            text: "Test".into(),
            is_group: false,
        })
        .unwrap();
        tx.set_visible_account("account-b");
        let old = receiver.try_recv().unwrap();
        assert_eq!(old.origin_uin.as_deref(), Some("account-a"));
        assert!(!old.accepts_account("account-b"));
        tx.send(WorkerCmd::SendMessage {
            to_id: "thread-b".into(),
            text: "Test".into(),
            is_group: false,
        })
        .unwrap();
        assert!(receiver.try_recv().unwrap().accepts_account("account-b"));
        tx.send(WorkerCmd::CheckForUpdates { silent: true })
            .unwrap();
        assert!(receiver.try_recv().unwrap().accepts_account("account-c"));
        tx.send_for_account(WorkerCmd::RefreshThreads, "account-a", &root.scoped())
            .unwrap();
        assert!(!receiver.try_recv().unwrap().accepts_account("account-b"));
        root.advance_account();
        // Until AccountSwitched is rendered, even a matching UIN retains the old UI epoch.
        tx.send(WorkerCmd::RefreshThreads).unwrap();
        let old_view = receiver.try_recv().unwrap();
        assert!(old_view.accepts_account("account-b"));
        assert!(!old_view.origin_is_current());
        tx.set_visible_account("account-b");
        tx.send(WorkerCmd::RefreshThreads).unwrap();
        assert!(receiver.try_recv().unwrap().origin_is_current());
    }

    #[tokio::test]
    /// Check that dispatched chat mutations retain the old account's credentials
    /// after a switch and that the next QR login uses the live session.
    ///
    /// # Panics
    /// Panics if the fixture session or task fails, or a command uses the wrong session.
    async fn dispatched_actions_keep_their_session_after_an_account_switch() {
        let mut snapshot = Session::new(false, false, false).unwrap();
        snapshot.zpw_sek = Some("fake-account-a".into());
        let live = std::sync::Arc::new(tokio::sync::Mutex::new(snapshot.clone()));
        let commands = [
            WorkerCmd::SendMessage {
                to_id: "thread-a".into(),
                text: "Test".into(),
                is_group: false,
            },
            WorkerCmd::SendSticker {
                to_id: "thread-a".into(),
                sticker_id: 1,
                cate_id: 1,
                sticker_type: 1,
                is_group: false,
            },
            WorkerCmd::PinMessage {
                thread_id: "thread-a".into(),
                is_group: false,
                msg: Default::default(),
                pin: true,
                topic_id: String::new(),
            },
        ];
        let captured: Vec<_> = commands
            .iter()
            .map(|command| session_for_command(command, Some(&snapshot), &live))
            .collect();
        live.lock().await.zpw_sek = Some("fake-account-b".into());
        for session in captured {
            let credentials = tokio::spawn(async move { session.lock().await.zpw_sek.clone() })
                .await
                .unwrap();
            assert_eq!(credentials.as_deref(), Some("fake-account-a"));
        }
        assert!(std::sync::Arc::ptr_eq(
            &live,
            &session_for_command(&WorkerCmd::RequestQr, Some(&snapshot), &live)
        ));
    }

    #[test]
    fn departing_tasks_cannot_queue_a_new_login_after_switching_accounts() {
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        let (events, _rx) = std::sync::mpsc::channel();
        let root = GuiTx::new(events, egui::Context::default());
        let tx = WorkerTx::new(sender, "account-b".into(), &root);
        let old = root.scoped();
        root.advance_account();
        tx.send_if_current(WorkerCmd::RequestQr, &old).unwrap();
        assert!(receiver.try_recv().is_err());
    }

    #[test]
    /// Check that dropped background work preserves the transition status while a
    /// dropped user action receives feedback.
    ///
    /// # Panics
    /// Panics if a background command gets a notice or a user action loses its notice.
    fn stale_background_work_is_quiet_but_user_mutations_get_a_notice() {
        let automatic = [
            WorkerCmd::PollMessages {
                known_threads: Vec::new(),
            },
            WorkerCmd::RefreshThreads,
            WorkerCmd::PersistThreads {
                uin: "account-a".into(),
                threads: Vec::new(),
            },
            WorkerCmd::LoadScheduledMessages {
                uin: "account-a".into(),
                notify_sent: false,
            },
        ];
        for command in automatic {
            assert!(command.stale_notice().is_none());
        }
        assert!(WorkerCmd::SendMessage {
            to_id: "peer-1".into(),
            text: "Test".into(),
            is_group: false
        }
        .stale_notice()
        .is_some());
        assert!(WorkerCmd::RefreshThreadsManual.stale_notice().is_some());
    }

    #[tokio::test]
    async fn failed_switch_restores_credentials_and_emits_a_scope_rebind() {
        let mut previous = Session::new(false, false, false).unwrap();
        previous.login = Some(crate::session::LoginInfo {
            uin: "account-a".into(),
            ..Default::default()
        });
        previous.zpw_sek = Some("fake-original-credential".into());
        let live = std::sync::Arc::new(tokio::sync::Mutex::new(previous.clone()));
        let (sender, mut commands) = tokio::sync::mpsc::unbounded_channel();
        let (events, completions) = std::sync::mpsc::channel();
        let root = GuiTx::new(events, egui::Context::default());
        let tx = WorkerTx::new(sender, "account-a".into(), &root);
        tx.send(WorkerCmd::RefreshThreads).unwrap();
        let current = root.advance_account();
        live.lock().await.logout();
        restore_failed_switch(&live, previous, &current, "Test missing profile").await;
        let restored = live.lock().await.clone();
        assert_eq!(
            restored.zpw_sek.as_deref(),
            Some("fake-original-credential")
        );
        assert!(matches!(
            completions.try_recv().unwrap().for_current_account(),
            Some(GuiEvent::AccountSwitchFailed(_))
        ));
        // This is the same rebind performed when the GUI consumes the terminal event.
        assert_eq!(restored.login.unwrap().uin, "account-a");
        tx.rebind_visible_scope();
        assert!(!commands.try_recv().unwrap().origin_is_current());
        tx.send(WorkerCmd::RefreshThreads).unwrap();
        assert!(commands.try_recv().unwrap().origin_is_current());
    }

    #[tokio::test]
    /// Block a write after its async waiter is cancelled to check that the wipe still
    /// waits for the blocking closure to finish.
    ///
    /// # Panics
    /// Panics if the write cannot start or the drain completes before the write exits.
    async fn wipe_waits_for_non_abortable_history_writes() {
        let mut tasks = tokio::task::JoinSet::new();
        let mut writes = tokio::task::JoinSet::new();
        let (started_tx, started_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let finished = std::sync::Arc::new(AtomicBool::new(false));
        let did_finish = finished.clone();
        let result = spawn_history_write(&mut writes, move || -> anyhow::Result<()> {
            started_tx.send(()).unwrap();
            release_rx.recv().unwrap();
            did_finish.store(true, Ordering::SeqCst);
            Ok(())
        });
        tasks.spawn(async move {
            let _ = result.await;
        });
        started_rx.await.unwrap();
        tasks.abort_all();
        while tasks.join_next().await.is_some() {}
        let drain = stop_history_tasks(&mut tasks, &mut writes);
        tokio::pin!(drain);
        assert!(std::future::Future::poll(
            drain.as_mut(),
            &mut std::task::Context::from_waker(std::task::Waker::noop()),
        )
        .is_pending());
        release_tx.send(()).unwrap();
        drain.await;
        assert!(finished.load(Ordering::SeqCst));
    }

    #[test]
    fn work_reset_keeps_queued_old_snapshots_rejected_until_ui_rebinds() {
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        let (events, _) = std::sync::mpsc::channel();
        let root = GuiTx::new(events, egui::Context::default());
        let tx = WorkerTx::new(sender, "account-a".into(), &root);
        tx.send(WorkerCmd::PersistThreads {
            uin: "account-a".into(),
            threads: Vec::new(),
        })
        .unwrap();
        root.advance_work();
        assert!(!receiver.try_recv().unwrap().origin_is_current());
        tx.send(WorkerCmd::RefreshThreads).unwrap();
        assert!(!receiver.try_recv().unwrap().origin_is_current());
        tx.set_visible_account("account-a");
        tx.send(WorkerCmd::RefreshThreads).unwrap();
        assert!(receiver.try_recv().unwrap().origin_is_current());
    }

    #[test]
    fn rejected_queued_voice_removes_recording_and_notifies_the_gui() {
        let recording_dir = std::env::temp_dir().join(format!(
            "ctdozlite-voice-{}",
            crate::param_cipher::random_hex(8)
        ));
        std::fs::create_dir(&recording_dir).unwrap();
        let recording_path = recording_dir.join("voice.mp3");
        std::fs::write(&recording_path, b"sample recording").unwrap();
        let (sender, mut commands) = tokio::sync::mpsc::unbounded_channel();
        let (events, completions) = std::sync::mpsc::channel();
        let root = GuiTx::new(events, egui::Context::default());
        let tx = WorkerTx::new(sender, "account-a".into(), &root);
        tx.send(WorkerCmd::SendVoice {
            to_id: "peer-1".into(),
            is_group: false,
            voice_path: recording_path.clone(),
            voice_dir: Some(recording_dir.clone()),
            mime: "audio/mpeg".into(),
            duration_secs: 1,
        })
        .unwrap();
        root.advance_account();
        let queued = commands.try_recv().unwrap();
        assert!(!queued.origin_is_current());
        queued.reject(&root);
        assert!(!recording_path.exists());
        assert!(!recording_dir.exists());
        assert!(matches!(
            completions.try_recv().unwrap().for_current_account(),
            Some(GuiEvent::StatusUpdate(_))
        ));
    }

    #[tokio::test]
    async fn invalid_add_account_preparation_reports_failure_without_advancing_scope() {
        let (events, completions) = std::sync::mpsc::channel();
        let root = GuiTx::new(events, egui::Context::default());
        let current = root.scoped();
        assert!(!prepare_add_account("../invalid-account", Vec::new(), &current).await);
        assert!(current.is_current());
        assert!(matches!(
            completions.try_recv().unwrap().for_current_account(),
            Some(GuiEvent::AddAccountFailed(_))
        ));
        assert!(completions.try_recv().is_err());
    }

    #[tokio::test]
    async fn add_account_persists_pending_group_notes_before_removing_session() {
        const CHILD_ENV: &str = "CTDOZLITE_ADD_ACCOUNT_DRAFT_TEST_CHILD";
        if std::env::var_os(CHILD_ENV).is_none() {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .arg("add_account_persists_pending_group_notes_before_removing_session")
                .arg("--nocapture")
                .env(CHILD_ENV, "1")
                .status()
                .unwrap();
            assert!(status.success(), "isolated add-account test process failed");
            return;
        }

        let original = std::env::current_dir().unwrap();
        let temp = std::env::temp_dir().join(format!(
            "ctdozlite-add-account-draft-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&temp).unwrap();
        let _cwd = RestoreWorkingDirectory {
            original,
            temp: temp.clone(),
        };
        std::env::set_current_dir(&temp).unwrap();

        let mut session = Session::new(false, false, false).unwrap();
        session.login = Some(crate::session::LoginInfo {
            uin: "account-a".into(),
            ..Default::default()
        });
        session.save_to_file("session.json").unwrap();
        let (tx, _rx) = std::sync::mpsc::channel();
        let events = GuiTx::new(tx, egui::Context::default());

        assert!(
            prepare_add_account(
                "account-a",
                vec![("group-a".into(), "pending group note".into())],
                &events,
            )
            .await
        );
        assert!(!std::path::Path::new("session.json").exists());
        assert!(std::path::Path::new("accounts/account-a.json").is_file());
        let store = crate::store::MessageStore::open_account("account-a").unwrap();
        assert_eq!(store.get_group_note("group-a"), "pending group note");
    }

    #[tokio::test]
    async fn wipe_waits_for_a_sync_write_submitted_by_a_running_account_task() {
        let mut tasks = tokio::task::JoinSet::new();
        let mut writes = tokio::task::JoinSet::new();
        let writer = ScopedHistoryWriter::new(&mut writes);
        let (started_tx, started_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let (finished_tx, mut finished_rx) = tokio::sync::oneshot::channel();
        tasks.spawn(async move {
            writer.write(move || {
                started_tx.send(()).unwrap();
                release_rx.recv().unwrap();
                finished_tx.send(()).unwrap();
                Ok(())
            }).await.unwrap();
        });
        started_rx.await.unwrap();
        tasks.abort_all();
        while tasks.join_next().await.is_some() {}
        let drain = stop_history_tasks(&mut tasks, &mut writes);
        tokio::pin!(drain);
        assert!(std::future::Future::poll(
            drain.as_mut(),
            &mut std::task::Context::from_waker(std::task::Waker::noop()),
        )
        .is_pending());
        release_tx.send(()).unwrap();
        drain.await;
        assert_eq!(finished_rx.try_recv(), Ok(()));
    }

    /// Exercise cancellation both before and after the task starts so the running
    /// guard is released even if the task never reaches its first poll.
    ///
    /// # Panics
    /// Panics if the task cannot signal startup or cancellation leaves the guard set.
    #[tokio::test]
    async fn running_permit_resets_after_task_cancellation() {
        static RUNNING: AtomicBool = AtomicBool::new(false);
        for wait_for_start in [false, true] {
            RUNNING.store(true, Ordering::SeqCst);
            let permit = RunningPermit(&RUNNING);
            let (started_tx, started_rx) = tokio::sync::oneshot::channel();
            let mut tasks = tokio::task::JoinSet::new();
            tasks.spawn(async move {
                let _permit = permit;
                let _ = started_tx.send(());
                std::future::pending::<()>().await;
            });
            if wait_for_start {
                started_rx.await.unwrap();
            }
            tasks.abort_all();
            while tasks.join_next().await.is_some() {}
            assert!(!RUNNING.load(Ordering::SeqCst));
        }
    }
}

#[path = "../src/gui/worker/running_permit.rs"]
mod running_permit;

use running_permit::RunningPermit;
    use std::sync::atomic::{AtomicBool, Ordering};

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

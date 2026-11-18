#[path = "../src/gui/worker/running_permit.rs"]
mod running_permit;

use running_permit::RunningPermit;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[tokio::test]
    /// Exercise cancellation both before and after the task starts so the running
    /// guard is released even if the task never reaches its first poll.
    ///
    /// # Panics
    /// Panics if the task cannot signal startup or cancellation leaves the guard set.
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

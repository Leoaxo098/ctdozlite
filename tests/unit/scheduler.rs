#[cfg(test)]
use super::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abandoned_delivery_recovery_requires_exclusive_worker_ownership() {
        let root = std::env::temp_dir().join(format!(
            "ctdozlite-scheduler-recovery-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("history.db");
        let db = path.to_str().unwrap();
        let now = 1_762_000_000;
        let item = schedule_message(db, "thread-1", "Test", false, "Test", now + 60, now).unwrap();
        let worker = DeliveryWorker::start(db).unwrap();
        assert_eq!(worker.claim_due(now + 60).unwrap().len(), 1);
        assert!(DeliveryWorker::start(db).is_err());
        // Ordinary history reads and scheduler reads must not reset an active send.
        drop(crate::store::MessageStore::open(db).unwrap());
        assert_eq!(
            list_pending_scheduled(db, None).unwrap()[0].status,
            "sending"
        );
        let pending =
            schedule_message(db, "thread-2", "Test", false, "Pending", now + 120, now).unwrap();
        let failed =
            schedule_message(db, "thread-3", "Test", false, "Failed", now + 120, now).unwrap();
        mark_scheduled_failed(db, failed.id, "Existing failure").unwrap();
        drop(worker);
        let worker = DeliveryWorker::start(db).unwrap();
        let rows = list_pending_scheduled(db, None).unwrap();
        let recovered = rows.iter().find(|row| row.id == item.id).unwrap();
        assert_eq!(recovered.status, "failed");
        assert!(recovered.error_msg.contains("có thể đã được gửi"));
        assert_eq!(
            rows.iter().find(|row| row.id == pending.id).unwrap().status,
            "pending"
        );
        assert_eq!(
            rows.iter()
                .find(|row| row.id == failed.id)
                .unwrap()
                .error_msg,
            "Existing failure"
        );
        assert!(
            worker.claim_due(now + 60).unwrap().is_empty(),
            "ambiguous deliveries must never retry automatically"
        );
        drop(worker);
        std::fs::remove_dir_all(root).unwrap();
    }

}

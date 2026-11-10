use zalo_rust::scheduler::*;


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn send_now_and_cancel_cannot_duplicate_a_claimed_schedule() {
        let root = std::env::temp_dir().join(format!(
            "ctdozlite-send-now-{}-{}",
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
        assert!(send_scheduled_now(db, item.id, now).unwrap());
        let due = claim_due_scheduled_messages(db, now).unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].id, item.id);
        assert!(!send_scheduled_now(db, item.id, now).unwrap());
        assert!(!cancel_scheduled_message(db, item.id).unwrap());
        assert!(claim_due_scheduled_messages(db, now + 60)
            .unwrap()
            .is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn presets_and_custom_input_parsing_produce_future_timestamps() {
        let now = 1_762_000_000_i64;
        assert_eq!(
            compute_preset_timestamp(now, SchedulePreset::In15Minutes),
            now + 900
        );
        assert_eq!(
            compute_preset_timestamp(now, SchedulePreset::In1Hour),
            now + 3600
        );
        assert!(compute_preset_timestamp(now, SchedulePreset::Today18h) > now);
        assert!(compute_preset_timestamp(now, SchedulePreset::Tomorrow08h) > now);

        assert_eq!(
            parse_custom_schedule_input("+30m", now).unwrap(),
            now + 1800
        );
        assert_eq!(parse_custom_schedule_input("+2h", now).unwrap(), now + 7200);
        assert!(parse_custom_schedule_input("08:30", now).unwrap() > now);
        assert!(parse_custom_schedule_input("-5m", now).is_err());
    }

    #[test]
    fn schedule_lifecycle_create_edit_claim_and_cancel() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("ctdozlite-sched-{nonce}.db"));
        let db = path.to_str().unwrap();

        let now = 1_762_000_000_i64;
        let m1 = schedule_message(
            db,
            "u_100",
            "Nguyễn Văn A",
            false,
            "Báo cáo tiến độ sáng mai",
            now + 600,
            now,
        )
        .unwrap();
        let m2 = schedule_message(
            db,
            "g_200",
            "Nhóm Dự Án",
            true,
            "Họp lúc 9h",
            now + 1200,
            now,
        )
        .unwrap();

        let pending = list_pending_scheduled(db, None).unwrap();
        assert_eq!(pending.len(), 2);

        // Edit m1 text and time
        assert!(update_scheduled_message(db, m1.id, "Báo cáo đã cập nhật", now + 300).unwrap());
        let thread_pending = list_pending_scheduled(db, Some("u_100")).unwrap();
        assert_eq!(thread_pending.len(), 1);
        assert_eq!(thread_pending[0].text, "Báo cáo đã cập nhật");
        assert_eq!(thread_pending[0].deliver_at, now + 300);

        // Cancel m2
        assert!(cancel_scheduled_message(db, m2.id).unwrap());
        assert_eq!(list_pending_scheduled(db, None).unwrap().len(), 1);

        // Not due yet at now + 100
        assert!(claim_due_scheduled_messages(db, now + 100)
            .unwrap()
            .is_empty());

        // Due at now + 300
        let due = claim_due_scheduled_messages(db, now + 300).unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].id, m1.id);

        mark_scheduled_sent(db, m1.id).unwrap();
        assert!(list_pending_scheduled(db, None).unwrap().is_empty());

        let _ = std::fs::remove_file(&path);
    }
    #[test]
    fn reminder_time_labels_relative_and_past() {
        let now = 1_762_000_000_i64;
        let lbl15 = format_reminder_time(now + 900, now);
        assert!(lbl15.contains("15 phút nữa"), "{lbl15}");
        let lbl2h = format_reminder_time(now + 7500, now);
        assert!(lbl2h.contains("2 giờ"), "{lbl2h}");
        let past = format_reminder_time(now - 10, now);
        assert!(past.contains("tới hạn"), "{past}");
    }
}

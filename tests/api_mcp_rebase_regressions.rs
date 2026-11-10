#![allow(dead_code)]
pub use zalo_rust::{chat, data_dir, login, scheduler, session, store, thread_script};

mod implementation {
    include!("../src/api_mcp.rs");
    mod tests {
    use super::*;

    #[tokio::test]
    async fn logged_out_api_does_not_read_legacy_account_history() {
        let session = Arc::new(Mutex::new(Session::new(false, false, false).unwrap()));
        let (is_error, response) =
            execute_tool_call(&session, "zalo_list_threads", &json!({}), "zalo_history.db", &None).await;
        assert!(is_error);
        assert_eq!(response["error"], "Chưa đăng nhập phiên Zalo");
    }

    #[tokio::test]
    async fn logged_out_rest_and_mcp_cannot_schedule_into_a_discarded_database() {
        let session = Arc::new(Mutex::new(Session::new(false, false, false).unwrap()));
        let args = json!({"to_id":"thread-1", "text":"Test", "when":"+30m"});
        let (status, response) = handle_rest_request(
            &session,
            "POST",
            "/api/v1/messages/schedule",
            &args.to_string(),
            "zalo_history.db",
        )
        .await;
        assert_eq!(status, 400);
        assert!(response.get("error").is_some());
        let response = handle_mcp_request(
            &session,
            &json!({"jsonrpc":"2.0", "id":1,
            "method":"tools/call", "params":{"name":"zalo_schedule_message", "arguments":args}}),
            "zalo_history.db",
        )
        .await
        .unwrap();
        assert_eq!(response["result"]["isError"], true);
    }

    #[test]
    fn autoreply_rules_match_contains_exact_prefix_and_scope() {
        let rules = vec![
            AutoReplyRule {
                id: "r1".into(),
                keyword: "báo giá".into(),
                match_mode: "contains".into(),
                reply_text: "Cảm ơn bạn, mình sẽ gửi báo giá ngay.".into(),
                enabled: true,
                scope: "direct".into(),
            },
            AutoReplyRule {
                id: "r2".into(),
                keyword: "/ping".into(),
                match_mode: "prefix".into(),
                reply_text: "Pong từ ctdozlite!".into(),
                enabled: true,
                scope: "all".into(),
            },
        ];

        assert!(match_autoreply_rule(&rules, "Cho mình xin BÁO GIÁ nhé", false).is_some());
        // Scope is `direct`, so group messages do not trigger r1
        assert!(match_autoreply_rule(&rules, "Cho mình xin báo giá nhé", true).is_none());
        // r2 has scope `all` and prefix `/ping`
        let hit = match_autoreply_rule(&rules, "/ping server", true).unwrap();
        assert_eq!(hit.id, "r2");
    }

    #[tokio::test]
    async fn bound_thread_gate_rejects_foreign_thread() {
        // check_thread_bound: matching / missing / foreign
        assert!(check_thread_bound(&Some("t1".into()), "zalo_get_messages", Some("t1")).is_none());
        assert!(check_thread_bound(&None, "zalo_get_messages", Some("tX")).is_none());
        let rej = check_thread_bound(&Some("t1".into()), "zalo_send_message", Some("t2"))
            .expect("foreign thread must be rejected");
        assert!(rej.0);
        assert!(rej.1["error"].as_str().unwrap().contains("wrong_thread"));
        // search/autoreply-mutations rejected wholesale in bound mode even without a tid
        let rej2 = check_thread_bound(&Some("t1".into()), "zalo_search_messages", None)
            .expect("missing tid must be rejected");
        assert!(rej2.1["error"].as_str().unwrap().contains("wrong_thread"));
    }

    #[tokio::test]
    async fn mcp_and_rest_handlers_expose_tools_search_and_schedule() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let db_file = std::env::temp_dir().join(format!("ctdozlite-mcp-test-{nonce}.db"));
        let db_path = db_file.to_str().unwrap();

        {
            let mut store = MessageStore::open(db_path).unwrap();
            store
                .upsert_message(&store::StoredMessage {
                    msg_id: "m_mcp_1".into(),
                    thread_id: "t_mcp".into(),
                    sender_id: "u1".into(),
                    sender_name: "Alice".into(),
                    text: "Tích hợp MCP và REST API thành công".into(),
                    msg_type: "chat.text".into(),
                    ts: 123456,
                    is_outgoing: false,
                    raw_json: String::new(),
                })
                .unwrap();
        }

        let session = Arc::new(Mutex::new(Session::new(false, false, false).unwrap()));

        // 1. MCP initialize
        let init_resp = handle_mcp_request(
            &session,
            &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize" }),
            db_path,
        )
        .await
        .unwrap();
        assert_eq!(init_resp["result"]["serverInfo"]["name"], "ctdozlite-mcp");

        // 2. MCP tools/list
        let tools_resp = handle_mcp_request(
            &session,
            &json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
            db_path,
        )
        .await
        .unwrap();
        let tools = tools_resp["result"]["tools"].as_array().unwrap();
        assert!(tools.iter().any(|t| t["name"] == "zalo_search_messages"));
        assert!(tools.iter().any(|t| t["name"] == "zalo_schedule_message"));

        // 3. REST search
        let (status, search_val) =
            handle_rest_request(&session, "GET", "/api/v1/search?q=MCP", "", db_path).await;
        assert_eq!(status, 200);
        assert_eq!(search_val["results"].as_array().unwrap().len(), 1);

        // 4. REST schedule message
        let (sched_status, sched_val) = handle_rest_request(
            &session,
            "POST",
            "/api/v1/messages/schedule",
            &json!({
                "to_id": "t_mcp",
                "thread_name": "Alice",
                "text": "Tin nhắn hẹn giờ qua REST API",
                "when": "+30m"
            })
            .to_string(),
            db_path,
        )
        .await;
        assert_eq!(sched_status, 200);
        assert_eq!(sched_val["ok"], true);

        let _ = std::fs::remove_file(&db_file);
    }
}
}

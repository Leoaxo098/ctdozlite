#[cfg(test)]
use super::*;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn banner_gate_uses_server_seq_not_ts() {
        // Ids and ts from a live 610_1 replay (2026-11-15): seq order differs from ts order.
        let ev = |id: &str, ts: i64| ReactionEvent {
            event_id: id.into(),
            ts,
            r_type: 5,
            ..Default::default()
        };
        let a = ev("8492232107943", 1794750560261);
        let b = ev("8492232109138", 1794750560188);
        let mut state = BannerMark::default();
        assert!(!state.is_done(&a), "first run: nothing suppressed");
        state.record(banner_seq(&a).unwrap(), true);
        state.record(banner_seq(&b).unwrap(), true);
        assert_eq!(state.mark, 8492232109138);
        assert!(state.is_done(&a) && state.is_done(&b));
        assert!(!state.is_done(&ev("8492421889729", 1794753880382)));
        assert!(
            !state.is_done(&ev("", 0)),
            "no numeric id: never suppressed"
        );
    }

    #[test]
    fn older_banner_save_never_replaces_a_newer_one() {
        let mut written = std::collections::HashMap::new();
        assert!(claim_banner_write(&mut written, "a", 2));
        assert!(
            !claim_banner_write(&mut written, "a", 1),
            "late older writer is dropped"
        );
        assert!(!claim_banner_write(&mut written, "a", 2));
        assert!(
            claim_banner_write(&mut written, "b", 1),
            "generations are per account"
        );
        let (g1, g2) = (next_banner_save_generation(), next_banner_save_generation());
        assert!(g2 > g1);
    }

    #[test]
    fn unresolved_reaction_stays_eligible_until_its_message_loads() {
        let ev = |id: &str| ReactionEvent {
            event_id: id.into(),
            r_type: 5,
            ..Default::default()
        };
        let (early, later) = (ev("100"), ev("200"));
        let mut state = BannerMark::default();
        // Batch 1: `early` targets a message not loaded yet; `later` is bannered.
        state.record(100, false);
        state.record(200, true);
        assert_eq!(state.mark, 200);
        assert!(
            state.is_done(&later),
            "a newer resolved event must not re-banner"
        );
        assert!(!state.is_done(&early), "the unresolved one stays eligible");
        // Next replay: the message is loaded, so `early` resolves and leaves pending.
        state.record(100, true);
        assert!(state.is_done(&early) && state.pending.is_empty());

        for seq in 1..=(MAX_PENDING_BANNERS as u64 + 5) {
            state.record(1_000 + seq, false);
        }
        assert_eq!(state.pending.len(), MAX_PENDING_BANNERS);
        assert!(
            !state.pending.contains(&1_001),
            "oldest pending ids are dropped"
        );
    }

    #[test]
    /// Verify that a delayed snapshot absorbs covered queued events and counts only the new one.
    fn late_snapshot_reconciles_queued_replay_before_adding_a_new_event() {
        let replay = parse_reaction_events(&wire_frame(&["1", "2", "3", "4", "5"])["data"]);
        let new = parse_reaction_events(&wire_frame(&["6"])["data"]);
        let mut inbox = ReactionInbox::default();
        inbox.ingest(&replay, &mut []);
        inbox.ingest(&new, &mut []);
        let mut message = crate::chat::ChatMessage {
            id: "8460448471161".into(),
            reaction_summaries: parse_reactions(&json!({"reactions":{"0":{"20":10}}})),
            ..Default::default()
        };
        for event in &replay {
            message
                .reaction_versions
                .entry(event.sender_id.clone())
                .or_default()
                .cover(event);
        }
        let mut loaded = vec![message];
        inbox.ingest(&[], &mut loaded);
        assert_eq!(total_count(&loaded[0].reaction_summaries), 11);
        inbox.ingest(&replay, &mut loaded);
        inbox.ingest(&new, &mut loaded);
        assert_eq!(total_count(&loaded[0].reaction_summaries), 11);
    }

    /// Shape captured from the live socket (`cmd=610`): sender is `uidFrom:"0"` (the account itself),
    /// every event has its own `msgId`. Replaying the same frame must never add to the count.
    fn wire_frame(ids: &[&str]) -> Value {
        let reacts: Vec<Value> = ids
            .iter()
            .map(|id| {
                json!({
                    "actionId": id, "cliMsgId": format!("c{id}"), "idTo": "7602591761395115371",
                    "msgId": id, "msgType": "chat.reaction", "ts": "1793984355844", "ttl": 0,
                    "uidFrom": "0",
                    "content": "{\"rIcon\":\":-h\",\"rMsg\":[{\"cMsgID\":1793984341063,\"gMsgID\":\"8460448471161\",\"msgType\":5}],\"rType\":20,\"source\":6}"
                })
            })
            .collect();
        json!({"data": {"reacts": reacts, "reactGroups": []}})
    }

    #[test]
    fn replayed_wire_frames_do_not_inflate_the_count() {
        let ids: Vec<String> = (0..18).map(|i| format!("84604{i:08}")).collect();
        let id_refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        let frame = wire_frame(&id_refs);
        let events = parse_reaction_events(&frame["data"]);
        assert_eq!(events.len(), 18);

        let mut msg = crate::chat::ChatMessage {
            id: "8460448471161".into(),
            ..Default::default()
        };
        for _ in 0..3 {
            for ev in &events {
                msg.apply_reaction(ev);
            }
        }
        let total: u64 = msg.reaction_summaries.iter().map(|s| s.count).sum();
        assert_eq!(total, 18, "same 18 events replayed 3x must still total 18");
        assert_eq!(msg.reaction_summaries.len(), 1);
    }

    #[test]
    fn a_new_event_id_adds_exactly_one() {
        let frame = wire_frame(&["8460483923587"]);
        let events = parse_reaction_events(&frame["data"]);
        let mut msg = crate::chat::ChatMessage::default();
        msg.apply_reaction(&events[0]);
        msg.apply_reaction(&events[0]);
        assert_eq!(msg.reaction_summaries[0].count, 1);
    }

    /// The real startup order seen in `reaction_trace.log`: the whole `610_1` queue (31 events)
    /// arrives BEFORE the message is loaded, then a stale history snapshot (20) lands, then the
    /// queue is replayed on the next start. The count must still be exactly 31.
    #[test]
    fn early_events_are_kept_until_the_message_exists_and_survive_replay() {
        let ids: Vec<String> = (0..31).map(|i| format!("84605{i:08}")).collect();
        let id_refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        let events = parse_reaction_events(&wire_frame(&id_refs)["data"]);
        assert_eq!(events.len(), 31);

        let mut inbox = ReactionInbox::default();
        // Phase 1: no message loaded yet -> nothing may be dropped.
        let none_loaded: Vec<crate::chat::ChatMessage> = Vec::new();
        let mut loaded = none_loaded;
        inbox.ingest(&events, &mut loaded);
        assert_eq!(inbox.pending_len(), 31, "unmatched events must be kept");

        // Phase 2: history loads the message with a STALE snapshot of 20 reactions.
        let mut msg = crate::chat::ChatMessage {
            id: "8460448471161".into(),
            reaction_summaries: parse_reactions(&json!({"reactions":{"0":{"20":20}}})),
            ..Default::default()
        };
        assert_eq!(total_count(&msg.reaction_summaries), 20);
        let mut loaded = vec![msg.clone()];
        inbox.ingest(&[], &mut loaded);
        msg = loaded.remove(0);
        assert_eq!(
            total_count(&msg.reaction_summaries),
            31,
            "event ledger must win over the stale 20-count snapshot"
        );

        // Phase 3: next start replays the identical queue -> still 31.
        let mut loaded = vec![msg];
        inbox.ingest(&events, &mut loaded);
        inbox.ingest(&events, &mut loaded);
        assert_eq!(total_count(&loaded[0].reaction_summaries), 31);
        assert_eq!(inbox.pending_len(), 0);
    }

    #[test]
    fn a_live_event_after_replay_adds_exactly_one() {
        let ids: Vec<String> = (0..5).map(|i| format!("84605{i:08}")).collect();
        let id_refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        let events = parse_reaction_events(&wire_frame(&id_refs)["data"]);
        let mut loaded = vec![crate::chat::ChatMessage {
            id: "8460448471161".into(),
            ..Default::default()
        }];
        let mut inbox = ReactionInbox::default();
        inbox.ingest(&events, &mut loaded);
        inbox.ingest(&events, &mut loaded);
        let live = parse_reaction_events(&wire_frame(&["8460599999999"])["data"]);
        inbox.ingest(&live, &mut loaded);
        assert_eq!(total_count(&loaded[0].reaction_summaries), 6);
    }

    #[test]
    fn record_new_accepts_each_event_once() {
        // #473/#1773: replays must not inflate counts — only newly accepted
        // events are returned, so GUI counts/banners each exactly once.
        let ids: Vec<String> = (0..3).map(|i| format!("84605{i:08}")).collect();
        let id_refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        let events = parse_reaction_events(&wire_frame(&id_refs)["data"]);
        assert_eq!(events.len(), 3);
        let mut inbox = ReactionInbox::default();
        assert_eq!(inbox.record_new(&events).len(), 3);
        assert!(
            inbox.record_new(&events).is_empty(),
            "replay must accept none"
        );
        // Same message + same sender + same ts/type but no event ids: one identity
        // (needs a target message id — id-less events have no key by design).
        let no_id = ReactionEvent {
            message_id: "m1".into(),
            sender_id: "u1".into(),
            r_type: 5,
            ts: 123,
            ..Default::default()
        };
        let mut inbox2 = ReactionInbox::default();
        assert_eq!(inbox2.record_new(std::slice::from_ref(&no_id)).len(), 1);
        assert!(inbox2.record_new(std::slice::from_ref(&no_id)).is_empty());
        assert_eq!(
            event_identity(&no_id),
            "u1:123:5",
            "fallback identity must be stable"
        );
    }

    #[test]
    fn first_live_event_adds_to_an_already_loaded_snapshot() {
        let events = parse_reaction_events(&wire_frame(&["8460599999999"])["data"]);
        let mut messages = vec![crate::chat::ChatMessage {
            id: "8460448471161".into(),
            reaction_summaries: parse_reactions(&json!({"reactions":{"0":{"20":5}}})),
            ..Default::default()
        }];
        let mut inbox = ReactionInbox::default();
        inbox.ingest(&events, &mut messages);
        assert_eq!(total_count(&messages[0].reaction_summaries), 6);
        inbox.ingest(&events, &mut messages);
        assert_eq!(total_count(&messages[0].reaction_summaries), 6);
    }

    #[test]
    fn persisted_live_event_is_not_added_again_after_restart() {
        let events = parse_reaction_events(&wire_frame(&["8460599999999"])["data"]);
        let mut messages = vec![crate::chat::ChatMessage {
            id: "8460448471161".into(),
            ..Default::default()
        }];
        ReactionInbox::default().ingest(&events, &mut messages);
        let persisted = serde_json::to_string(&messages).unwrap();
        let mut restored: Vec<crate::chat::ChatMessage> = serde_json::from_str(&persisted).unwrap();
        let newer = parse_reaction_events(&wire_frame(&["8460599999998"])["data"]);
        let mut inbox = ReactionInbox::default();
        inbox.ingest(&events, &mut restored);
        inbox.ingest(&newer, &mut restored);
        assert_eq!(total_count(&restored[0].reaction_summaries), 2);
        assert!(!restored[0].reaction_versions.is_empty());
    }

    #[test]
    /// Exercise replay deduplication after the reaction snapshot is restored from SQLite.
    fn sqlite_loaded_snapshot_deduplicates_replay_before_accepting_new_events() {
        let events = parse_reaction_events(&wire_frame(&["8460599999999"])["data"]);
        let mut messages = vec![crate::chat::ChatMessage {
            id: "8460448471161".into(),
            ts: 1000,
            text: "Test".into(),
            ..Default::default()
        }];
        ReactionInbox::default().ingest(&events, &mut messages);
        let thread = crate::chat::Thread {
            id: "thread-1".into(),
            name: "Test".into(),
            avatar: None,
            preview: String::new(),
            time: String::new(),
            is_group: false,
            presentation: Default::default(),
            unread: Default::default(),
            vanish: None,
            messages,
        };
        let mut store = crate::store::MessageStore::open(":memory:").unwrap();
        crate::store::persist_threads(&mut store, std::slice::from_ref(&thread)).unwrap();
        // A later history refresh carries counts but no live-event ledger.
        let mut refreshed = thread.clone();
        refreshed.messages[0].reaction_versions.clear();
        crate::store::persist_threads(&mut store, &[refreshed]).unwrap();
        for existing in [false, true] {
            let mut restored = if existing {
                let mut partial = thread.clone();
                partial.messages[0].reaction_versions.clear();
                vec![partial]
            } else {
                Vec::new()
            };
            store.hydrate_threads(&mut restored, 50).unwrap();
            let mut inbox = ReactionInbox::default();
            inbox.ingest(&events, &mut restored[0].messages);
            assert_eq!(total_count(&restored[0].messages[0].reaction_summaries), 1);
            let new = parse_reaction_events(&wire_frame(&["8460599999998"])["data"]);
            inbox.ingest(&new, &mut restored[0].messages);
            assert_eq!(total_count(&restored[0].messages[0].reaction_summaries), 2);
        }
    }
    #[test]
    fn heart_count_is_not_unique_user_count() {
        let r =
            parse_reactions(&json!({"reacts":{"reactions":{"other":{"5":2},"0":{"5":1,"3":1}}}}));
        assert_eq!(r[0].emoji, "❤️");
        assert_eq!(r[0].count, 3);
        assert_eq!(r[0].reactor_ids.len(), 2);
        assert_eq!(r[1].count, 1);
    }
    #[test]
    fn snapshot_and_cache_defaults() {
        let r: ReactionSummary = serde_json::from_str("{}").unwrap();
        assert_eq!(r, ReactionSummary::default());
        let r = parse_reactions(
            &json!({"reactions":{"user":{"5":"2","3":"9k+","-1":1,"20":0,"2":-1}}}),
        );
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].count, 9001);
        assert!(r[0].count_is_lower_bound);
        assert_eq!(
            serde_json::from_str::<Vec<ReactionSummary>>(&serde_json::to_string(&r).unwrap())
                .unwrap(),
            r
        );
    }
    #[test]
    fn unknown_is_not_heart() {
        let r = parse_reactions(&json!({"reactions":{"user":{"999":2}}}));
        assert_eq!(r[0].r_type, Some(999));
        assert_ne!(r[0].emoji, "❤️");
    }
    #[test]
    fn legacy_shapes() {
        assert_eq!(parse_reactions(&json!({"reactions":["❤️","👍"]})).len(), 2);
        assert_eq!(
            parse_reactions(&json!({"reacts":{"reactions":[{"rIcon":"/-heart","count":2}]}}))[0]
                .count,
            2
        );
        let six_reacts =
            parse_reactions(&json!({"reacts":{"reactions":[{"rIcon":":>","count":6}]}}));
        assert_eq!(six_reacts[0].emoji, "😆");
        assert_eq!(six_reacts[0].count, 6);
        let rtype_reacts =
            parse_reactions(&json!({"reacts":{"reactions":[{"rType":0,"count":6}]}}));
        assert_eq!(rtype_reacts[0].emoji, "😆");
        assert_eq!(rtype_reacts[0].count, 6);
        let direct_dict = parse_reactions(&json!({"reacts":{"reactions":{"0":6,"3":1}}}));
        assert_eq!(direct_dict[0].emoji, "😆");
        assert_eq!(direct_dict[0].count, 6);
        assert_eq!(direct_dict[1].emoji, "👍");
        assert_eq!(direct_dict[1].count, 1);
        assert!(parse_reactions(&json!({"reacts":null})).is_empty());
    }
    #[test]
    fn event_ids_remain_lossless_and_multitarget() {
        let r = parse_reaction_events(
            &json!({"uidFrom":"other","idTo":"0","msgId":"18446744073709551614","ts":"100", "content":r#"{"rType":5,"rIcon":"/-heart","rMsg":[{"gMsgID":18446744073709551613,"cMsgID":100},{"gMsgID":"0","cMsgID":"101"}]}"#}),
        );
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].message_id, "18446744073709551613");
        assert_eq!(r[0].thread_id, "other");
        assert_eq!(r[1].client_message_id, "101");
        assert!(r[1].message_id.is_empty());
    }
    #[test]
    fn removal_resets_all_types_for_sender_only() {
        let mut r = parse_reactions(&json!({"reactions":{"a":{"5":2,"3":1},"b":{"5":1}}}));
        apply_reaction_event(
            &mut r,
            &ReactionEvent {
                sender_id: "a".into(),
                r_type: -1,
                ..Default::default()
            },
        );
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].count, 1);
        assert_eq!(r[0].reactor_ids, vec!["b"]);
        apply_reaction_event(
            &mut r,
            &ReactionEvent {
                sender_id: "b".into(),
                r_type: 5,
                emoji: "❤️".into(),
                ..Default::default()
            },
        );
        assert_eq!(r[0].count, 2);
    }
    #[test]
    fn polling_single_message_normalization() {
        let r = parse_reaction_events(
            &json!({"messages":[{"msgType":"chat.reaction","msgKey":"peer","uidFrom":"peer","cliMsgId":"12","content":{"params":"{\"rType\":5,\"rMsg\":[{\"gMsgID\":\"42\"}]}"}}]}),
        );
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].thread_id, "peer");
        assert_eq!(r[0].client_event_id, "12");
        let r = parse_reaction_events(
            &json!({"reactions":[{"uidFrom":"peer","idTo":"0","content":{"rType":5,"rMsg":[{"gMsgID":"42"}]}}]}),
        );
        assert_eq!(r.len(), 1);
    }
    #[test]
    fn control_reaction_arrays_preserve_group_thread() {
        let r = parse_reaction_events(
            &json!({"reacts":[{"uidFrom":"peer","idTo":"0","content":{"rType":5,"rMsg":[{"gMsgID":"1"}]}}],"reactGroups":[{"uidFrom":"peer","idTo":"99","content":{"rType":3,"rMsg":[{"gMsgID":"2"}]}}]}),
        );
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].thread_id, "peer");
        assert_eq!(r[1].thread_id, "g99");
    }
    #[test]
    fn unread_gate_skips_own_removal_and_historical() {
        // Documents the reaction-unread counting gate: peer adds count;
        // own reactions, removals (r_type == -1) and historical replays never do.
        let mine = ReactionEvent {
            sender_id: "me".into(),
            r_type: 5,
            historical: false,
            ..Default::default()
        };
        let removal = ReactionEvent {
            sender_id: "peer".into(),
            r_type: -1,
            historical: false,
            ..Default::default()
        };
        let replay = ReactionEvent {
            sender_id: "peer".into(),
            r_type: 5,
            historical: true,
            ..Default::default()
        };
        let peer_add = ReactionEvent {
            sender_id: "peer".into(),
            r_type: 5,
            historical: false,
            ..Default::default()
        };
        for ev in [&mine, &removal, &replay] {
            let gated = !(ev.r_type < 0 || ev.historical)
                && !ev.sender_id.is_empty()
                && ev.sender_id != "me";
            assert!(
                !gated,
                "must skip r_type={} hist={}",
                ev.r_type, ev.historical
            );
        }
        let gated = !(peer_add.r_type < 0 || peer_add.historical)
            && !peer_add.sender_id.is_empty()
            && peer_add.sender_id != "me";
        assert!(gated);
    }
    #[test]
    fn malformed_events_do_not_create_reactions() {
        for v in [
            json!({"content":"bad"}),
            json!({"uidFrom":"a","content":{"rType":5,"rMsg":[{}]}}),
            json!({"uidFrom":"a","idTo":"b","content":{"rType":-2,"rMsg":[{"gMsgID":"1"}]}}),
        ] {
            assert!(parse_reaction_events(&v).is_empty());
        }
    }

    #[test]
    fn inbox_clear_reaction_removes_snapshot_and_live_counts_for_sender() {
        // Case 1: Snapshot pre-loaded from SQLite/history: own reactions ("0") + peer reactions ("peer").
        let mut msg = crate::chat::ChatMessage {
            id: "msg-clear-1".into(),
            reaction_summaries: parse_reactions(&json!({
                "reactions": {
                    "0": {"0": 1, "3": 1, "5": 1},
                    "peer": {"5": 1}
                }
            })),
            ..Default::default()
        };
        assert_eq!(total_count(&msg.reaction_summaries), 4);

        let mut inbox = ReactionInbox::default();
        // Peer adds one more live thumbs-up before we clear our own reactions.
        let peer_ev = ReactionEvent {
            message_id: "msg-clear-1".into(),
            sender_id: "peer".into(),
            event_id: "ev-peer-1".into(),
            r_type: 3,
            emoji: "👍".into(),
            ts: 1000,
            ..Default::default()
        };
        inbox.ingest(&[peer_ev], std::slice::from_mut(&mut msg));
        assert_eq!(total_count(&msg.reaction_summaries), 5);

        // Now own user ("0") sends clear reaction (rType == -1).
        let clear_ev = ReactionEvent {
            message_id: "msg-clear-1".into(),
            sender_id: "0".into(),
            event_id: "ev-clear-1".into(),
            r_type: -1,
            emoji: String::new(),
            ts: 2000,
            ..Default::default()
        };
        inbox.ingest(
            std::slice::from_ref(&clear_ev),
            std::slice::from_mut(&mut msg),
        );
        assert_eq!(
            total_count(&msg.reaction_summaries),
            2,
            "own 3 snapshot reactions removed, peer's 1 snapshot + 1 live preserved"
        );
        // Replaying the same clear event must stay idempotent and never subtract peer counts.
        inbox.ingest(&[clear_ev], std::slice::from_mut(&mut msg));
        assert_eq!(total_count(&msg.reaction_summaries), 2);

        // Case 2: All reactions on message added live in current session then cleared.
        let mut live_msg = crate::chat::ChatMessage {
            id: "msg-clear-2".into(),
            ..Default::default()
        };
        let add1 = ReactionEvent {
            message_id: "msg-clear-2".into(),
            sender_id: "0".into(),
            event_id: "ev-add-1".into(),
            r_type: 0,
            emoji: "😆".into(),
            ts: 100,
            ..Default::default()
        };
        let add2 = ReactionEvent {
            message_id: "msg-clear-2".into(),
            sender_id: "0".into(),
            event_id: "ev-add-2".into(),
            r_type: 5,
            emoji: "❤️".into(),
            ts: 200,
            ..Default::default()
        };
        let clear2 = ReactionEvent {
            message_id: "msg-clear-2".into(),
            sender_id: "0".into(),
            event_id: "ev-clear-2".into(),
            r_type: -1,
            emoji: String::new(),
            ts: 300,
            ..Default::default()
        };
        inbox.ingest(&[add1, add2, clear2], std::slice::from_mut(&mut live_msg));
        assert!(live_msg.reaction_summaries.is_empty());
        assert!(live_msg.reactions.is_empty());
    }
}

    #[test]
    fn counts_survive_alternating_message_and_inbox_updates() {
        let events = parse_reaction_events(&wire_frame(&["1", "2", "3", "4"])["data"]);
        let mut message = crate::chat::ChatMessage {
            id: "8460448471161".into(),
            ..Default::default()
        };
        let mut inbox = ReactionInbox::default();

        assert!(message.apply_reaction(&events[0]));
        assert!(inbox.ingest(&events[1..2], std::slice::from_mut(&mut message)));
        assert_eq!(total_count(&message.reaction_summaries), 2);
        assert!(message.apply_reaction(&events[2]));
        assert_eq!(total_count(&message.reaction_summaries), 3);
        inbox.observe_loaded(std::slice::from_ref(&message), &events[..3]);
        assert!(inbox.record_new(&events[..3]).is_empty());
        assert!(!inbox.apply_to(std::slice::from_mut(&mut message)));
        assert_eq!(total_count(&message.reaction_summaries), 3);
        assert!(!message.apply_reaction(&events[1]));
        assert!(inbox.ingest(&events[3..], std::slice::from_mut(&mut message)));
        assert_eq!(total_count(&message.reaction_summaries), 4);
    }

    #[test]
    fn queued_covered_clear_preserves_later_additions_in_restored_snapshot() {
        let mut events = parse_reaction_events(&wire_frame(&["1", "2", "3", "4"])["data"]);
        events[1].r_type = -1;
        let mut message = crate::chat::ChatMessage {
            id: "8460448471161".into(),
            ..Default::default()
        };
        let mut initial = ReactionInbox::default();
        assert!(initial.ingest(&events[..3], std::slice::from_mut(&mut message)));
        assert_eq!(total_count(&message.reaction_summaries), 1);
        let mut restored = serde_json::from_value(serde_json::to_value(message).unwrap()).unwrap();

        let mut inbox = ReactionInbox::default();
        inbox.ingest(&events[1..2], &mut []);
        inbox.ingest(&events[3..], &mut []);
        assert_eq!(inbox.pending_len(), 2);
        inbox.apply_to(std::slice::from_mut(&mut restored));
        assert_eq!(total_count(&restored.reaction_summaries), 2);
        assert_eq!(inbox.pending_len(), 0);
        assert!(!inbox.ingest(&events, std::slice::from_mut(&mut restored)));
        assert_eq!(total_count(&restored.reaction_summaries), 2);
    }

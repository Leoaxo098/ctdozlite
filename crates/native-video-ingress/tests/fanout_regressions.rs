use ctdozlite_native_video_ingress::fanout::VideoFanout;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

#[test]
fn overflow_waits_for_idr_without_blocking_other_legs() {
    let enabled = Arc::new(AtomicBool::new(true));
    let mut fanout = VideoFanout::default();
    let slow = fanout.subscribe(&enabled);
    let fast = fanout.subscribe(&enabled);
    assert!(fanout.take_keyframe_request());
    fanout.publish(vec![1], true);
    assert_eq!(fanout.pop(fast), Some(vec![1]));
    for n in 2..=5 {
        fanout.publish(vec![n], false);
        assert_eq!(fanout.pop(fast), Some(vec![n]));
    }
    assert_eq!(fanout.pop(slow), None);
    assert!(fanout.take_keyframe_request());
    fanout.publish(vec![6], true);
    assert_eq!(fanout.pop(slow), Some(vec![6]));
}

#[test]
fn new_or_reenabled_leg_waits_for_fresh_idr() {
    let enabled = Arc::new(AtomicBool::new(true));
    let mut fanout = VideoFanout::default();
    let leg = fanout.subscribe(&enabled);
    assert!(fanout.take_keyframe_request());
    fanout.publish(vec![1], true);
    assert_eq!(fanout.pop(leg), Some(vec![1]));

    enabled.store(false, Ordering::Release);
    fanout.publish(vec![2], false);
    assert!(!fanout.take_keyframe_request());

    enabled.store(true, Ordering::Release);
    fanout.publish(vec![3], false);
    assert_eq!(fanout.pop(leg), None);
    assert!(fanout.take_keyframe_request());

    fanout.publish(vec![4], true);
    assert_eq!(fanout.pop(leg), Some(vec![4]));
    fanout.unsubscribe(leg);
    assert_eq!(fanout.pop(leg), None);
}

#[test]
fn initially_disabled_leg_requests_idr_when_enabled() {
    let enabled = Arc::new(AtomicBool::new(false));
    let mut fanout = VideoFanout::default();
    let leg = fanout.subscribe(&enabled);
    assert!(fanout.take_keyframe_request());

    fanout.publish(vec![1], true);
    assert_eq!(fanout.pop(leg), None);
    assert!(!fanout.take_keyframe_request());

    enabled.store(true, Ordering::Release);
    fanout.publish(vec![2], false);
    assert_eq!(fanout.pop(leg), None);
    assert!(fanout.take_keyframe_request());

    fanout.publish(vec![3], true);
    assert_eq!(fanout.pop(leg), Some(vec![3]));
}

#[test]
fn disabling_all_invalidates_queues_and_updates_permissions() {
    let enabled = Arc::new(AtomicBool::new(true));
    let mut fanout = VideoFanout::default();
    let leg = fanout.subscribe(&enabled);
    fanout.publish(vec![1], true);
    assert!(fanout.has_enabled_legs());
    fanout.disable_all();
    assert!(!enabled.load(Ordering::Acquire));
    assert!(!fanout.has_enabled_legs());
    assert_eq!(fanout.pop(leg), None);
    assert!(fanout.take_keyframe_request());
}

#[test]
fn reenable_after_disable_all_without_publish_requests_fresh_idr() {
    let enabled = Arc::new(AtomicBool::new(true));
    let mut fanout = VideoFanout::default();
    let leg = fanout.subscribe(&enabled);
    fanout.publish(vec![1], true);
    assert_eq!(fanout.pop(leg), Some(vec![1]));
    assert!(fanout.take_keyframe_request());

    fanout.disable_all();
    // Consume the pending request without an intervening publish(), then re-enable.
    assert!(fanout.take_keyframe_request());
    enabled.store(true, Ordering::Release);

    // The leg was disabled while was_enabled stayed stale-true; the next P-frame
    // must still raise a keyframe request instead of starving the leg.
    fanout.publish(vec![2], false);
    assert_eq!(fanout.pop(leg), None);
    assert!(fanout.take_keyframe_request());

    fanout.publish(vec![3], true);
    assert_eq!(fanout.pop(leg), Some(vec![3]));
}

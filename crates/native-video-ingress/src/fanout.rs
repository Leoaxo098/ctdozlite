//! Bounded per-leg fanout for an encoded video stream.
use std::collections::{BTreeMap, VecDeque};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Weak,
};

const QUEUE_CAPACITY: usize = 4;

#[derive(Default)]
struct Slot {
    frames: VecDeque<Vec<u8>>,
    waiting_idr: bool,
    enabled: Weak<AtomicBool>,
    was_enabled: bool,
}

/// Distributes access units independently to the active call legs.
#[derive(Default)]
pub struct VideoFanout {
    next_id: u64,
    slots: BTreeMap<u64, Slot>,
    need_idr: bool,
}

impl VideoFanout {
    /// Registers a leg and requires a fresh keyframe before delivery.
    pub fn subscribe(&mut self, enabled: &Arc<AtomicBool>) -> u64 {
        self.next_id += 1;
        self.slots.insert(
            self.next_id,
            Slot {
                enabled: Arc::downgrade(enabled),
                waiting_idr: true,
                was_enabled: enabled.load(Ordering::Acquire),
                ..Default::default()
            },
        );
        self.need_idr = true;
        self.next_id
    }

    /// Removes a departed leg.
    pub fn unsubscribe(&mut self, id: u64) {
        self.slots.remove(&id);
    }

    /// Drops slots whose owning leg no longer holds its enable flag.
    fn prune_dead(&mut self) {
        self.slots.retain(|_, slot| slot.enabled.strong_count() > 0);
    }

    /// Invalidates queued references for every leg and requests a keyframe.
    pub fn invalidate(&mut self) {
        self.prune_dead();
        self.need_idr = true;
        for slot in self.slots.values_mut() {
            slot.frames.clear();
            slot.waiting_idr = true;
        }
    }

    /// Returns and clears the pending keyframe request.
    pub fn take_keyframe_request(&mut self) -> bool {
        std::mem::take(&mut self.need_idr)
    }

    /// Requests a fresh keyframe for the next published access unit.
    pub fn request_keyframe(&mut self) {
        self.need_idr = true;
    }

    /// Whether at least one registered leg currently requests video.
    pub fn has_enabled_legs(&self) -> bool {
        self.slots.values().any(|slot| {
            slot.enabled
                .upgrade()
                .is_some_and(|enabled| enabled.load(Ordering::Acquire))
        })
    }

    /// Disable all surviving legs and invalidate their queued references.
    pub fn disable_all(&mut self) {
        self.invalidate();
        for slot in self.slots.values_mut() {
            if let Some(enabled) = slot.enabled.upgrade() {
                enabled.store(false, Ordering::Release);
            }
            // Mirror the disabled-leg branch in publish so a leg re-enabled
            // before the next publish still raises a keyframe request.
            slot.was_enabled = false;
        }
    }

    /// Delivers units in order, independently recovering disabled or overflowing legs.
    pub fn publish(&mut self, au: Vec<u8>, idr: bool) {
        self.prune_dead();
        for slot in self.slots.values_mut() {
            let Some(enabled) = slot.enabled.upgrade() else {
                // The owner dropped its flag after pruning; the next publish removes it.
                continue;
            };
            if !enabled.load(Ordering::Acquire) {
                slot.frames.clear();
                slot.waiting_idr = true;
                slot.was_enabled = false;
                continue;
            }
            // A leg that was off (or started off) needs a fresh keyframe once it turns on.
            if !slot.was_enabled && slot.waiting_idr {
                self.need_idr = true;
            }
            slot.was_enabled = true;
            if slot.frames.len() >= QUEUE_CAPACITY {
                slot.frames.clear();
                slot.waiting_idr = true;
                // An incoming IDR already satisfies the request.
                if !idr {
                    self.need_idr = true;
                }
            }
            if slot.waiting_idr && !idr {
                continue;
            }
            slot.waiting_idr = false;
            slot.frames.push_back(au.clone());
        }
    }

    /// Reads one queued unit for a leg without blocking.
    pub fn pop(&mut self, id: u64) -> Option<Vec<u8>> {
        self.slots.get_mut(&id)?.frames.pop_front()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publish_prunes_dead_subscribers() {
        let enabled = Arc::new(AtomicBool::new(true));
        let mut fanout = VideoFanout::default();
        let dead = fanout.subscribe(&enabled);
        let live_flag = Arc::new(AtomicBool::new(true));
        let live = fanout.subscribe(&live_flag);
        assert_eq!(fanout.slots.len(), 2);

        drop(enabled);
        fanout.publish(vec![1], true);

        assert_eq!(fanout.slots.len(), 1);
        assert!(fanout.slots.contains_key(&live));
        assert!(!fanout.slots.contains_key(&dead));
        assert_eq!(fanout.pop(dead), None);
        assert_eq!(fanout.pop(live), Some(vec![1]));
    }

    #[test]
    fn invalidate_prunes_dead_subscribers() {
        let enabled = Arc::new(AtomicBool::new(true));
        let mut fanout = VideoFanout::default();
        fanout.subscribe(&enabled);
        drop(enabled);
        fanout.invalidate();
        assert!(fanout.slots.is_empty());
    }
}

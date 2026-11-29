#![allow(dead_code)]
use zalo_rust::video::codec;

mod camera {
    use std::time::Duration;
    #[derive(Clone)]
    pub struct CameraDevice { pub id: String, pub label: String }
    pub struct RawFrame { pub width: u32, pub height: u32, pub rgb: Vec<u8> }
    pub struct CameraProcess;
    impl CameraProcess {
        pub fn spawn(_: &str) -> anyhow::Result<Self> { anyhow::bail!("no camera in tests") }
        pub fn poll_frame(&mut self, _: Duration) -> anyhow::Result<Option<RawFrame>> { Ok(None) }
        pub fn stop(&mut self) -> anyhow::Result<()> { Ok(()) }
    }
    pub fn resolve_device(devices: &[CameraDevice], requested: &str) -> anyhow::Result<String> {
        devices
            .iter()
            .find(|device| device.id == requested || device.label == requested)
            .map(|device| device.id.clone())
            .ok_or_else(|| anyhow::anyhow!("no matching camera in tests"))
    }
}
mod media {
    pub fn selected_camera_device() -> String { String::new() }
    pub fn cached_camera_devices() -> Vec<crate::camera::CameraDevice> { Vec::new() }
    pub fn camera_discovery_complete() -> bool { true }
    pub fn list_media_devices(_: bool) -> (Vec<String>, Vec<String>) { (Vec::new(), Vec::new()) }
}
mod voip_log { pub fn line(_: &str, _: impl AsRef<str>) {} }
mod gui {
    #[derive(Clone)] pub struct GuiTx;
    pub enum GuiEvent { StatusUpdate(String) }
    impl GuiTx {
        pub fn is_current(&self) -> bool { true }
        pub fn begin_video_generation(&self) -> u64 { 0 }
        pub fn end_video_generation(&self, _: u64) {}
        pub fn clear_video_frame(&self, _: u64, _: &str) -> bool { true }
        pub fn send_video_frame(&self, _: u64, _: &str, _: eframe::egui::ColorImage) -> bool { true }
        pub fn send(&self, _: GuiEvent) -> Result<(), ()> { Ok(()) }
    }
}
mod session {
    include!("../src/video/session.rs");
    mod tests {
    use super::*;

    #[test]
    fn capture_selection_waits_for_discovery_without_requiring_camera_reenablement() {
        assert_eq!(select_camera_after_discovery(&[], "", false).unwrap(), None);
        assert!(select_camera_after_discovery(&[], "", true).is_err());
        let devices = vec![camera::CameraDevice {
            id: "nokhwa:index:0".into(),
            label: "Camera".into(),
        }];
        assert_eq!(
            select_camera_after_discovery(&devices, "Camera [nokhwa:index:0]", true).unwrap(),
            Some("nokhwa:index:0".into())
        );
    }

    #[test]
    fn late_video_leg_inherits_camera_off_permission() {
        let primary = VideoSession::acquire(None, true, false);
        assert!(!primary.camera_enabled().load(Ordering::Acquire));
        primary.set_camera_enabled(true);
        assert!(primary.camera_enabled().load(Ordering::Acquire));
        primary.set_camera_enabled(false);
        let late_leg = VideoSession::acquire(None, false, true);
        assert!(Arc::ptr_eq(&primary, &late_leg));
        assert!(!late_leg.camera_enabled().load(Ordering::Acquire));
        late_leg.set_camera_enabled(true);
        assert!(primary.camera_enabled().load(Ordering::Acquire));
    }

    #[test]
    fn overflow_waits_for_fresh_idr_without_skipping_other_legs() {
        let enabled = Arc::new(AtomicBool::new(true));
        let mut bus = Fanout::default();
        let slow = bus.subscribe(&enabled);
        let fast = bus.subscribe(&enabled);
        bus.publish(vec![1], true);
        assert_eq!(
            bus.slots.get_mut(&fast).unwrap().frames.pop_front(),
            Some(vec![1])
        );
        for n in 2..=5 {
            bus.publish(vec![n], false);
            assert_eq!(
                bus.slots.get_mut(&fast).unwrap().frames.pop_front(),
                Some(vec![n])
            );
        }
        assert!(bus.slots[&slow].frames.is_empty());
        assert!(bus.slots[&slow].waiting_idr);
        assert!(bus.need_idr);
        bus.publish(vec![6], true);
        assert_eq!(bus.slots[&slow].frames.front(), Some(&vec![6]));
    }

    #[test]
    fn new_leg_does_not_receive_cached_reference_frames() {
        let enabled = Arc::new(AtomicBool::new(true));
        let mut bus = Fanout::default();
        bus.subscribe(&enabled);
        bus.publish(vec![1], true);
        let new = bus.subscribe(&enabled);
        bus.publish(vec![2], false);
        assert!(bus.slots[&new].frames.is_empty());
        bus.publish(vec![3], true);
        assert_eq!(bus.slots[&new].frames.front(), Some(&vec![3]));
    }
}
}

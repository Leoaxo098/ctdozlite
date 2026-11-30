/// Async tasks can return early or be cancelled during account transitions.
pub(super) struct RunningPermit(pub(super) &'static std::sync::atomic::AtomicBool);

impl Drop for RunningPermit {
    fn drop(&mut self) {
        self.0.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

//! Cached account profiles and request ownership for the Settings account panel.

use crate::account_manager::AccountProfile;

#[derive(Default)]
pub(super) struct SavedAccountsState {
    pub profiles: Vec<AccountProfile>,
    pub error: Option<String>,
    pending: Option<u64>,
    next_request: u64,
    loaded: bool,
    deleting: bool,
}

impl SavedAccountsState {
    pub fn invalidate(&mut self) {
        self.profiles.clear();
        self.error = None;
        self.pending = None;
        self.loaded = false;
        self.deleting = false;
    }

    /// Reserve a request ID only when no request is pending and the cache needs loading.
    pub fn request(&mut self) -> Option<u64> {
        if self.loaded || self.pending.is_some() {
            return None;
        }
        self.next_request = self.next_request.wrapping_add(1);
        self.pending = Some(self.next_request);
        self.pending
    }

    pub fn loading(&self) -> bool {
        self.pending.is_some()
    }

    pub fn mark_deleting(&mut self) {
        self.deleting = self.pending.is_some();
    }

    pub fn deleting(&self) -> bool {
        self.deleting
    }

    /// Accept only the pending request's result. Both success and failure settle the
    /// cache until the next invalidation, so repainting cannot trigger automatic retries.
    pub fn finish(&mut self, request_id: u64, result: Result<Vec<AccountProfile>, String>) -> bool {
        if self.pending != Some(request_id) {
            return false;
        }
        self.pending = None;
        self.loaded = true;
        self.deleting = false;
        match result {
            Ok(profiles) => {
                self.profiles = profiles;
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
        true
    }
}

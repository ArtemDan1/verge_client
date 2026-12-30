//! Ссылки `verge://`: ждут здесь, пока окно не спросит.

use std::sync::Mutex;

use verge_core::deep_link::{ImportRequest, parse_verge_link};

#[derive(Default)]
pub struct Pending(Mutex<Option<ImportRequest>>);

impl Pending {
    /// `false` — ссылка не годится и забыта.
    pub fn offer(&self, raw: &str) -> bool {
        let Some(request) = parse_verge_link(raw) else { return false };
        *self.0.lock().unwrap() = Some(request);
        true
    }

    pub fn take(&self) -> Option<ImportRequest> {
        self.0.lock().unwrap().take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_waits_for_the_window_and_is_taken_once() {
        let pending = Pending::default();
        assert!(pending.offer("verge://import/https%3A%2F%2Fcold.example.com%2Fx"));
        assert_eq!(pending.take().unwrap().url, "https://cold.example.com/x");
        assert!(pending.take().is_none());
    }

    #[test]
    fn invalid_link_is_ignored() {
        let pending = Pending::default();
        assert!(!pending.offer("clash://import/https%3A%2F%2Fx.com"));
        assert!(pending.take().is_none());
    }
}

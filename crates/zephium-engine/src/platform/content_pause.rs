//! UI-thread-owned pause signal shared by overlapping registration cohorts.

use std::cell::Cell;
use std::cell::RefCell;
use std::rc::Rc;
use std::rc::Weak;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

type ApplyPause = Rc<dyn Fn(bool)>;
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
pub(crate) type BlockEventCallback = Arc<dyn Fn(&str, &str, &str, &str, &str) + Send + Sync>;

#[derive(Clone, Default)]
pub(crate) struct ContentPause(Rc<Inner>);

#[derive(Default)]
struct Inner {
    paused: Arc<AtomicBool>,
    statistics: std::cell::OnceCell<zephium_core::blocker::BlockedLoadCounter>,
    on_block: std::cell::OnceCell<BlockEventCallback>,
    private_partition: AtomicBool,
    callbacks: RefCell<Vec<ApplyPause>>,
}

pub(crate) struct PauseRegistration {
    owner: Weak<Inner>,
    callback: ApplyPause,
    alive: Rc<Cell<bool>>,
}

impl ContentPause {
    pub(crate) fn set_statistics(&self, counter: zephium_core::blocker::BlockedLoadCounter) {
        let _ = self.0.statistics.set(counter);
    }
    #[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
    pub(crate) fn statistics(&self) -> Option<&zephium_core::blocker::BlockedLoadCounter> {
        self.0.statistics.get()
    }

    #[allow(dead_code)]
    pub(crate) fn set_on_block(&self, callback: BlockEventCallback) {
        let _ = self.0.on_block.set(callback);
    }

    #[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
    pub(crate) fn on_block(&self) -> Option<BlockEventCallback> {
        self.0.on_block.get().cloned()
    }

    #[allow(dead_code)]
    pub(crate) fn set_private_partition(&self, private: bool) {
        self.0.private_partition.store(private, Ordering::Relaxed);
    }

    #[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
    pub(crate) fn is_private_partition(&self) -> bool {
        self.0.private_partition.load(Ordering::Relaxed)
    }

    #[cfg(any(target_os = "windows", test))]
    pub(crate) fn signal(&self) -> Arc<AtomicBool> {
        self.0.paused.clone()
    }
    pub(crate) fn paused(&self) -> bool {
        self.0.paused.load(Ordering::Relaxed)
    }

    pub(crate) fn set(&self, paused: bool) {
        if self.0.paused.swap(paused, Ordering::Relaxed) == paused {
            return;
        }
        // No RefCell borrow is held through a native mutation/re-entry.
        let callbacks = self.0.callbacks.borrow().clone();
        for callback in callbacks {
            callback(self.paused());
        }
    }

    pub(crate) fn register(&self, callback: impl Fn(bool) + 'static) -> Option<PauseRegistration> {
        let alive = Rc::new(Cell::new(true));
        let active = alive.clone();
        let callback: ApplyPause = Rc::new(move |paused| {
            if active.get() {
                callback(paused);
            }
        });
        {
            let mut callbacks = self.0.callbacks.borrow_mut();
            if callbacks.len() >= 4 {
                return None;
            }
            callbacks.push(callback.clone());
        }
        callback(self.paused());
        Some(PauseRegistration {
            owner: Rc::downgrade(&self.0),
            callback,
            alive,
        })
    }
}

impl Drop for PauseRegistration {
    fn drop(&mut self) {
        self.alive.set(false);
        if let Some(owner) = self.owner.upgrade() {
            owner
                .callbacks
                .borrow_mut()
                .retain(|entry| !Rc::ptr_eq(entry, &self.callback));
        }
    }
}

#[cfg(any(target_os = "windows", test))]
pub(crate) fn record_installed_block(
    counter: Option<&zephium_core::blocker::BlockedLoadCounter>,
    installed: bool,
) {
    if installed {
        if let Some(counter) = counter {
            counter.0.fetch_add(1, Ordering::Relaxed);
        }
    }
}

#[cfg(any(target_os = "windows", test))]
#[allow(clippy::too_many_arguments)]
pub(crate) fn record_installed_block_event(
    counter: Option<&zephium_core::blocker::BlockedLoadCounter>,
    on_block: Option<&BlockEventCallback>,
    private_partition: bool,
    paused: bool,
    installed: bool,
    page_host: &str,
    request_host: &str,
    kind: &str,
    source_list: &str,
    rule: &str,
) {
    if !installed || paused {
        return;
    }
    record_installed_block(counter, true);
    if !private_partition {
        if let Some(callback) = on_block {
            callback(page_host, request_host, kind, source_list, rule);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_block_delivery_counts_only_success_in_the_owning_profile() {
        let first: zephium_core::blocker::BlockedLoadCounter = Arc::default();
        let second: zephium_core::blocker::BlockedLoadCounter = Arc::default();
        record_installed_block(Some(&first), false);
        record_installed_block(None, true);
        assert_eq!(first.0.load(Ordering::Relaxed), 0);
        record_installed_block(Some(&first), true);
        assert_eq!(first.0.load(Ordering::Relaxed), 1);
        assert_eq!(second.0.load(Ordering::Relaxed), 0);
    }
    #[test]
    fn overlapping_cohorts_share_pause_and_retired_callbacks_disappear() {
        let pause = ContentPause::default();
        let signal = pause.signal();
        let changes = Rc::new(RefCell::new(Vec::new()));
        let first_changes = changes.clone();
        let first = pause
            .register(move |paused| first_changes.borrow_mut().push((1, paused)))
            .unwrap();
        let second_changes = changes.clone();
        let second = pause
            .register(move |paused| second_changes.borrow_mut().push((2, paused)))
            .unwrap();
        let cosmetic_old = pause.register(|_| {}).unwrap();
        let cosmetic_new = pause.register(|_| {}).unwrap();
        assert!(pause.register(|_| {}).is_none());
        drop(cosmetic_old);
        drop(cosmetic_new);
        pause.set(true);
        assert!(signal.load(Ordering::Relaxed));
        drop(first);
        pause.set(false);
        assert!(!signal.load(Ordering::Relaxed));
        assert_eq!(
            *changes.borrow(),
            vec![(1, false), (2, false), (1, true), (2, true), (2, false)]
        );
        drop(second);
        assert!(pause.0.callbacks.borrow().is_empty());
    }

    #[test]
    fn block_event_callback_respects_installed_paused_and_private_guards() {
        let pause = ContentPause::default();
        let counter: zephium_core::blocker::BlockedLoadCounter = Arc::default();
        let events = Arc::new(std::sync::Mutex::new(Vec::<(String, String, String)>::new()));
        let seen = events.clone();
        pause.set_on_block(Arc::new(move |page, req, kind, _list, _rule| {
            seen.lock()
                .unwrap()
                .push((page.to_string(), req.to_string(), kind.to_string()));
        }));

        let cb = pause.on_block();
        pause.set_private_partition(true);
        assert!(pause.is_private_partition());
        pause.set_private_partition(false);
        // Never fires when installed == false.
        record_installed_block_event(
            Some(&counter),
            cb.as_ref(),
            false,
            false,
            false,
            "example.com",
            "ads.example.com",
            "ad",
            "built-in",
            "",
        );
        // Never fires when paused == true.
        record_installed_block_event(
            Some(&counter),
            cb.as_ref(),
            false,
            true,
            true,
            "example.com",
            "ads.example.com",
            "ad",
            "built-in",
            "",
        );
        // Never fires for private partitions.
        record_installed_block_event(
            Some(&counter),
            cb.as_ref(),
            true,
            false,
            true,
            "example.com",
            "ads.example.com",
            "ad",
            "built-in",
            "",
        );
        assert_eq!(counter.0.load(Ordering::Relaxed), 1);
        assert!(events.lock().unwrap().is_empty());

        // Fires when installed == true, not paused, and not private.
        record_installed_block_event(
            Some(&counter),
            cb.as_ref(),
            false,
            false,
            true,
            "example.com",
            "tracker.example.com",
            "tracker",
            "built-in",
            "||tracker.example.com^",
        );
        assert_eq!(counter.0.load(Ordering::Relaxed), 2);
        assert_eq!(
            *events.lock().unwrap(),
            vec![(
                "example.com".to_string(),
                "tracker.example.com".to_string(),
                "tracker".to_string()
            )]
        );
    }
}

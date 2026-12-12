use std::sync::{Mutex, MutexGuard};

pub static CHROME_LOCK: Mutex<()> = Mutex::new(());

// A poisoned guard means an earlier harness panicked, not that Chrome became unsafe to reuse.
pub fn guard() -> MutexGuard<'static, ()> {
    CHROME_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner())
}

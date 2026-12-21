//! Process-wide cancellation flag for running batch operations.
//!
//! The GUI sets this flag when the user stops an update batch. Command
//! runners poll it while waiting for child processes and terminate them
//! promptly instead of waiting for their normal completion or timeout.

use std::sync::atomic::{AtomicBool, Ordering};

static CANCELLED: AtomicBool = AtomicBool::new(false);

/// Requests the active operation to stop.
pub fn request() {
    CANCELLED.store(true, Ordering::SeqCst);
}

/// Clears a previous cancellation request before a new operation starts.
pub fn clear() {
    CANCELLED.store(false, Ordering::SeqCst);
}

/// Whether a cancellation has been requested and not cleared yet.
pub fn is_requested() -> bool {
    CANCELLED.load(Ordering::SeqCst)
}

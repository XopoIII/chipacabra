//! Cancellation flags for running operations.
//!
//! The process-wide flag is kept for compatibility with existing frontends.
//! New code should create a [`CancelToken`] and run the operation inside
//! [`scope`] so concurrent or nested operations can cancel independently.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

static CANCELLED: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// Per-thread cancellation token installed by [`scope`].
    static SCOPED: RefCell<Option<CancelToken>> = const { RefCell::new(None) };
}

/// An explicit cancellation flag owned by one operation.
#[derive(Debug, Clone, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
    observe_global: bool,
}

impl CancelToken {
    /// Creates a fresh, non-cancelled token.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a token that is also cancelled by the legacy process-wide flag.
    ///
    /// Frontends that still expose the old cancel command can use this while
    /// the scoped token remains isolated from unrelated operations.
    pub fn with_global_fallback() -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
            observe_global: true,
        }
    }

    /// Requests cancellation for this token.
    pub fn request(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    /// Clears a previous cancellation request.
    pub fn clear(&self) {
        self.cancelled.store(false, Ordering::SeqCst);
    }

    /// Whether cancellation has been requested.
    pub fn is_requested(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
            || (self.observe_global && CANCELLED.load(Ordering::SeqCst))
    }
}

/// Runs `operation` with `token` as the active cancellation scope on this thread.
///
/// While the scope is active, [`is_requested`] reports only this token. A
/// previous scope is restored when `operation` returns or panics.
pub fn scope<T>(token: &CancelToken, operation: impl FnOnce() -> T) -> T {
    struct Restore(Option<CancelToken>);

    impl Drop for Restore {
        fn drop(&mut self) {
            let previous = self.0.take();
            SCOPED.with(|cell| {
                *cell.borrow_mut() = previous;
            });
        }
    }

    let previous = SCOPED.with(|cell| cell.borrow_mut().replace(token.clone()));
    let _restore = Restore(previous);
    operation()
}

/// Requests the active operation to stop.
pub fn request() {
    CANCELLED.store(true, Ordering::SeqCst);
}

/// Clears a previous cancellation request.
pub fn clear() {
    CANCELLED.store(false, Ordering::SeqCst);
}

/// Whether a cancellation has been requested and not cleared yet.
pub fn is_requested() -> bool {
    SCOPED.with(|cell| {
        cell.borrow().as_ref().map_or_else(
            || CANCELLED.load(Ordering::SeqCst),
            CancelToken::is_requested,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::{CancelToken, is_requested, scope};

    #[test]
    fn scoped_tokens_are_independent() {
        let first = CancelToken::new();
        let second = CancelToken::new();
        assert!(!scope(&first, is_requested));
        first.request();
        assert!(scope(&first, is_requested));
        assert!(!scope(&second, is_requested));
        first.clear();
        assert!(!scope(&first, is_requested));
    }

    #[test]
    fn nested_scopes_restore_the_previous_token() {
        let outer = CancelToken::new();
        let inner = CancelToken::new();
        inner.request();
        scope(&outer, || {
            assert!(!is_requested());
            assert!(scope(&inner, is_requested));
            assert!(!is_requested());
        });
    }
}

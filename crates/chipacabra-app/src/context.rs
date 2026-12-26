//! Operation context shared by all application services.

use chipacabra_core::cancel::CancelToken;

use crate::events::AppEvent;

/// Callback receiving progress and result events from a running operation.
pub type EventSink<'a> = &'a mut dyn FnMut(AppEvent);

/// Cancellation scope for one application operation.
///
/// Services run core work inside [`OperationContext::scope`] so that core
/// subprocesses and cleanup loops observe the same cancellation flag without
/// touching the process-wide legacy cancel flag.
#[derive(Debug, Clone, Default)]
pub struct OperationContext {
    cancel: CancelToken,
}

impl OperationContext {
    /// Creates a fresh cancellation context.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a context that observes the legacy process-wide cancel flag.
    ///
    /// Used by frontends that still expose a process-wide cancel command.
    pub fn with_global_cancel() -> Self {
        Self {
            cancel: CancelToken::with_global_fallback(),
        }
    }

    /// Creates a context backed by one explicit cancellation token.
    ///
    /// Use this for operations that can run concurrently so cancelling or
    /// finishing one operation cannot affect another.
    pub fn with_token(cancel: CancelToken) -> Self {
        Self { cancel }
    }

    /// Requests cancellation for this operation.
    pub fn cancel(&self) {
        self.cancel.request();
    }

    /// Whether cancellation was requested.
    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_requested()
    }

    /// Exposes the underlying token for adapters that need to share it.
    pub fn token(&self) -> &CancelToken {
        &self.cancel
    }

    /// Runs `operation` with this context's cancellation token active.
    pub fn scope<T>(&self, operation: impl FnOnce() -> T) -> T {
        chipacabra_core::cancel::scope(&self.cancel, operation)
    }
}

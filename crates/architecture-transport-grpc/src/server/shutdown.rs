//! The shutdown signal the host owns and the serve future watches.
//!
//! The host supplies both the runtime and the trigger: the crate never installs a
//! signal handler, never reads an environment variable and never owns a runtime. A
//! [`ShutdownHandle`] is cloned into the host's window-close path (or its
//! `SIGTERM` handler) and [`crate::server::PreparedServer::serve`] ends when it
//! fires.
//!
//! # Why a watch channel
//!
//! Shutdown is a one-way edge that several clones can observe, and it must be
//! idempotent: calling [`ShutdownHandle::shutdown`] twice, or after the server has
//! already stopped, must not panic or wait. A watch value is that edge without a
//! latch to reset.

use std::fmt;
use std::sync::Arc;

use tokio::sync::watch;

/// Ends a running server.
///
/// Cloning is cheap and every clone addresses the same request. It is deliberately
/// `Debug`-only: there is nothing to display and nothing to serialise.
#[derive(Clone)]
pub struct ShutdownHandle {
    sender: Arc<watch::Sender<bool>>,
}

impl ShutdownHandle {
    /// Ask the server to stop. Idempotent; safe to call from any thread.
    ///
    /// The server drains what is in flight, closes the listener and releases the
    /// port. The token is invalidated when the serve future returns, not when this
    /// call is made, so a request already dispatched is not cut off mid-answer.
    pub fn shutdown(&self) {
        let _ = self.sender.send(true);
    }
}

impl fmt::Debug for ShutdownHandle {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ShutdownHandle")
    }
}

/// Create the handle/receiver pair of one server instance.
pub(crate) fn channel() -> (ShutdownHandle, watch::Receiver<bool>) {
    let (sender, receiver) = watch::channel(false);
    (
        ShutdownHandle {
            sender: Arc::new(sender),
        },
        receiver,
    )
}

/// Complete when shutdown has been requested.
///
/// If every handle is dropped without a request, this future stays pending: dropping
/// the handle is not a shutdown request. A host that loses its handle has lost the
/// ability to stop the server cleanly and should drop the serve future instead.
pub(crate) async fn requested(mut receiver: watch::Receiver<bool>) {
    if *receiver.borrow() {
        return;
    }

    loop {
        if receiver.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
        if *receiver.borrow() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A request ends the wait, and a second request does not hang or panic.
    #[tokio::test]
    async fn a_shutdown_request_completes_the_wait() {
        let (handle, receiver) = channel();
        let waiter = tokio::spawn(requested(receiver));

        handle.shutdown();
        handle.shutdown();

        tokio::time::timeout(std::time::Duration::from_secs(1), waiter)
            .await
            .expect("the waiter completes once shutdown is requested")
            .expect("the waiter does not panic");
    }

    /// Shutdown is a request that was already recorded, not a race: a waiter created
    /// after the request returns immediately.
    #[tokio::test]
    async fn a_late_waiter_observes_the_request() {
        let (handle, receiver) = channel();
        handle.shutdown();

        tokio::time::timeout(std::time::Duration::from_secs(1), requested(receiver))
            .await
            .expect("a waiter that starts after the request still completes");
    }

    /// Dropping every handle is not a shutdown request.
    #[tokio::test]
    async fn dropping_the_handle_does_not_stop_the_server() {
        let (handle, receiver) = channel();
        drop(handle);

        let timed_out =
            tokio::time::timeout(std::time::Duration::from_millis(50), requested(receiver)).await;
        assert!(
            timed_out.is_err(),
            "a dropped handle must not be read as a shutdown request"
        );
    }
}

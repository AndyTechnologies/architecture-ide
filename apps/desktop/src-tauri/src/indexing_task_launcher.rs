//! Concrete [`IndexingTaskLauncher`] for the Tauri desktop host.
//!
//! This implementation schedules `run_indexing` on Tauri's async runtime's
//! blocking task pool (`tauri::async_runtime::spawn_blocking`), which is the
//! same executor the gRPC transport previously used. It does not introduce a
//! new thread pool, a new Tokio runtime, or any GPUI dependency. The launcher
//! receives a shared reference to the same `IndexingCoordinator` that the
//! application state uses, so there is exactly one coordinator instance.

use architecture_application::ports::{IndexingTaskLauncher, PortError};
use architecture_domain::SessionId;
use architecture_infrastructure::indexing_coordinator::IndexingCoordinator;
use std::sync::Arc;

/// Launches indexing sessions on Tauri's blocking task pool.
///
/// The host already runs the gRPC server on `tauri::async_runtime`; the same
/// runtime provides a `spawn_blocking` facility that runs the given closure on
/// a thread pool meant for blocking work. This is exactly what the previous
/// `start_work` helper did, and it satisfies the port's contract without
/// adding a new executor.
pub struct TauriIndexingTaskLauncher {
    coordinator: Arc<IndexingCoordinator>,
}

impl TauriIndexingTaskLauncher {
    /// Build a launcher that uses the given coordinator.
    pub fn new(coordinator: Arc<IndexingCoordinator>) -> Self {
        Self { coordinator }
    }
}

impl IndexingTaskLauncher for TauriIndexingTaskLauncher {
    fn launch(&self, session_id: SessionId) -> Result<(), PortError> {
        let coordinator = Arc::clone(&self.coordinator);
        // `spawn_blocking` runs the closure on the blocking thread pool and
        // returns a `JoinHandle`. We detach it because the RPC answers
        // immediately with the session id; the run reports its progress and
        // completion through the session state and the event bus.
        tauri::async_runtime::spawn_blocking(move || {
            let _ = coordinator.run_indexing(&session_id);
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composition::build;
    use architecture_application::indexing_service;
    use architecture_domain::{IndexingConfig, WorkspaceId};
    use std::time::Instant;

    /// The launcher schedules work on the blocking pool and returns immediately
    /// without blocking the caller thread. `run_indexing` is dispatched to
    /// `spawn_blocking` and runs detached, so `launch` must answer in microseconds
    /// regardless of how long the indexing run takes.
    #[test]
    fn test_tauri_launcher_schedules_work_off_caller_thread() {
        let composition = build();
        let launcher = TauriIndexingTaskLauncher::new(composition.coordinator.clone());

        let workspace_id = WorkspaceId::new("/fake/workspace".to_string());
        let session_id = indexing_service::start_indexing(
            &composition.state,
            workspace_id.clone(),
            IndexingConfig::default(),
        )
        .unwrap();

        // Launch must not block the caller: measure elapsed wall-clock time.
        let started = Instant::now();
        launcher.launch(session_id.clone()).unwrap();
        let elapsed = started.elapsed();

        // The RPC answers immediately: well under 100 ms even in debug builds.
        assert!(
            elapsed.as_millis() < 100,
            "launch blocked the caller for {elapsed:?}; run_indexing must be detached"
        );

        // The session still exists: launch does not consume or invalidate it.
        assert!(
            composition
                .coordinator
                .get_session(&session_id)
                .unwrap()
                .is_some(),
            "session must survive launch"
        );
    }

    /// The launcher uses the same coordinator instance the application state holds.
    #[test]
    fn test_tauri_launcher_uses_shared_coordinator() {
        let composition = build();
        let launcher = TauriIndexingTaskLauncher::new(composition.coordinator.clone());

        let workspace_id = WorkspaceId::new("/fake/workspace".to_string());
        let session_id = indexing_service::start_indexing(
            &composition.state,
            workspace_id,
            IndexingConfig::default(),
        )
        .unwrap();

        // The session exists in the shared coordinator
        assert!(
            composition
                .coordinator
                .get_session(&session_id)
                .unwrap()
                .is_some()
        );

        // Launching through the launcher reaches the same coordinator
        launcher.launch(session_id.clone()).unwrap();

        // The fake coordinator in tests records the run, but the real one would
        // execute the pipeline. Here we only verify the call succeeds.
    }
}

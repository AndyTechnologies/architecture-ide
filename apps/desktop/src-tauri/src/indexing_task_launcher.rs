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
use std::sync::atomic::{AtomicUsize, Ordering};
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
    /// Sessions launched but not yet finished: used for backpressure so the
    /// pool cannot saturate unboundedly.
    active_launches: Arc<AtomicUsize>,
}

impl TauriIndexingTaskLauncher {
    /// Build a launcher that uses the given coordinator.
    pub fn new(coordinator: Arc<IndexingCoordinator>) -> Self {
        Self {
            coordinator,
            active_launches: Arc::new(AtomicUsize::new(0)),
        }
    }
}

/// A launch would exceed the pool's capacity and is rejected.
const INDEXING_POOL_LIMIT: usize = 50;

impl IndexingTaskLauncher for TauriIndexingTaskLauncher {
    fn launch(&self, session_id: SessionId) -> Result<(), PortError> {
        // R4-003: backpressure — no more than `INDEXING_POOL_LIMIT` indexing
        // launches may run concurrently. A launch that would saturate the pool
        // is rejected immediately instead of queuing unboundedly.
        let current = self.active_launches.fetch_add(1, Ordering::SeqCst);
        if current >= INDEXING_POOL_LIMIT {
            self.active_launches.fetch_sub(1, Ordering::SeqCst);
            return Err(PortError::new("indexing pool saturated"));
        }

        let coordinator = Arc::clone(&self.coordinator);
        let active_launches = Arc::clone(&self.active_launches);
        // The observer task needs its own copies: `session_id` and `coordinator`
        // both move into the blocking closure below.
        let observer_session = session_id.clone();
        let observer_coordinator = Arc::clone(&coordinator);

        // `spawn_blocking` runs the closure on the blocking thread pool and
        // returns a `JoinHandle`. We detach it because the RPC answers
        // immediately with the session id; the run reports its progress and
        // completion through the session state and the event bus.
        let handle = tauri::async_runtime::spawn_blocking(move || {
            let result = coordinator.run_indexing(&session_id);
            // R3-03: a failed run marks its session failed/terminal instead of
            // leaving it in an ambiguous RUNNING state.
            if let Err(error) = result {
                let _ = coordinator.fail_session(&session_id, error.to_string());
            }
        });

        // R4-005: the task is detached, but a panic in it is still surfaced.
        // The observer awaits the handle without blocking the caller and marks
        // the session failed when the task panicked, then releases its slot.
        let observer_active = active_launches;
        tauri::async_runtime::spawn(async move {
            if handle.await.is_err() {
                let _ = observer_coordinator
                    .fail_session(
                        &observer_session,
                        "spawn_blocking task panicked".into(),
                    );
            }
            observer_active.fetch_sub(1, Ordering::SeqCst);
        });

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composition::build;
    use architecture_application::indexing_service;
    use architecture_domain::{IndexingConfig, IndexingStatus, WorkspaceId};
    use std::thread;
    use std::time::{Duration, Instant};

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

    /// When `run_indexing` fails, the detached task marks the session failed so
    /// it does not stay in an ambiguous RUNNING state (R3-02, R3-03).
    #[test]
    fn test_tauri_launcher_reports_indexing_failure() {
        let composition = build();
        let launcher = TauriIndexingTaskLauncher::new(composition.coordinator.clone());

        // A workspace that does not exist makes `run_indexing` fail.
        let workspace_id = WorkspaceId::new("/nonexistent/architecture-ide-workspace".to_string());
        let session_id = composition
            .coordinator
            .start_session(workspace_id.clone(), IndexingConfig::default())
            .unwrap();

        launcher.launch(session_id.clone()).unwrap();

        // The run is detached: wait for it to reach a terminal state.
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let session = composition
                .coordinator
                .get_session(&session_id)
                .unwrap()
                .expect("the session exists");
            if session.progress.status.is_terminal() {
                assert_eq!(
                    session.progress.status,
                    IndexingStatus::Failed,
                    "a failed run must mark the session failed"
                );
                assert!(
                    session.progress.message.is_some(),
                    "the failure message must be recorded"
                );
                break;
            }
            assert!(
                Instant::now() < deadline,
                "the session did not reach a terminal state after the failed run"
            );
            thread::sleep(Duration::from_millis(10));
        }

        // The session is not left active/RUNNING.
        let active = composition.coordinator.list_active_sessions().unwrap();
        assert!(
            active.iter().all(|session| session.id != session_id),
            "the failed session must not be active: {active:?}"
        );
    }
}

//! Tests for indexing coordinator.

#[cfg(test)]
mod tests {
    use super::super::indexing_coordinator::{
        IndexingCoordinator, current_timestamp, module_path_of, new_session_id,
        snapshot_adapter_versions,
    };
    use crate::language::registry::FrontendRegistry;
    use architecture_domain::IndexingConfig;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::thread;
    use std::time::{Duration, Instant};
    use tempfile::TempDir;

    pub(super) fn setup_test_workspace() -> (TempDir, PathBuf) {
        let temp_dir = TempDir::new().unwrap();
        let root = temp_dir.path().to_path_buf();

        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"test\"\nversion = \"0.1.0\"\nedition = \"2021\"",
        )
        .unwrap();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}").unwrap();
        fs::write(root.join("src/lib.rs"), "pub fn lib() {}").unwrap();

        (temp_dir, root)
    }

    fn setup_mixed_workspace() -> (TempDir, PathBuf) {
        let temp_dir = TempDir::new().unwrap();
        let root = temp_dir.path().to_path_buf();

        // Cargo project
        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"rust-pkg\"\nversion = \"0.1.0\"\nedition = \"2021\"",
        )
        .unwrap();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}").unwrap();

        // npm project
        fs::write(
            root.join("package.json"),
            r#"
{
  "name": "js-pkg",
  "version": "1.0.0",
  "dependencies": {
    "lodash": "^4.17.21"
  }
}
"#,
        )
        .unwrap();
        fs::create_dir_all(root.join("js/src")).unwrap();
        fs::write(root.join("js/src/index.js"), "console.log('hello');").unwrap();

        (temp_dir, root)
    }

    #[test]
    fn test_indexing_coordinator_creation() {
        let coordinator = IndexingCoordinator::new();

        // Should start with no sessions
        assert_eq!(coordinator.list_sessions().unwrap().len(), 0);
        assert_eq!(coordinator.list_active_sessions().unwrap().len(), 0);
    }

    #[test]
    fn test_start_session() {
        let coordinator = IndexingCoordinator::new();
        let (_temp_dir, root) = setup_test_workspace();

        let workspace_id = architecture_domain::WorkspaceId::from_path(&root);
        let config = IndexingConfig::default();

        let session_id = coordinator
            .start_session(workspace_id.clone(), config)
            .unwrap();

        assert!(!session_id.0.is_empty());

        let sessions = coordinator.list_sessions().unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].id, session_id);
        assert_eq!(sessions[0].workspace_id, workspace_id);
        assert!(!sessions[0].is_terminal());
    }

    /// Session identity is generated at the boundary now, so uniqueness is a
    /// boundary property: two ids built from the same injected instant still differ,
    /// and the historical `sess-<hex millis>-<hex counter>` shape is kept.
    #[test]
    fn test_session_ids_stay_unique_for_the_same_instant() {
        let instant = architecture_domain::Timestamp::from_millis(1_700_000_000_000);
        // `{:x}`, so the instant part is hexadecimal: `0x18bcfe56800`.
        let expected_prefix = format!("sess-{:x}-", instant.as_millis());

        let first = new_session_id(instant);
        let second = new_session_id(instant);

        assert_ne!(first, second);
        assert!(
            first.0.starts_with(&expected_prefix),
            "session id should start with expected prefix"
        );
        assert!(
            second.0.starts_with(&expected_prefix),
            "session id should start with expected prefix"
        );
        assert_eq!(
            first.0.matches('-').count(),
            2,
            "session id should keep the expected shape"
        );
    }

    /// The single clock read the coordinator performs yields a real instant, and a
    /// cancelled session records the instant of its own transition, not the start
    /// instant again.
    #[test]
    fn test_session_instants_are_read_at_the_boundary() {
        assert!(current_timestamp().as_millis() > 0);

        let coordinator = IndexingCoordinator::new();
        let (_temp_dir, root) = setup_test_workspace();
        let workspace_id = architecture_domain::WorkspaceId::from_path(&root);

        let session_id = coordinator
            .start_session(workspace_id, IndexingConfig::default())
            .unwrap();
        let started_at = coordinator
            .get_session(&session_id)
            .unwrap()
            .unwrap()
            .started_at;
        assert!(started_at.as_millis() > 0);
        assert_eq!(
            coordinator
                .get_session(&session_id)
                .unwrap()
                .unwrap()
                .completed_at,
            None
        );

        coordinator.cancel_session(&session_id).unwrap();

        let cancelled = coordinator.get_session(&session_id).unwrap().unwrap();
        assert_eq!(cancelled.started_at, started_at);
        assert!(
            cancelled
                .completed_at
                .expect("cancelled session has an instant")
                >= started_at
        );
    }

    #[test]
    fn test_multiple_sessions() {
        let coordinator = IndexingCoordinator::new();
        let (_temp_dir1, root1) = setup_test_workspace();
        let (_temp_dir2, root2) = setup_test_workspace();

        let ws1_id = architecture_domain::WorkspaceId::from_path(&root1);
        let ws2_id = architecture_domain::WorkspaceId::from_path(&root2);
        let config = IndexingConfig::default();

        let session1 = coordinator
            .start_session(ws1_id.clone(), config.clone())
            .unwrap();
        let session2 = coordinator.start_session(ws2_id.clone(), config).unwrap();

        assert_ne!(session1, session2);

        let sessions = coordinator.list_sessions().unwrap();
        assert_eq!(sessions.len(), 2);

        let active = coordinator.list_active_sessions().unwrap();
        assert_eq!(active.len(), 2);
    }

    #[test]
    fn test_cancel_session() {
        let coordinator = IndexingCoordinator::new();
        let (_temp_dir, root) = setup_test_workspace();

        let workspace_id = architecture_domain::WorkspaceId::from_path(&root);
        let config = IndexingConfig::default();

        let session_id = coordinator.start_session(workspace_id, config).unwrap();

        // Cancel the session
        coordinator.cancel_session(&session_id).unwrap();

        let session = coordinator.get_session(&session_id).unwrap().unwrap();
        assert!(session.is_terminal());
        assert_eq!(
            session.progress.status,
            architecture_domain::IndexingStatus::Cancelled
        );

        // Active sessions should not include cancelled
        assert_eq!(coordinator.list_active_sessions().unwrap().len(), 0);
    }

    #[test]
    fn test_cancel_nonexistent_session() {
        let coordinator = IndexingCoordinator::new();
        let fake_id = architecture_domain::SessionId::from_string("fake-session-id".to_string());

        let result = coordinator.cancel_session(&fake_id);
        assert!(result.is_err());
    }

    #[test]
    fn test_retry_session_creates_new_session() {
        let coordinator = IndexingCoordinator::new();
        let (_temp_dir, root) = setup_test_workspace();

        let workspace_id = architecture_domain::WorkspaceId::from_path(&root);
        let config = IndexingConfig::default();

        let session_id = coordinator
            .start_session(workspace_id.clone(), config)
            .unwrap();
        coordinator.cancel_session(&session_id).unwrap();

        let retry_id = coordinator.retry_session(&session_id).unwrap();

        assert_ne!(retry_id, session_id);
        let retried = coordinator.get_session(&retry_id).unwrap().unwrap();
        assert_eq!(retried.workspace_id, workspace_id);
        assert!(!retried.is_terminal());

        // The original session keeps its terminal state.
        let original = coordinator.get_session(&session_id).unwrap().unwrap();
        assert_eq!(
            original.progress.status,
            architecture_domain::IndexingStatus::Cancelled
        );
    }

    #[test]
    fn test_retry_nonexistent_session_fails() {
        let coordinator = IndexingCoordinator::new();
        let fake_id = architecture_domain::SessionId::from_string("fake-session-id".to_string());

        let result = coordinator.retry_session(&fake_id);

        assert!(result.is_err());
    }

    /// The snapshot's adapter axis, pinned (RFC-003 §8.6): the four manifest adapters
    /// plus one pair per language frontend. Registering a frontend pair is what makes
    /// its version an identity input, so the list is asserted here instead of staying
    /// implicit in the run that builds it.
    #[test]
    fn test_snapshot_adapters_pin_the_frontend_pairs() {
        assert_eq!(
            snapshot_adapter_versions(&FrontendRegistry::with_defaults()),
            vec![
                ("cargo".to_string(), "0.1.0".to_string()),
                ("npm".to_string(), "0.1.0".to_string()),
                ("pnpm".to_string(), "0.1.0".to_string()),
                ("typescript".to_string(), "0.1.0".to_string()),
                ("rust-frontend".to_string(), "0.2.0".to_string()),
                ("ts-frontend".to_string(), "0.2.0".to_string()),
            ]
        );
    }

    /// The module path pass 2 hands a frontend is the workspace-relative path without its
    /// extension, with `::` between the segments. Pinned because a frontend's subject keys
    /// are built on it, and the run has no crate-root resolution yet (that is pass 3).
    #[test]
    fn test_module_path_is_the_relative_path_without_its_extension() {
        assert_eq!(module_path_of("src/lib.rs"), "src::lib");
        assert_eq!(module_path_of("src/app.ts"), "src::app");
        assert_eq!(module_path_of("lib.rs"), "lib");
        // A dot earlier in the path is part of a segment, not the extension separator.
        assert_eq!(module_path_of("dir.with.dot/file"), "dir.with.dot::file");
    }

    /// The other half of the same rule: each pair is an identity input, so an inventory
    /// identified with it and without it is two different `SnapshotId` values.
    #[test]
    fn test_frontend_pair_participates_in_the_snapshot_id() {
        let full = snapshot_adapter_versions(&FrontendRegistry::with_defaults());

        let identify = |adapters: &[(String, String)]| {
            architecture_ir::identity::snapshot_id(&architecture_ir::identity::SnapshotIdentity {
                workspace: "workspace:///",
                files: &[],
                config_hash: [0u8; 32],
                analyzer_version: "0.1.0",
                adapters,
                schema_version: 1,
            })
        };

        for frontend in ["rust-frontend", "ts-frontend"] {
            let without: Vec<(String, String)> = full
                .iter()
                .filter(|(id, _)| id != frontend)
                .cloned()
                .collect();
            assert_ne!(identify(&full), identify(&without), "{frontend}");
        }
    }

    #[test]
    fn test_thread_pool_shared() {
        let coordinator1 = IndexingCoordinator::new();
        let coordinator2 = IndexingCoordinator::new();

        // Both should use the same global thread pool
        assert!(std::ptr::eq(
            coordinator1.thread_pool(),
            coordinator2.thread_pool()
        ));
    }

    #[test]
    fn test_manifest_registry_shared() {
        let coordinator = IndexingCoordinator::new();
        let registry = coordinator.manifest_registry();

        // Should have all default adapters registered
        assert!(
            registry
                .find_for_file(&PathBuf::from("Cargo.toml"))
                .is_some()
        );
        assert!(
            registry
                .find_for_file(&PathBuf::from("package.json"))
                .is_some()
        );
        assert!(
            registry
                .find_for_file(&PathBuf::from("pnpm-workspace.yaml"))
                .is_some()
        );
        assert!(
            registry
                .find_for_file(&PathBuf::from("tsconfig.json"))
                .is_some()
        );
    }

    #[test]
    fn test_run_indexing_simple() {
        let coordinator = IndexingCoordinator::new();
        let (_temp_dir, root) = setup_test_workspace();

        let workspace_id = architecture_domain::WorkspaceId::from_path(&root);
        let config = IndexingConfig::default();

        let session_id = coordinator.start_session(workspace_id, config).unwrap();

        // Run indexing
        let result = coordinator.run_indexing(&session_id);
        assert!(result.is_ok());

        let session = coordinator.get_session(&session_id).unwrap().unwrap();
        assert_eq!(
            session.progress.status,
            architecture_domain::IndexingStatus::Completed
        );
        assert!(session.snapshot_id.is_some());
        assert!(session.progress.total_files > 0);
        assert_eq!(
            session.progress.processed_files,
            session.progress.total_files
        );
    }

    #[test]
    fn test_run_indexing_mixed_workspace() {
        let coordinator = IndexingCoordinator::new();
        let (_temp_dir, root) = setup_mixed_workspace();

        let workspace_id = architecture_domain::WorkspaceId::from_path(&root);
        let config = IndexingConfig::default();

        let session_id = coordinator.start_session(workspace_id, config).unwrap();

        let result = coordinator.run_indexing(&session_id);
        assert!(result.is_ok());

        let session = coordinator.get_session(&session_id).unwrap().unwrap();
        assert_eq!(
            session.progress.status,
            architecture_domain::IndexingStatus::Completed
        );

        // Should have found both Rust and JS files
        assert!(session.progress.total_files >= 3); // Cargo.toml, package.json, src files
    }

    #[test]
    fn test_concurrent_indexing_two_workspaces() {
        let coordinator = Arc::new(IndexingCoordinator::new());
        let (_temp_dir1, root1) = setup_test_workspace();
        let (_temp_dir2, root2) = setup_test_workspace();

        let ws1_id = architecture_domain::WorkspaceId::from_path(&root1);
        let ws2_id = architecture_domain::WorkspaceId::from_path(&root2);
        let config = IndexingConfig::default();

        let coord1 = coordinator.clone();
        let coord2 = coordinator.clone();
        let config1 = config.clone();
        let config2 = config;

        let session1 = coord1.start_session(ws1_id, config1).unwrap();
        let session2 = coord2.start_session(ws2_id, config2).unwrap();

        // Run both concurrently using threads
        let session1_clone = session1.clone();
        let session2_clone = session2.clone();
        let handle1 = thread::spawn(move || coord1.run_indexing(&session1_clone));
        let handle2 = thread::spawn(move || coord2.run_indexing(&session2_clone));

        let result1 = handle1.join().unwrap();
        let result2 = handle2.join().unwrap();

        assert!(result1.is_ok());
        assert!(result2.is_ok());

        // Both should complete
        let s1 = coordinator.get_session(&session1).unwrap().unwrap();
        let s2 = coordinator.get_session(&session2).unwrap().unwrap();
        assert_eq!(
            s1.progress.status,
            architecture_domain::IndexingStatus::Completed
        );
        assert_eq!(
            s2.progress.status,
            architecture_domain::IndexingStatus::Completed
        );
    }

    #[test]
    fn test_progress_is_monotonic_during_indexing() {
        let temp_dir = TempDir::new().unwrap();
        let root = temp_dir.path().to_path_buf();

        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"many-files\"\nversion = \"0.1.0\"\nedition = \"2021\"",
        )
        .unwrap();
        fs::create_dir_all(root.join("src")).unwrap();
        for index in 0..512 {
            fs::write(
                root.join("src").join(format!("file_{index:03}.rs")),
                "pub fn f() {}\n",
            )
            .unwrap();
        }

        let coordinator = Arc::new(IndexingCoordinator::new());
        let workspace_id = architecture_domain::WorkspaceId::from_path(&root);
        let session_id = coordinator
            .start_session(workspace_id, IndexingConfig::default())
            .unwrap();

        let worker = coordinator.clone();
        let worker_session = session_id.clone();
        let handle = thread::spawn(move || worker.run_indexing(&worker_session));

        let mut last_processed = 0;
        let started = Instant::now();
        let mut finished = None;
        while started.elapsed() < Duration::from_secs(60) {
            if let Some(session) = coordinator.get_session(&session_id).unwrap() {
                assert!(
                    session.progress.processed_files >= last_processed,
                    "progress regressed from {} to {}",
                    last_processed,
                    session.progress.processed_files
                );
                assert!(
                    session.progress.processed_files <= session.progress.total_files,
                    "processed {} exceeded total {}",
                    session.progress.processed_files,
                    session.progress.total_files
                );
                last_processed = session.progress.processed_files;

                if session.is_terminal() {
                    finished = Some(session);
                    break;
                }
            }
            thread::sleep(Duration::from_millis(1));
        }

        handle.join().unwrap().unwrap();
        let session = finished.expect("indexing did not finish within the timeout");

        assert_eq!(
            session.progress.status,
            architecture_domain::IndexingStatus::Completed
        );
        assert_eq!(
            session.progress.processed_files,
            session.progress.total_files
        );
        assert!(session.snapshot_id.is_some());
        assert!(session.progress.total_files > 512);
    }

    pub(super) fn setup_large_workspace(file_count: usize) -> (TempDir, PathBuf) {
        let temp_dir = TempDir::new().unwrap();
        let root = temp_dir.path().to_path_buf();

        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"many-files\"\nversion = \"0.1.0\"\nedition = \"2021\"",
        )
        .unwrap();
        fs::create_dir_all(root.join("src")).unwrap();
        for index in 0..file_count {
            fs::write(
                root.join("src").join(format!("file_{index:05}.rs")),
                "pub fn f() {}\n",
            )
            .unwrap();
        }

        (temp_dir, root)
    }

    #[test]
    fn test_remove_session_drops_session_and_token() {
        let coordinator = IndexingCoordinator::new();
        let (_temp_dir, root) = setup_test_workspace();
        let workspace_id = architecture_domain::WorkspaceId::from_path(&root);
        let config = IndexingConfig::default();

        let session_id = coordinator
            .start_session(workspace_id.clone(), config.clone())
            .unwrap();

        assert!(coordinator.remove_session(&session_id).unwrap());
        assert!(coordinator.get_session(&session_id).unwrap().is_none());
        assert!(coordinator.cancel_session(&session_id).is_err());
        assert!(!coordinator.remove_session(&session_id).unwrap());

        // The dropped session no longer blocks a new one for the same workspace.
        let replacement = coordinator.start_session(workspace_id, config).unwrap();
        assert_ne!(replacement, session_id);
    }

    #[test]
    fn test_second_session_for_same_workspace_is_rejected() {
        let coordinator = IndexingCoordinator::new();
        let (_temp_dir, root) = setup_test_workspace();
        let workspace_id = architecture_domain::WorkspaceId::from_path(&root);
        let config = IndexingConfig::default();

        let first = coordinator
            .start_session(workspace_id.clone(), config.clone())
            .unwrap();

        let error = coordinator
            .start_session(workspace_id.clone(), config.clone())
            .expect_err("a second concurrent session for one workspace must be rejected");
        match error {
            crate::error::AppError::Internal { message } => assert_eq!(
                message,
                format!(
                    "indexing session already active for workspace: {}",
                    workspace_id.0
                )
            ),
            other => panic!("unexpected error variant: {other}"),
        }

        // The rejected attempt must not register a session.
        assert_eq!(coordinator.list_sessions().unwrap().len(), 1);

        // Once the first session is terminal a new one is allowed.
        coordinator.cancel_session(&first).unwrap();
        let second = coordinator
            .start_session(workspace_id, config)
            .expect("starting after the first session became terminal");
        assert_ne!(second, first);
        assert_eq!(coordinator.list_sessions().unwrap().len(), 2);
    }

    #[test]
    fn test_update_session_status_never_overwrites_terminal_status() {
        let coordinator = IndexingCoordinator::new();
        let (_temp_dir, root) = setup_test_workspace();
        let session_id = coordinator
            .start_session(
                architecture_domain::WorkspaceId::from_path(&root),
                IndexingConfig::default(),
            )
            .unwrap();

        coordinator.cancel_session(&session_id).unwrap();
        coordinator
            .update_session_status(
                &session_id,
                architecture_domain::IndexingStatus::Discovering,
                Some("late update".into()),
            )
            .unwrap();

        let session = coordinator.get_session(&session_id).unwrap().unwrap();
        assert_eq!(
            session.progress.status,
            architecture_domain::IndexingStatus::Cancelled
        );
        assert!(session.is_terminal());
    }

    #[test]
    fn test_cancel_during_run_indexing_prevents_publication() {
        let (_temp_dir, root) = setup_large_workspace(1200);
        let coordinator = Arc::new(IndexingCoordinator::new());
        let session_id = coordinator
            .start_session(
                architecture_domain::WorkspaceId::from_path(&root),
                IndexingConfig::default(),
            )
            .unwrap();

        let worker = coordinator.clone();
        let worker_session = session_id.clone();
        let handle = thread::spawn(move || worker.run_indexing(&worker_session));

        // Deterministic handshake on the progress counter (no sleeps): wait until
        // the worker has processed at least one file, then cancel from this thread.
        // The snapshot is only published after every batch, so a session observed
        // mid-progress is necessarily still running.
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            let session = coordinator
                .get_session(&session_id)
                .unwrap()
                .expect("the session must stay registered while indexing runs");
            if session.progress.processed_files > 0 {
                assert!(
                    !session.is_terminal(),
                    "indexing finished before the cancel handshake could run"
                );
                break;
            }
            assert!(
                Instant::now() < deadline,
                "indexing never reported progress, so cancellation could not be observed"
            );
            std::hint::spin_loop();
        }

        coordinator.cancel_session(&session_id).unwrap();
        handle.join().unwrap().unwrap();

        let session = coordinator.get_session(&session_id).unwrap().unwrap();
        assert_eq!(
            session.progress.status,
            architecture_domain::IndexingStatus::Cancelled
        );
        assert!(
            session.snapshot_id.is_none(),
            "cancelled work must never publish a snapshot"
        );

        // A late status update must not resurrect the terminal state.
        coordinator
            .update_session_status(
                &session_id,
                architecture_domain::IndexingStatus::Hashing,
                Some("late update".into()),
            )
            .unwrap();
        let session = coordinator.get_session(&session_id).unwrap().unwrap();
        assert_eq!(
            session.progress.status,
            architecture_domain::IndexingStatus::Cancelled
        );
        assert!(session.snapshot_id.is_none());
    }

    // ---- Structured warnings (S5) ----

    /// Fixture with one file per non-analyzable classification.
    fn setup_workspace_with_unanalyzable_files() -> (TempDir, PathBuf) {
        let temp_dir = TempDir::new().unwrap();
        let root = temp_dir.path().to_path_buf();

        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"warned\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        // Not UTF-8, so it can never be analyzed as text.
        fs::write(root.join("blob.bin"), [0xFF, 0xFE, 0xFD, 0xFC]).unwrap();

        (temp_dir, root)
    }

    pub(super) fn quick_config() -> IndexingConfig {
        IndexingConfig {
            max_file_size: 8,
            ..IndexingConfig::default()
        }
    }

    #[test]
    fn test_run_indexing_records_warnings_for_unanalyzable_files() {
        let (_temp_dir, root) = setup_workspace_with_unanalyzable_files();
        let coordinator = IndexingCoordinator::new();
        let session_id = coordinator
            .start_session(
                architecture_domain::WorkspaceId::from_path(&root),
                quick_config(),
            )
            .unwrap();

        coordinator.run_indexing(&session_id).unwrap();

        let session = coordinator.get_session(&session_id).unwrap().unwrap();
        assert_eq!(
            session.progress.status,
            architecture_domain::IndexingStatus::Completed
        );

        let codes: Vec<architecture_domain::WarningCode> = session
            .warnings
            .iter()
            .map(|warning| warning.code)
            .collect();
        assert!(
            codes.contains(&architecture_domain::WarningCode::BinaryFileSkipped),
            "binary content must warn, got {:?}",
            codes
        );
        assert!(
            codes.contains(&architecture_domain::WarningCode::FileTooLarge),
            "oversized files must warn, got {:?}",
            codes
        );

        assert_eq!(session.progress.warning_count, session.warnings.len());
        assert_eq!(session.progress.error_count, 0);
        assert!(session.warnings.iter().all(|warning| {
            warning
                .file_path
                .as_deref()
                .is_some_and(|path| !path.is_empty())
        }));
    }

    #[test]
    fn test_run_indexing_records_warnings_for_ignored_files() {
        let (_temp_dir, root) = setup_workspace_with_unanalyzable_files();
        fs::write(root.join("README.md"), "# documented\n").unwrap();
        let coordinator = IndexingCoordinator::new();
        let config = IndexingConfig {
            custom_ignore_patterns: vec!["*.md".to_string()],
            ..IndexingConfig::default()
        };
        let session_id = coordinator
            .start_session(architecture_domain::WorkspaceId::from_path(&root), config)
            .unwrap();

        coordinator.run_indexing(&session_id).unwrap();

        let session = coordinator.get_session(&session_id).unwrap().unwrap();
        let excluded: Vec<_> = session
            .warnings
            .by_code(architecture_domain::WarningCode::ExcludedByIgnoreRule);
        assert!(
            excluded
                .iter()
                .any(|warning| warning.file_path.as_deref() == Some("README.md")),
            "the ignored file must be reported, got {:?}",
            session.warnings.iter().collect::<Vec<_>>()
        );
        assert!(
            excluded
                .iter()
                .all(|warning| warning.severity == architecture_domain::Severity::Info)
        );
        // Exclusions are expected policy outcomes, not errors.
        assert_eq!(session.progress.error_count, 0);
    }

    /// Warnings are part of the run, so two runs over the same workspace produce
    /// the same diagnostics with the same identities.
    #[test]
    fn test_session_warnings_carry_deterministic_ids() {
        let (_temp_dir, root) = setup_workspace_with_unanalyzable_files();
        let coordinator = IndexingCoordinator::new();
        let workspace_id = architecture_domain::WorkspaceId::from_path(&root);

        let first_session = coordinator
            .start_session(workspace_id.clone(), quick_config())
            .unwrap();
        coordinator.run_indexing(&first_session).unwrap();
        let first = coordinator.get_session(&first_session).unwrap().unwrap();

        let first_ids: Vec<String> = first
            .warnings
            .iter()
            .map(|warning| warning.id.0.clone())
            .collect();
        assert!(
            !first_ids.is_empty(),
            "the fixture must produce at least one warning"
        );

        // The first session completed, so a new session for the same workspace is
        // allowed and must reproduce the same diagnostics.
        let second_session = coordinator
            .start_session(workspace_id, quick_config())
            .unwrap();
        coordinator.run_indexing(&second_session).unwrap();
        let second = coordinator.get_session(&second_session).unwrap().unwrap();

        let second_ids: Vec<String> = second
            .warnings
            .iter()
            .map(|warning| warning.id.0.clone())
            .collect();
        assert_eq!(first_ids, second_ids);
    }

    /// A cancelled run keeps the diagnostics it collected before stopping.
    #[test]
    fn test_cancelled_session_keeps_diagnostics() {
        let (_temp_dir, root) = setup_large_workspace(1200);
        fs::write(root.join("blob.bin"), [0xFF, 0xFE]).unwrap();

        let coordinator = Arc::new(IndexingCoordinator::new());
        let session_id = coordinator
            .start_session(
                architecture_domain::WorkspaceId::from_path(&root),
                IndexingConfig::default(),
            )
            .unwrap();

        let worker = coordinator.clone();
        let worker_session = session_id.clone();
        let handle = thread::spawn(move || worker.run_indexing(&worker_session));

        // Deterministic handshake: discovery records the binary warning before the
        // hashing stage starts, so a session with a warning is necessarily running.
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            let session = coordinator
                .get_session(&session_id)
                .unwrap()
                .expect("the session must stay registered while indexing runs");
            if session.progress.warning_count > 0 {
                assert!(
                    !session.is_terminal(),
                    "indexing finished before the cancel handshake could run"
                );
                break;
            }
            assert!(
                Instant::now() < deadline,
                "no warning was recorded, so cancellation could not be observed"
            );
            std::hint::spin_loop();
        }

        coordinator.cancel_session(&session_id).unwrap();
        handle.join().unwrap().unwrap();

        let session = coordinator.get_session(&session_id).unwrap().unwrap();
        assert_eq!(
            session.progress.status,
            architecture_domain::IndexingStatus::Cancelled
        );
        assert!(
            !session.warnings.is_empty(),
            "a cancelled run must keep its diagnostics"
        );
        assert!(session.progress.warning_count > 0);
        assert!(session.snapshot_id.is_none());
    }

    #[test]
    fn test_walk_errors_become_internal_error_warnings() {
        use super::super::indexing_coordinator::diagnostic_warnings;
        use super::super::walker::DiscoveryDiagnostic;

        let workspace_id = architecture_domain::WorkspaceId::new("/workspace".to_string());
        let warnings = diagnostic_warnings(
            &workspace_id,
            &[DiscoveryDiagnostic::WalkError {
                path: Some("src".to_string()),
                message: "permission denied".to_string(),
            }],
        );

        assert_eq!(warnings.len(), 1);
        assert_eq!(
            warnings[0].code,
            architecture_domain::WarningCode::InternalError
        );
        assert_eq!(warnings[0].severity, architecture_domain::Severity::Error);
        assert_eq!(warnings[0].file_path.as_deref(), Some("src"));
        assert_eq!(warnings[0].message, "permission denied");
    }

    #[test]
    fn test_classification_warning_code_mapping() {
        use super::super::indexing_coordinator::classification_warnings;
        use super::super::walker::ClassifiedFile;
        use architecture_domain::WarningCode;
        use architecture_domain::workspace::FileClassification;

        let workspace_id = architecture_domain::WorkspaceId::new("/workspace".to_string());
        let cases = [
            (
                FileClassification::Oversized,
                Some(WarningCode::FileTooLarge),
            ),
            (
                FileClassification::Binary,
                Some(WarningCode::BinaryFileSkipped),
            ),
            (
                FileClassification::Unreadable,
                Some(WarningCode::FileUnreadable),
            ),
            (FileClassification::SourceCode, None),
            (FileClassification::Manifest, None),
            (FileClassification::ProjectConfiguration, None),
            (FileClassification::IgnoreConfiguration, None),
            (FileClassification::OtherText, None),
            (FileClassification::Unsupported, None),
        ];

        for (classification, expected) in cases {
            let file = ClassifiedFile {
                path: PathBuf::from("file.txt"),
                relative_path: "file.txt".to_string(),
                classification,
                size: 12,
                reason: Some("because".to_string()),
            };
            let warnings = classification_warnings(&workspace_id, std::slice::from_ref(&file));

            match expected {
                Some(code) => {
                    assert_eq!(warnings.len(), 1, "{classification:?} must warn");
                    assert_eq!(warnings[0].code, code);
                    assert_eq!(warnings[0].file_path.as_deref(), Some("file.txt"));
                    assert_eq!(warnings[0].message, "because");
                    assert_eq!(warnings[0].severity, architecture_domain::Severity::Warning);
                }
                None => assert!(warnings.is_empty(), "{classification:?} must not warn"),
            }
        }
    }

    /// A file that could not be read is recorded as unreadable and never carries a
    /// zero hash presented as verified content.
    #[test]
    fn test_unreadable_file_never_gets_a_verified_hash() {
        use super::super::indexing_coordinator::snapshot_entry;
        use super::super::walker::ClassifiedFile;
        use architecture_domain::workspace::FileClassification;

        let file = ClassifiedFile {
            path: PathBuf::from("src/secret.rs"),
            relative_path: "src/secret.rs".to_string(),
            classification: FileClassification::SourceCode,
            size: 32,
            reason: None,
        };
        let hash_result = Err(crate::error::AppError::Internal {
            message: "content could not be read: permission denied".to_string(),
        });

        let entry = snapshot_entry(&file, &hash_result);

        assert_eq!(entry.classification, FileClassification::Unreadable);
        assert!(!entry.admitted);
        assert!(!entry.parsed);
        assert_eq!(entry.content_hash, [0u8; 32]);
        assert!(
            entry
                .skip_reason
                .as_deref()
                .is_some_and(|reason| reason.contains("permission denied")),
            "unexpected reason: {:?}",
            entry.skip_reason
        );
    }

    /// `modified` is filled from the file metadata where the file is read, not from
    /// a clock in the domain, and it is the domain's millisecond instant; a file
    /// whose metadata cannot be read carries the epoch rather than an invented
    /// instant.
    #[test]
    fn test_snapshot_entry_fills_modified_from_file_metadata_in_milliseconds() {
        use super::super::indexing_coordinator::snapshot_entry;
        use super::super::walker::ClassifiedFile;
        use architecture_domain::Timestamp;
        use architecture_domain::workspace::FileClassification;

        let (_temp_dir, root) = setup_test_workspace();
        let path = root.join("src/main.rs");
        let expected_millis = fs::metadata(&path)
            .unwrap()
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;

        let file = ClassifiedFile {
            path: path.clone(),
            relative_path: "src/main.rs".to_string(),
            classification: FileClassification::SourceCode,
            size: 13,
            reason: None,
        };

        let entry = snapshot_entry(&file, &Ok([1u8; 32]));

        assert_eq!(entry.modified, Timestamp::from_millis(expected_millis));

        let missing = ClassifiedFile {
            path: root.join("src/gone.rs"),
            relative_path: "src/gone.rs".to_string(),
            classification: FileClassification::SourceCode,
            size: 0,
            reason: None,
        };

        assert_eq!(
            snapshot_entry(&missing, &Ok([2u8; 32])).modified,
            Timestamp::EPOCH
        );
    }

    #[test]
    fn test_deterministic_session_ids() {
        // Phase 1 §10.6 forbids two concurrent sessions for one workspace, so
        // session-id uniqueness is asserted across two distinct workspaces.
        let (_temp_dir1, root1) = setup_test_workspace();
        let (_temp_dir2, root2) = setup_test_workspace();

        let coordinator = IndexingCoordinator::new();
        let workspace1 = architecture_domain::WorkspaceId::from_path(&root1);
        let workspace2 = architecture_domain::WorkspaceId::from_path(&root2);
        let config = IndexingConfig::default();

        assert_ne!(workspace1, workspace2, "fixtures must be distinct");

        let session1 = coordinator
            .start_session(workspace1, config.clone())
            .unwrap();
        let session2 = coordinator.start_session(workspace2, config).unwrap();

        // Both should have valid format
        assert!(session1.0.starts_with("sess-"));
        assert!(session2.0.starts_with("sess-"));

        // Should be different
        assert_ne!(session1, session2);
    }
}

#[cfg(test)]
mod session_stream_tests {
    use super::tests::{quick_config, setup_large_workspace, setup_test_workspace};
    use crate::indexing_coordinator::IndexingCoordinator;
    use architecture_application::ports::SessionCoordinator;
    use architecture_application::session_event::{
        SessionEvent, SessionEventPayload, SessionWatch, WatchEnd, WatchPoll,
    };
    use architecture_domain::IndexingConfig;
    use std::path::PathBuf;
    use tempfile::TempDir;

    fn workspace_id(root: &std::path::Path) -> architecture_domain::WorkspaceId {
        architecture_domain::WorkspaceId::from_path(root)
    }

    fn pull_one(watch: &mut dyn SessionWatch) -> SessionEvent {
        match watch.pull() {
            WatchPoll::Event(event) => event,
            other => panic!("expected an event, got {other:?}"),
        }
    }

    /// Drain a watch that has already ended.
    fn drain_ended(watch: &mut dyn SessionWatch) -> (Vec<SessionEvent>, WatchEnd) {
        let mut events = Vec::new();
        loop {
            match watch.pull() {
                WatchPoll::Event(event) => events.push(event),
                WatchPoll::Finished(end) => return (events, end),
                WatchPoll::Poisoned { lock } => {
                    panic!("this bus is not poisoned, but {lock} was reported")
                }
            }
        }
    }

    /// The coordinator emits into the bus: a run is observable while it happens, its
    /// sequences are contiguous, it ends with one terminal payload, and the newest
    /// event describes exactly the state `get_session` holds.
    #[test]
    fn test_run_indexing_publishes_the_whole_run_into_the_bus() {
        let coordinator = IndexingCoordinator::new();
        let (_temp_dir, root): (TempDir, PathBuf) = setup_test_workspace();
        let session_id = coordinator
            .start_session(workspace_id(&root), IndexingConfig::default())
            .unwrap();

        // Open the watch before the run starts: the stream must carry the run, not
        // only its final snapshot.
        let mut watch = coordinator
            .watch_session(&session_id, 0)
            .expect("a started session is watchable");
        let opening = pull_one(&mut *watch);
        assert!(matches!(opening.payload, SessionEventPayload::Snapshot(_)));

        coordinator.run_indexing(&session_id).unwrap();

        let (events, end) = drain_ended(&mut *watch);
        assert_eq!(end, WatchEnd::Terminal, "a completed run closes the stream");
        assert!(
            !events.is_empty(),
            "the run must publish its progress, not only its final state"
        );

        // Gap-free and strictly increasing from the opening snapshot onwards.
        let mut expected = opening.sequence;
        for event in &events {
            expected += 1;
            assert_eq!(
                event.sequence, expected,
                "every published event advances the sequence by exactly one"
            );
        }

        // A status change travelled as a delta, never as a snapshot that would
        // replace the watcher's state mid-run.
        assert!(
            events
                .iter()
                .any(|event| matches!(event.payload, SessionEventPayload::Delta(_)))
        );

        let session = coordinator.get_session(&session_id).unwrap().unwrap();
        let terminal = events.last().unwrap();
        assert!(terminal.payload.is_terminal());
        match &terminal.payload {
            SessionEventPayload::Terminal(terminal) => {
                assert_eq!(
                    terminal.status,
                    architecture_domain::IndexingStatus::Completed
                );
                assert_eq!(terminal.snapshot_id, session.snapshot_id);
            }
            other => panic!("the last event must be the terminal payload, got {other:?}"),
        }

        // The bus's own state and the coordinator's session map must not drift: the
        // newest snapshot is the session.
        let mut current = coordinator.watch_session(&session_id, 0).unwrap();
        let snapshot = pull_one(&mut *current);
        assert_eq!(
            snapshot.sequence, terminal.sequence,
            "nothing may be published after the terminal payload"
        );
        match &snapshot.payload {
            SessionEventPayload::Snapshot(state) => {
                assert!(state.terminal);
                assert_eq!(state.status, session.progress.status);
                assert_eq!(state.progress, session.progress);
                assert_eq!(state.warnings, session.warnings);
                assert_eq!(state.snapshot_id, session.snapshot_id);
            }
            other => panic!("expected the newest snapshot, got {other:?}"),
        }
    }

    /// §9 (a) and ST-9: disconnecting the observer is not cancelling the work.
    #[test]
    fn test_dropping_a_watch_does_not_cancel_the_indexing() {
        let coordinator = IndexingCoordinator::new();
        let (_temp_dir, root): (TempDir, PathBuf) = setup_test_workspace();
        let session_id = coordinator
            .start_session(workspace_id(&root), IndexingConfig::default())
            .unwrap();

        let watch = coordinator.watch_session(&session_id, 0).unwrap();
        drop(watch);
        assert_eq!(
            coordinator
                .session_bus()
                .subscriber_count(&session_id)
                .unwrap(),
            0
        );

        // The run still finishes, publishes its snapshot and reports the same state it
        // always did.
        coordinator.run_indexing(&session_id).unwrap();

        let session = coordinator.get_session(&session_id).unwrap().unwrap();
        assert!(session.is_terminal());
        assert_eq!(
            session.progress.status,
            architecture_domain::IndexingStatus::Completed
        );
        assert!(
            session.snapshot_id.is_some(),
            "a run nobody watched still publishes its snapshot"
        );
        assert_eq!(
            coordinator
                .session_bus()
                .subscriber_count(&session_id)
                .unwrap(),
            0
        );
    }

    /// §9 (b) and ST-9: `CancelIndexing` reaches the cancelled terminal state with
    /// zero observers attached, and reconnecting shows it without reopening it.
    #[test]
    fn test_cancelling_with_no_observers_reaches_the_terminal_state() {
        let coordinator = IndexingCoordinator::new();
        let (_temp_dir, root): (TempDir, PathBuf) = setup_test_workspace();
        let session_id = coordinator
            .start_session(workspace_id(&root), IndexingConfig::default())
            .unwrap();
        assert_eq!(
            coordinator
                .session_bus()
                .subscriber_count(&session_id)
                .unwrap(),
            0
        );

        coordinator.cancel_session(&session_id).unwrap();

        let mut watch = coordinator.watch_session(&session_id, 0).unwrap();
        let (events, end) = drain_ended(&mut *watch);
        assert_eq!(end, WatchEnd::Terminal);
        assert_eq!(events.len(), 1, "a finished session replays its state once");
        match &events[0].payload {
            SessionEventPayload::Snapshot(state) => {
                assert!(state.terminal);
                assert_eq!(state.status, architecture_domain::IndexingStatus::Cancelled);
                assert_eq!(
                    state.snapshot_id, None,
                    "a cancelled run publishes no snapshot id"
                );
            }
            other => panic!("expected the terminal snapshot, got {other:?}"),
        }

        // Reconnecting does not reopen the cancelled session.
        let mut again = coordinator.watch_session(&session_id, 0).unwrap();
        let (replayed, end) = drain_ended(&mut *again);
        assert_eq!(end, WatchEnd::Terminal);
        assert_eq!(replayed.len(), 1);
    }

    /// §7 rule 5 and ST-7 at the coordinator level: a run over many files finishes
    /// while a watcher that never pulls is attached, and that watcher is closed as
    /// lagged instead of stalling the pipeline.
    #[test]
    fn test_the_run_completes_while_a_watcher_never_pulls() {
        let coordinator = IndexingCoordinator::new();
        let (_temp_dir, root): (TempDir, PathBuf) = setup_large_workspace(400);
        let session_id = coordinator
            .start_session(workspace_id(&root), quick_config())
            .unwrap();

        // The watcher never pulls: every publish must land in a bounded queue and be
        // dropped, resynced or closed, never awaited.
        let mut watch = coordinator.watch_session(&session_id, 0).unwrap();
        coordinator.run_indexing(&session_id).unwrap();

        let session = coordinator.get_session(&session_id).unwrap().unwrap();
        assert_eq!(
            session.progress.status,
            architecture_domain::IndexingStatus::Completed,
            "a stalled observer must not stop the run"
        );

        let (events, end) = drain_ended(&mut *watch);
        assert_eq!(
            end,
            WatchEnd::Lagged,
            "the stalled watcher is closed with the lagged end the transport reports as \
             RESOURCE_EXHAUSTED"
        );
        assert!(
            events
                .iter()
                .any(|event| matches!(event.payload, SessionEventPayload::Snapshot(_))),
            "the stalled watcher still receives its one resync snapshot"
        );
    }
}

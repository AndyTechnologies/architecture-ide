//! The composition root: the one place that names concrete adapters.
//!
//! `architecture-application` declares the ports and never names an adapter, and
//! `architecture-infrastructure` implements them; the wiring belongs here, in the
//! host that may name every layer. `run` calls [`build`] once at bootstrap and
//! registers the result with Tauri.
//!
//! This module holds no business logic. Every adapter below is a delegation plus at
//! most one mapping, and the object graph is the same one `AppState::new` used to
//! build for itself before F4: one default manifest registry, one coordinator over
//! exactly that registry, one discovery service and one project-config store. That
//! is why the end-to-end indexing path is unchanged (log entry L27).
//!
//! The session coordinator is not wrapped: `IndexingCoordinator` implements
//! `SessionCoordinator` itself (F6b-1, log entry L33), so the host passes the one
//! coordinator instance to both the application state and the background runner.
//! The pass-through `CoordinatorAdapter` that used to sit here was deleted with that
//! change, because a type whose seven methods each forward one call is an
//! indirection with no behaviour.
//!
//! The remaining adapters are private on purpose: nothing outside this module may
//! name them, so a service cannot grow a downcast back to a concrete.

use crate::indexing_task_launcher::TauriIndexingTaskLauncher;
use architecture_application::AppState;
use architecture_application::ports::{
    FrontendRegistry as FrontendRegistryPort, GlobalConfigStore as GlobalConfigStorePort,
    IndexingTaskLauncher, PortError, ProjectConfigStore, SessionCoordinator, WorkspaceDiscovery,
};
use architecture_domain::{ArchitectureGraphRepository, IgnoreConfig, ProjectRef, Workspace};
use architecture_infrastructure::config::{GlobalConfig, GlobalConfigStore, ProjectConfig};
use architecture_infrastructure::error::AppError;
use architecture_infrastructure::graph::repositories::PetgraphGraphRepository;
use architecture_infrastructure::indexing_coordinator::IndexingCoordinator;
use architecture_infrastructure::language::registry::FrontendRegistry;
use architecture_infrastructure::manifest::{ManifestRegistry, register_default_adapters};
use architecture_infrastructure::workspace_discovery::WorkspaceDiscoveryService;
use architecture_transport_grpc::server::{GrpcServer, ServerSettings};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Everything `run` has to register with Tauri.
pub struct AppComposition {
    /// The application state, wired to the adapters built here.
    pub state: AppState,
    /// The concrete coordinator, kept so the command layer can drive a run.
    ///
    /// `run_indexing` is the engine call the background task makes, not a use case
    /// the application services perform — they only start, cancel, retry and query
    /// sessions — so it stays on the concrete instead of widening the port with a
    /// method whose only caller is the host.
    pub coordinator: Arc<IndexingCoordinator>,
    /// The launcher that schedules indexing sessions on the host's blocking pool.
    pub indexing_launcher: Arc<dyn IndexingTaskLauncher>,
    /// The single manifest registry instance discovery and indexing share.
    pub manifest_registry: Arc<ManifestRegistry>,
    /// The frontend registry the run selects a language frontend from (RFC-003 §7.3).
    pub frontend_registry: Arc<dyn FrontendRegistryPort>,
}

/// Build the whole object graph once, at bootstrap.
pub fn build() -> AppComposition {
    let mut registry = ManifestRegistry::new();
    register_default_adapters(&mut registry);
    let manifest_registry = Arc::new(registry);

    // The frontends the run reads source files with. RFC-003 §7.3 puts the registry here
    // and not in the coordinator: nothing constructs its own frontend, and application
    // names the port without ever naming a grammar.
    let frontend_registry: Arc<dyn FrontendRegistryPort> =
        Arc::new(FrontendRegistry::with_defaults());

    // One registry instance for both sides: discovery resolves manifests through it
    // and the coordinator runs over it, exactly as before the inversion.
    let coordinator = Arc::new(IndexingCoordinator::with_adapters(
        manifest_registry.clone(),
        frontend_registry.clone(),
    ));

    // The launcher that schedules indexing work on the host's blocking pool.
    // It receives the same coordinator instance the application state uses,
    // so there is exactly one coordinator and one session map.
    let indexing_launcher: Arc<dyn IndexingTaskLauncher> =
        Arc::new(TauriIndexingTaskLauncher::new(coordinator.clone()));

    let discovery: Arc<dyn WorkspaceDiscovery> = Arc::new(DiscoveryAdapter {
        service: WorkspaceDiscoveryService::new(GlobalConfig::default()),
        manifest_registry: manifest_registry.clone(),
    });
    let config_store: Arc<dyn ProjectConfigStore> = Arc::new(ConfigStoreAdapter);
    // The per-user configuration document, in the platform's configuration directory.
    // The adapter owns the path and the RON encoding; the application only names the
    // port, which is what lets the same use case serve this channel and the gRPC one.
    let global_config_store: Arc<dyn GlobalConfigStorePort> =
        Arc::new(GlobalConfigStore::platform());
    // The coordinator is the port: it implements `SessionCoordinator`, so the same
    // instance is the application's session store and the run's engine.
    let session_coordinator: Arc<dyn SessionCoordinator> =
        Arc::clone(&coordinator) as Arc<dyn SessionCoordinator>;

    // The graph repository the composition root injects. The application only names
    // the port (`ArchitectureGraphRepository`); the concrete backend is the host's
    // decision and lives in `architecture-infrastructure`.
    let graph_repository: Arc<dyn ArchitectureGraphRepository> =
        Arc::new(PetgraphGraphRepository::new());

    let state = AppState::new(
        session_coordinator,
        indexing_launcher.clone(),
        discovery,
        config_store,
        global_config_store,
        graph_repository.clone(),
    );

    AppComposition {
        state,
        coordinator,
        indexing_launcher,
        manifest_registry,
        frontend_registry,
    }
}

/// The transport settings the desktop host serves with.
///
/// Loopback, an OS-assigned ephemeral port, the explicit desktop origin allowlist, the
/// measured decode cap and the request timeout — all of it validated by the transport's
/// own constructor (`S7`/`S12`). The host never builds a `ServerSettings` by hand, so a
/// public bind or a fixed port cannot reach the listener from here.
pub fn transport_settings() -> ServerSettings {
    ServerSettings::for_desktop()
}

impl AppComposition {
    /// The gRPC server over this composition's one application state.
    ///
    /// This is the only place that assembles the transport: the server takes the
    /// services, the host takes the server (F7). The three services share one
    /// `AppState`, because a process has one workspace registry, one coordinator and one
    /// pair of configuration stores; a second state would be a second of each, and the
    /// application's cross-scope and session tests are written against exactly that one
    /// state.
    pub fn grpc_server(&self, settings: ServerSettings) -> GrpcServer {
        GrpcServer::new(settings)
            .with_workspace_service(self.state.clone())
            .with_indexing_service(self.state.clone())
            .with_config_service(self.state.clone())
            .with_graph_service(self.state.clone())
    }
}

/// Turn a layer error into the port's error, keeping its message verbatim.
fn port_error(error: AppError) -> PortError {
    PortError::new(error.to_string())
}

/// The workspace discovery service as a [`WorkspaceDiscovery`].
struct DiscoveryAdapter {
    service: WorkspaceDiscoveryService,
    manifest_registry: Arc<ManifestRegistry>,
}

impl WorkspaceDiscovery for DiscoveryAdapter {
    fn resolve_root(&self, root_path: PathBuf) -> Result<PathBuf, PortError> {
        // The same call the open starts with, minus project discovery: the service
        // validates the path, rejects a non-directory and canonicalizes the root
        // before it looks at any manifest, so the resolver and the open can never
        // disagree about what the root is (they are one implementation).
        self.service
            .open_workspace(root_path)
            .map(|workspace| workspace.root_path)
            .map_err(port_error)
    }

    fn open_workspace(&self, root_path: PathBuf) -> Result<Workspace, PortError> {
        // The service owns root validation and canonicalization; project discovery
        // needs the workspace it just built plus the shared registry.
        let mut workspace = self.service.open_workspace(root_path).map_err(port_error)?;
        workspace.projects = self
            .service
            .discover_projects(&workspace, &self.manifest_registry)
            .map_err(port_error)?
            .into_iter()
            .map(|project| ProjectRef {
                id: project.id,
                name: project.name,
                manifest_path: project.manifest_path,
            })
            .collect();
        Ok(workspace)
    }
}

/// The project configuration file as a [`ProjectConfigStore`].
struct ConfigStoreAdapter;

impl ProjectConfigStore for ConfigStoreAdapter {
    fn load(&self, workspace_root: &Path) -> Result<IgnoreConfig, PortError> {
        ProjectConfig::load(workspace_root)
            .map(|config| config.ignore)
            .map_err(port_error)
    }

    fn save(&self, workspace_root: &Path, config: IgnoreConfig) -> Result<(), PortError> {
        // Preserve unrelated fields when the existing file is readable; a corrupt
        // file is replaced by the configuration the caller is saving. The language
        // overrides live in the same file and are preserved here because the
        // application never interprets them — it read them only to hand them back,
        // so the preservation is the adapter's job now (log entry L27).
        let language_overrides = ProjectConfig::load(workspace_root)
            .map(|existing| existing.language_overrides)
            .unwrap_or_default();

        ProjectConfig {
            ignore: config,
            language_overrides,
        }
        .save(workspace_root)
        .map_err(port_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use architecture_application::session_event::{SessionEventPayload, WatchError, WatchPoll};
    use architecture_application::{config_service, workspace_service};
    use architecture_domain::{IndexingConfig, SessionId, WorkspaceId};
    use std::collections::BTreeMap;
    use std::fs;

    /// A fresh directory under the OS temp directory, unique per test run, so the
    /// test never writes inside the repository.
    fn scratch_dir(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "architecture-ide-composition-{label}-{}-{nanos}",
            std::process::id()
        ))
    }

    #[test]
    fn test_composition_registers_default_manifest_adapters() {
        let composition = build();

        for manifest in [
            "Cargo.toml",
            "package.json",
            "pnpm-workspace.yaml",
            "tsconfig.json",
        ] {
            assert!(
                composition
                    .manifest_registry
                    .find_for_file(Path::new(manifest))
                    .is_some(),
                "no manifest adapter registered for {manifest}"
            );
        }

        // Exactly one registry instance is shared between discovery and indexing.
        assert!(std::ptr::eq(
            composition.manifest_registry.as_ref(),
            composition.coordinator.manifest_registry()
        ));
    }

    /// RFC-003 §7.3: the frontend registry is built here and injected, and the run reads
    /// source files with exactly that instance — one registry, one set of frontends, no
    /// global and no construction inside the coordinator.
    #[test]
    fn test_composition_injects_one_frontend_registry_into_the_run() {
        let root = scratch_dir("frontends");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/lib.rs"), "pub struct Point { pub x: u32 }\n").unwrap();
        fs::write(
            root.join("src/app.ts"),
            "export function greet(name: string): string {\n  return name;\n}\n",
        )
        .unwrap();

        let composition = build();
        assert!(
            Arc::ptr_eq(
                &composition.frontend_registry,
                &composition.coordinator.frontend_registry()
            ),
            "the run must use the registry the composition root built"
        );

        let workspace =
            workspace_service::open_workspace(&composition.state, root.clone()).unwrap();
        let session_id = architecture_application::indexing_service::start_indexing(
            &composition.state,
            workspace.id.clone(),
            IndexingConfig::default(),
        )
        .expect("a session through the application port");
        composition.coordinator.run_indexing(&session_id).unwrap();

        // Pass 2 read both files with the injected frontends and held what they asserted.
        let extraction = composition
            .coordinator
            .extraction(&session_id)
            .expect("the extraction map is not poisoned")
            .expect("a completed run holds its facts");
        assert!(extraction.parses.contains_key("src/lib.rs"));
        assert!(extraction.parses.contains_key("src/app.ts"));
        assert_eq!(extraction.unclaimed, 0);
        assert!(
            extraction.facts.len() > 2,
            "both files assert more than their module entity: {}",
            extraction.facts.len()
        );

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn test_composition_shares_one_coordinator_between_the_port_and_the_runner() {
        let composition = build();
        let workspace_id = WorkspaceId::new("/fake/workspace".to_string());

        // Started through the application port...
        let session_id = architecture_application::indexing_service::start_indexing(
            &composition.state,
            workspace_id,
            IndexingConfig::default(),
        )
        .expect("the application must be able to start a session through the port");

        // ...and visible on the concrete the background task drives, so one instance
        // serves both and the indexing path is the pre-inversion one.
        assert!(
            composition
                .coordinator
                .get_session(&session_id)
                .expect("the session map is not poisoned")
                .is_some(),
            "the port and the runner must hold the same coordinator"
        );
    }

    /// The port serves the event stream the run publishes: the same coordinator
    /// instance is the application's session store, the runner's engine and the
    /// bus owner, so the transport can open a watch without a second bus.
    #[test]
    fn test_composition_serves_a_watch_through_the_port() {
        let composition = build();
        let workspace_id = WorkspaceId::new("/fake/workspace".to_string());
        let session_id = architecture_application::indexing_service::start_indexing(
            &composition.state,
            workspace_id,
            IndexingConfig::default(),
        )
        .expect("the application must be able to start a session through the port");

        // The first event of a new watch is the full state, and it comes from the
        // bus the runner writes to, not from a second copy.
        let mut watch = composition
            .state
            .coordinator
            .watch_session(&session_id, 0)
            .expect("a started session is watchable");
        match watch.pull() {
            WatchPoll::Event(event) => {
                assert_eq!(event.sequence, 1, "a session's first event is sequence 1");
                match event.payload {
                    SessionEventPayload::Snapshot(snapshot) => {
                        assert_eq!(snapshot.session_id, session_id);
                        assert!(!snapshot.terminal, "a fresh session is not terminal");
                    }
                    other => panic!("a watch must open with a snapshot, got {other:?}"),
                }
            }
            other => panic!("a watch must open with an event, got {other:?}"),
        }

        // An unknown session is the port's typed rejection, which the transport maps
        // onto NOT_FOUND before it sends any message. The ok type is a watch, which is
        // deliberately not `Debug`, so the rejection is matched rather than formatted.
        let missing = SessionId::from_string("sess-missing".to_string());
        match composition.state.coordinator.watch_session(&missing, 0) {
            Err(error) => assert_eq!(
                error,
                WatchError::SessionNotFound {
                    session_id: missing.clone()
                }
            ),
            Ok(_) => panic!("an unknown session must not be watchable"),
        }
    }

    #[test]
    fn test_composition_open_workspace_discovers_a_cargo_package() {
        let root = scratch_dir("cargo-package");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"fixture-crate\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .unwrap();
        fs::write(root.join("src/lib.rs"), "pub fn fixture() {}\n").unwrap();

        let composition = build();
        let workspace = workspace_service::open_workspace(&composition.state, root.clone())
            .expect("the real discovery adapter must open a package directory");

        assert_eq!(
            workspace.root_path,
            root.canonicalize().unwrap(),
            "the workspace root must be canonicalized"
        );
        assert_eq!(workspace.projects.len(), 1);
        assert_eq!(workspace.projects[0].name, "fixture-crate");
        assert_eq!(workspace.projects[0].manifest_path, "Cargo.toml");
        assert_eq!(
            workspace.projects[0].id,
            architecture_domain::ProjectId::from_manifest_path(&workspace.id, "Cargo.toml")
        );
        assert_eq!(
            workspace_service::list_workspaces(&composition.state)
                .expect("the registry is not poisoned")
                .len(),
            1
        );

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn test_composition_open_workspace_reopen_resolves_the_same_root() {
        let root = scratch_dir("reopen");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"fixture-crate\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .unwrap();
        fs::write(root.join("src/lib.rs"), "pub fn fixture() {}\n").unwrap();

        let composition = build();
        let first = workspace_service::open_workspace(&composition.state, root.clone()).unwrap();

        // The same directory spelled differently: the resolver must canonicalize
        // before the dedup, or this open registers a second workspace instead of
        // returning the one that is already open.
        let unresolved = PathBuf::from(format!("{}/.", root.display()));
        let second = workspace_service::open_workspace(&composition.state, unresolved).unwrap();

        assert_eq!(
            second, first,
            "a reopen must return the registered workspace"
        );
        assert_eq!(
            workspace_service::list_workspaces(&composition.state)
                .expect("the registry is not poisoned")
                .len(),
            1,
            "an equivalent root must not be registered twice"
        );

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn test_composition_project_config_preserves_language_overrides() {
        let root = scratch_dir("language-overrides");
        fs::create_dir_all(root.join(".architecture-ide")).unwrap();

        let mut language_overrides = BTreeMap::new();
        language_overrides.insert("rust".to_string(), serde_json::json!({ "edition": "2024" }));
        ProjectConfig {
            ignore: IgnoreConfig::default(),
            language_overrides: language_overrides.clone(),
        }
        .save(&root)
        .unwrap();

        let composition = build();
        let workspace = workspace_service::open_workspace(&composition.state, root.clone())
            .expect("an empty directory is still a workspace");

        // The application only knows the ignore rules, so the overrides stored
        // beside them have to survive the save untouched.
        let saved_ignore = IgnoreConfig {
            use_gitignore: false,
            ..IgnoreConfig::default()
        };
        config_service::save_project_config(
            &composition.state,
            &workspace.id,
            saved_ignore.clone(),
        )
        .unwrap();

        let reloaded = ProjectConfig::load(&root).unwrap();
        assert_eq!(reloaded.ignore, saved_ignore);
        assert_eq!(reloaded.language_overrides, language_overrides);
        assert_eq!(
            config_service::get_project_config(&composition.state, &workspace.id).unwrap(),
            saved_ignore
        );

        fs::remove_dir_all(&root).unwrap();
    }
}

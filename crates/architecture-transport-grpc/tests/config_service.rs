//! `ConfigService` end to end, over a real listener and a real tonic client.
//!
//! Two scopes, two RPCs, one state. Every test starts the server on an ephemeral loopback
//! port and asserts what a client observes, so the scope dispatch, the oneof/target match
//! and the cross-scope separation are proved through the wire rather than through the
//! conversion functions alone.
//!
//! The fixture's stores record every call, which is what makes "rejected before any use
//! case runs" an assertion about the stores and not only about a status code.

mod support;

use architecture_domain::GlobalConfig;
use architecture_transport_grpc::generated::{
    ConfigScope, ConfigTarget, Configuration, GetConfigRequest, GlobalConfiguration,
    IgnoreConfiguration, OpenWorkspaceRequest, ProjectConfiguration, UpdateConfigRequest,
    configuration,
};
use support::{Fixture, Harness, authorized, error_code, workspace};
use tonic::Code;

/// A target for the per-user configuration.
fn global_target() -> ConfigTarget {
    ConfigTarget {
        scope: ConfigScope::Global as i32,
        workspace_id: String::new(),
    }
}

/// A target for one project's configuration.
fn project_target(workspace_id: &str) -> ConfigTarget {
    ConfigTarget {
        scope: ConfigScope::Project as i32,
        workspace_id: workspace_id.to_string(),
    }
}

/// Wrap a per-user value in the tagged oneof the request carries.
fn global_value(config: GlobalConfiguration) -> Configuration {
    Configuration {
        value: Some(configuration::Value::Global(config)),
    }
}

/// Wrap a project value in the tagged oneof the request carries.
fn project_value(ignore: IgnoreConfiguration) -> Configuration {
    Configuration {
        value: Some(configuration::Value::Project(ProjectConfiguration {
            ignore: Some(ignore),
        })),
    }
}

/// A non-default per-user configuration, so a round trip cannot pass by accident.
fn stored_global() -> GlobalConfiguration {
    GlobalConfiguration {
        max_file_size: 4_096,
        default_worker_threads: 3,
        enable_incremental_parsing: true,
        cache_directory: Some("/tmp/architecture-ide-cache".to_string()),
    }
}

/// A non-default set of ignore rules, for the same reason.
fn stored_project() -> IgnoreConfiguration {
    IgnoreConfiguration {
        use_gitignore: false,
        use_ignore: true,
        use_archide_ignore: false,
        custom_patterns: vec!["*.tmp".to_string(), "/generated".to_string()],
    }
}

/// Read the oneof member of a `GetConfig` response, failing with what came back.
fn member(
    response: architecture_transport_grpc::generated::GetConfigResponse,
) -> configuration::Value {
    response
        .config
        .expect("the response carries a configuration")
        .value
        .expect("the configuration carries one member")
}

/// Open `root` through the RPC and hand back the identifier the server assigned, which is
/// the only way a project target can name a workspace.
async fn open(harness: &mut Harness, root: &str) -> String {
    let authorization = harness.authorization.clone();
    harness
        .client
        .open_workspace(authorized(
            OpenWorkspaceRequest {
                root_path: root.to_string(),
            },
            &authorization,
        ))
        .await
        .expect("the workspace opens")
        .into_inner()
        .workspace
        .expect("the response carries the workspace")
        .id
}

/// Nothing stored is not an error, in either scope: both answer the defaults the domain
/// declares, and neither store is written by a read.
#[tokio::test]
async fn no_configuration_document_answers_the_defaults_in_both_scopes() {
    let root = "/fake/defaults";
    let mut harness = Harness::start(Fixture::new(vec![workspace(root, Vec::new())])).await;
    let authorization = harness.authorization.clone();
    let workspace_id = open(&mut harness, root).await;

    let global = harness
        .config
        .get_config(authorized(
            GetConfigRequest {
                target: Some(global_target()),
            },
            &authorization,
        ))
        .await
        .expect("an absent per-user document is not an error")
        .into_inner();
    match member(global) {
        configuration::Value::Global(global) => {
            assert_eq!(global.max_file_size, 10 * 1024 * 1024);
            assert_eq!(global.default_worker_threads, 0, "0 means automatic");
            assert!(!global.enable_incremental_parsing);
            assert_eq!(global.cache_directory, None);
        }
        other => panic!("a global target answers a global value, got {other:?}"),
    }

    let project = harness
        .config
        .get_config(authorized(
            GetConfigRequest {
                target: Some(project_target(&workspace_id)),
            },
            &authorization,
        ))
        .await
        .expect("an absent project document is not an error")
        .into_inner();
    match member(project) {
        configuration::Value::Project(project) => {
            assert_eq!(
                project.ignore,
                Some(IgnoreConfiguration {
                    use_gitignore: true,
                    use_ignore: true,
                    use_archide_ignore: true,
                    custom_patterns: Vec::new(),
                }),
                "the project scope answers the ignore defaults"
            );
        }
        other => panic!("a project target answers a project value, got {other:?}"),
    }

    assert_eq!(
        harness.fixture.global_config_store.saves(),
        Vec::<GlobalConfig>::new(),
        "a read must not write the per-user configuration"
    );
    assert!(
        harness.fixture.config_store.saves().is_empty(),
        "a read must not write the project configuration"
    );

    harness.shutdown().await.expect("the server stops cleanly");
}

/// A per-user update followed by a read returns what was saved, field by field, and an
/// explicitly absent cache directory survives as absence.
#[tokio::test]
async fn a_global_configuration_round_trips_over_the_wire() {
    let mut harness = Harness::start(Fixture::new(Vec::new())).await;
    let authorization = harness.authorization.clone();

    harness
        .config
        .update_config(authorized(
            UpdateConfigRequest {
                target: Some(global_target()),
                config: Some(global_value(stored_global())),
            },
            &authorization,
        ))
        .await
        .expect("the update succeeds")
        .into_inner();

    assert_eq!(
        harness.fixture.global_config_store.saves(),
        vec![GlobalConfig {
            max_file_size: 4_096,
            default_worker_threads: 3,
            enable_incremental_parsing: true,
            cache_directory: Some(std::path::PathBuf::from("/tmp/architecture-ide-cache")),
        }],
        "the update must reach the per-user store once, with the value the client sent"
    );

    let read_back = harness
        .config
        .get_config(authorized(
            GetConfigRequest {
                target: Some(global_target()),
            },
            &authorization,
        ))
        .await
        .expect("the read succeeds")
        .into_inner();
    match member(read_back) {
        configuration::Value::Global(global) => assert_eq!(global, stored_global()),
        other => panic!("a global target answers a global value, got {other:?}"),
    }

    // Absent cache directory: the proto models it as explicit presence, so clearing it
    // must clear it rather than store an empty string.
    harness
        .config
        .update_config(authorized(
            UpdateConfigRequest {
                target: Some(global_target()),
                config: Some(global_value(GlobalConfiguration {
                    cache_directory: None,
                    ..stored_global()
                })),
            },
            &authorization,
        ))
        .await
        .expect("the second update succeeds");
    let cleared = harness
        .config
        .get_config(authorized(
            GetConfigRequest {
                target: Some(global_target()),
            },
            &authorization,
        ))
        .await
        .expect("the read succeeds")
        .into_inner();
    match member(cleared) {
        configuration::Value::Global(global) => assert_eq!(global.cache_directory, None),
        other => panic!("a global target answers a global value, got {other:?}"),
    }

    harness.shutdown().await.expect("the server stops cleanly");
}

/// A project update followed by a read returns what was saved, at the workspace root the
/// application resolved — not at a path the transport guessed.
#[tokio::test]
async fn a_project_configuration_round_trips_over_the_wire() {
    let root = "/fake/project-round-trip";
    let mut harness = Harness::start(Fixture::new(vec![workspace(root, Vec::new())])).await;
    let authorization = harness.authorization.clone();
    let workspace_id = open(&mut harness, root).await;

    harness
        .config
        .update_config(authorized(
            UpdateConfigRequest {
                target: Some(project_target(&workspace_id)),
                config: Some(project_value(stored_project())),
            },
            &authorization,
        ))
        .await
        .expect("the update succeeds")
        .into_inner();

    let saves = harness.fixture.config_store.saves();
    assert_eq!(
        saves.len(),
        1,
        "the update must reach the project store once"
    );
    assert_eq!(saves[0].0, std::path::PathBuf::from(root));
    assert_eq!(saves[0].1.custom_patterns, vec!["*.tmp", "/generated"]);
    assert!(
        harness.fixture.global_config_store.saves().is_empty(),
        "a project update must not reach the per-user store"
    );

    let read_back = harness
        .config
        .get_config(authorized(
            GetConfigRequest {
                target: Some(project_target(&workspace_id)),
            },
            &authorization,
        ))
        .await
        .expect("the read succeeds")
        .into_inner();
    match member(read_back) {
        configuration::Value::Project(project) => {
            assert_eq!(project.ignore, Some(stored_project()));
        }
        other => panic!("a project target answers a project value, got {other:?}"),
    }

    harness.shutdown().await.expect("the server stops cleanly");
}

/// The project scope resolves its identifier through the workspace registry, so a
/// workspace that was never opened is `NOT_FOUND` and no document is read or written.
#[tokio::test]
async fn an_unknown_workspace_on_a_project_target_is_not_found() {
    let mut harness = Harness::start(Fixture::new(Vec::new())).await;
    let authorization = harness.authorization.clone();
    let unknown = "/fake/never-opened";

    let status = harness
        .config
        .get_config(authorized(
            GetConfigRequest {
                target: Some(project_target(unknown)),
            },
            &authorization,
        ))
        .await
        .expect_err("an unopened workspace has no configuration");
    assert_eq!(status.code(), Code::NotFound);
    assert_eq!(error_code(&status), Some("not_found"));
    assert!(
        !status.message().contains(unknown),
        "the identifier the client sent is not echoed: {}",
        status.message()
    );

    let status = harness
        .config
        .update_config(authorized(
            UpdateConfigRequest {
                target: Some(project_target(unknown)),
                config: Some(project_value(stored_project())),
            },
            &authorization,
        ))
        .await
        .expect_err("an unopened workspace cannot be written");
    assert_eq!(status.code(), Code::NotFound);
    assert_eq!(error_code(&status), Some("not_found"));

    assert!(
        harness.fixture.config_store.loads().is_empty()
            && harness.fixture.config_store.saves().is_empty(),
        "the project store must not be reached for an unknown workspace"
    );

    harness.shutdown().await.expect("the server stops cleanly");
}

/// An unspecified scope, an absent target and a project target without an identifier are
/// all `INVALID_ARGUMENT`, and none of them reaches a store.
///
/// The same test pins the GLOBAL row of the contract: a global target that carries a
/// `workspace_id` is answered rather than refused, because `config.proto` states that the
/// identifier is ignored for that scope.
#[tokio::test]
async fn a_malformed_target_is_rejected_before_any_use_case_runs() {
    let mut harness = Harness::start(Fixture::new(Vec::new())).await;
    let authorization = harness.authorization.clone();

    let cases = [
        (
            "an absent target",
            GetConfigRequest { target: None },
            "scope",
        ),
        (
            "an unspecified scope",
            GetConfigRequest {
                target: Some(ConfigTarget {
                    scope: ConfigScope::Unspecified as i32,
                    workspace_id: String::new(),
                }),
            },
            "scope",
        ),
        (
            "a scope the enum does not define",
            GetConfigRequest {
                target: Some(ConfigTarget {
                    scope: 99,
                    workspace_id: String::new(),
                }),
            },
            "scope",
        ),
        (
            "a project target without a workspace",
            GetConfigRequest {
                target: Some(project_target("   ")),
            },
            "workspace_id",
        ),
    ];

    for (what, request, field) in cases {
        let status = harness
            .config
            .get_config(authorized(request, &authorization))
            .await
            .expect_err(what);
        assert_eq!(status.code(), Code::InvalidArgument, "{what}");
        assert_eq!(error_code(&status), Some("invalid_argument"), "{what}");
        assert!(
            status.message().contains(field),
            "{what} must name the offending field, got: {}",
            status.message()
        );
    }

    let status = harness
        .config
        .update_config(authorized(
            UpdateConfigRequest {
                target: Some(project_target("")),
                config: Some(project_value(stored_project())),
            },
            &authorization,
        ))
        .await
        .expect_err("a project update without a workspace is rejected");
    assert_eq!(status.code(), Code::InvalidArgument);

    assert_eq!(
        harness.fixture.global_config_store.loads(),
        0,
        "a rejected request must not reach the per-user store"
    );
    assert!(
        harness.fixture.config_store.loads().is_empty()
            && harness.fixture.config_store.saves().is_empty(),
        "a rejected request must not reach the project store"
    );

    // The global scope ignores the identifier instead of refusing it.
    let answered = harness
        .config
        .get_config(authorized(
            GetConfigRequest {
                target: Some(ConfigTarget {
                    scope: ConfigScope::Global as i32,
                    workspace_id: "ignored".to_string(),
                }),
            },
            &authorization,
        ))
        .await
        .expect("a global target with a workspace identifier is answered");
    assert!(matches!(
        member(answered.into_inner()),
        configuration::Value::Global(_)
    ));

    harness.shutdown().await.expect("the server stops cleanly");
}

/// A oneof member that does not match the requested scope is `INVALID_ARGUMENT`, and the
/// stored configuration is left as it was.
#[tokio::test]
async fn a_mismatched_configuration_is_rejected_before_any_write() {
    let root = "/fake/mismatch";
    let mut harness = Harness::start(Fixture::new(vec![workspace(root, Vec::new())])).await;
    let authorization = harness.authorization.clone();
    let workspace_id = open(&mut harness, root).await;

    // A value to compare against: both scopes start out written.
    harness
        .config
        .update_config(authorized(
            UpdateConfigRequest {
                target: Some(global_target()),
                config: Some(global_value(stored_global())),
            },
            &authorization,
        ))
        .await
        .expect("the global update succeeds");
    harness
        .config
        .update_config(authorized(
            UpdateConfigRequest {
                target: Some(project_target(&workspace_id)),
                config: Some(project_value(stored_project())),
            },
            &authorization,
        ))
        .await
        .expect("the project update succeeds");
    let saves_before = (
        harness.fixture.global_config_store.saves().len(),
        harness.fixture.config_store.saves().len(),
    );

    let cases = [
        (
            "a project member on a global target",
            global_target(),
            project_value(stored_project()),
        ),
        (
            "a global member on a project target",
            project_target(&workspace_id),
            global_value(stored_global()),
        ),
        (
            "no member at all",
            global_target(),
            Configuration { value: None },
        ),
        (
            "a project member without ignore rules",
            project_target(&workspace_id),
            Configuration {
                value: Some(configuration::Value::Project(ProjectConfiguration {
                    ignore: None,
                })),
            },
        ),
    ];

    for (what, target, config) in cases {
        let status = harness
            .config
            .update_config(authorized(
                UpdateConfigRequest {
                    target: Some(target),
                    config: Some(config),
                },
                &authorization,
            ))
            .await
            .expect_err(what);
        assert_eq!(status.code(), Code::InvalidArgument, "{what}");
        assert_eq!(error_code(&status), Some("invalid_argument"), "{what}");
    }

    assert_eq!(
        (
            harness.fixture.global_config_store.saves().len(),
            harness.fixture.config_store.saves().len()
        ),
        saves_before,
        "a rejected update must not write anything"
    );

    // And the stored values are exactly what they were before the rejected attempts.
    let global = harness
        .config
        .get_config(authorized(
            GetConfigRequest {
                target: Some(global_target()),
            },
            &authorization,
        ))
        .await
        .expect("the read succeeds")
        .into_inner();
    match member(global) {
        configuration::Value::Global(global) => assert_eq!(global, stored_global()),
        other => panic!("a global target answers a global value, got {other:?}"),
    }
    let project = harness
        .config
        .get_config(authorized(
            GetConfigRequest {
                target: Some(project_target(&workspace_id)),
            },
            &authorization,
        ))
        .await
        .expect("the read succeeds")
        .into_inner();
    match member(project) {
        configuration::Value::Project(project) => {
            assert_eq!(project.ignore, Some(stored_project()))
        }
        other => panic!("a project target answers a project value, got {other:?}"),
    }

    harness.shutdown().await.expect("the server stops cleanly");
}

/// The cross-scope test: a per-user update does not disturb a project configuration and a
/// project update does not disturb the per-user one.
///
/// This is the test a shared-state mistake cannot pass — two scopes served from one value,
/// one store or one document would show one scope overwriting the other.
#[tokio::test]
async fn a_global_update_does_not_disturb_the_project_configuration() {
    let root = "/fake/two-scopes";
    let mut harness = Harness::start(Fixture::new(vec![workspace(root, Vec::new())])).await;
    let authorization = harness.authorization.clone();
    let workspace_id = open(&mut harness, root).await;

    // Write the project configuration first, then the per-user one.
    harness
        .config
        .update_config(authorized(
            UpdateConfigRequest {
                target: Some(project_target(&workspace_id)),
                config: Some(project_value(stored_project())),
            },
            &authorization,
        ))
        .await
        .expect("the project update succeeds");
    harness
        .config
        .update_config(authorized(
            UpdateConfigRequest {
                target: Some(global_target()),
                config: Some(global_value(stored_global())),
            },
            &authorization,
        ))
        .await
        .expect("the global update succeeds");

    let project = harness
        .config
        .get_config(authorized(
            GetConfigRequest {
                target: Some(project_target(&workspace_id)),
            },
            &authorization,
        ))
        .await
        .expect("the project read succeeds")
        .into_inner();
    match member(project) {
        configuration::Value::Project(project) => {
            assert_eq!(
                project.ignore,
                Some(stored_project()),
                "a global update must not disturb the project configuration"
            );
        }
        other => panic!("a project target answers a project value, got {other:?}"),
    }

    // And the other direction: a further global update, then a further project update,
    // each leaving the other scope untouched.
    harness
        .config
        .update_config(authorized(
            UpdateConfigRequest {
                target: Some(global_target()),
                config: Some(global_value(GlobalConfiguration {
                    default_worker_threads: 7,
                    ..stored_global()
                })),
            },
            &authorization,
        ))
        .await
        .expect("the second global update succeeds");
    harness
        .config
        .update_config(authorized(
            UpdateConfigRequest {
                target: Some(project_target(&workspace_id)),
                config: Some(project_value(IgnoreConfiguration {
                    custom_patterns: vec!["/dist".to_string()],
                    ..stored_project()
                })),
            },
            &authorization,
        ))
        .await
        .expect("the second project update succeeds");

    let global = harness
        .config
        .get_config(authorized(
            GetConfigRequest {
                target: Some(global_target()),
            },
            &authorization,
        ))
        .await
        .expect("the global read succeeds")
        .into_inner();
    match member(global) {
        configuration::Value::Global(global) => {
            assert_eq!(
                global,
                GlobalConfiguration {
                    default_worker_threads: 7,
                    ..stored_global()
                },
                "a project update must not disturb the per-user configuration"
            );
        }
        other => panic!("a global target answers a global value, got {other:?}"),
    }

    assert_eq!(
        harness.fixture.global_config_store.saves().len(),
        2,
        "only the two per-user updates reached the per-user store"
    );
    let project_saves = harness.fixture.config_store.saves();
    assert_eq!(
        project_saves.len(),
        2,
        "only the two project updates reached it"
    );
    assert!(
        project_saves
            .iter()
            .all(|(root, _)| root == &std::path::PathBuf::from("/fake/two-scopes")),
        "every project write landed under the workspace root"
    );

    harness.shutdown().await.expect("the server stops cleanly");
}

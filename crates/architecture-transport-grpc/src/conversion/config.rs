//! `ConfigService` request validation and value conversion.
//!
//! `GetConfig` and `UpdateConfig` are one operation each over two scopes, so this
//! module has two jobs: decide which configuration a request addresses, and map the
//! value in both directions. It contains no dispatch over storage — the service does
//! that — and it never reaches a store itself.
//!
//! # Scope dispatch, decided before any use case runs
//!
//! | `target` | Result |
//! | --- | --- |
//! | `scope = CONFIG_SCOPE_GLOBAL`, any `workspace_id` | [`Target::Global`] — the identifier is ignored |
//! | `scope = CONFIG_SCOPE_PROJECT` with a non-blank identifier | [`Target::Project`] |
//! | `scope = CONFIG_SCOPE_PROJECT` with a blank identifier | `INVALID_ARGUMENT: workspace_id` |
//! | `scope = CONFIG_SCOPE_UNSPECIFIED`, or no target at all | `INVALID_ARGUMENT: scope` |
//! | an integer `scope` the enum does not define | `INVALID_ARGUMENT: scope` |
//!
//! The global row is deliberate, and `config.proto` now states the same rule: `workspace_id`
//! is required by `CONFIG_SCOPE_PROJECT` and ignored by `CONFIG_SCOPE_GLOBAL`, so the
//! contract and the server agree. Refusing an identifier the answer does not depend on
//! would invent a client error; the convergence is recorded in log entry L35.
//!
//! # The oneof must match the scope
//!
//! `Configuration` is a oneof of `global` and `project`. A request whose member does not
//! match `target.scope` is `INVALID_ARGUMENT: config`, and so is a `Configuration` with
//! no member at all: an update that does not say what to write cannot be guessed at, and
//! `ProjectConfiguration` without its `ignore` member is the same case.
//!
//! # Timestamps
//!
//! Neither configuration carries an instant, so no `Timestamp` conversion appears here.
//! Where a service does present one it goes through
//! [`crate::conversion::timestamp_to_proto`], as the workspace and indexing services do;
//! this module has nothing to add to that convention.

use architecture_domain::{GlobalConfig, IgnoreConfig, WorkspaceId};
use tonic::Status;

use crate::conversion::ignore_config_to_proto;
use crate::error_mapping;
use crate::generated::{
    ConfigScope, ConfigTarget, Configuration, GetConfigResponse, GlobalConfiguration,
    ProjectConfiguration, configuration,
};

/// The configuration a validated request addresses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// The per-user configuration; no workspace is involved.
    Global,
    /// The configuration stored under one open workspace's root.
    Project(WorkspaceId),
}

/// One configuration value, tagged by the scope it belongs to.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Global(GlobalConfig),
    Project(IgnoreConfig),
}

/// Validate the request's target and turn it into the scope the service dispatches on.
pub fn config_target(target: Option<ConfigTarget>) -> Result<Target, Status> {
    let target = target.ok_or_else(|| error_mapping::invalid_argument("scope"))?;
    match ConfigScope::try_from(target.scope) {
        Ok(ConfigScope::Global) => Ok(Target::Global),
        Ok(ConfigScope::Project) => {
            if target.workspace_id.trim().is_empty() {
                return Err(error_mapping::invalid_argument("workspace_id"));
            }
            Ok(Target::Project(WorkspaceId::new(target.workspace_id)))
        }
        Ok(ConfigScope::Unspecified) | Err(_) => Err(error_mapping::invalid_argument("scope")),
    }
}

/// Validate the request's value and convert it to the domain type its scope names.
///
/// A member that does not match `target` is refused here, before the service calls any
/// use case, so a mismatched request can never reach a store — which is what makes
/// "rejected before any use case runs" a property of the code and not of the test.
pub fn config_value(config: Option<Configuration>, target: &Target) -> Result<Value, Status> {
    let config = config.ok_or_else(|| error_mapping::invalid_argument("config"))?;
    match (config.value, target) {
        (Some(configuration::Value::Global(global)), Target::Global) => {
            Ok(Value::Global(global_config_from_proto(&global)?))
        }
        (Some(configuration::Value::Project(project)), Target::Project(_)) => {
            Ok(Value::Project(project_config_from_proto(&project)?))
        }
        // A member the scope did not ask for, and a `Configuration` with no member, are
        // the same client mistake: the value does not say what the target addresses.
        (Some(_), _) | (None, _) => Err(error_mapping::invalid_argument("config")),
    }
}

/// Build the `GetConfig` response for the configuration the use case returned.
///
/// The oneof member is chosen by the value's own type, so the response's member always
/// matches the request's scope without the service passing the scope twice.
pub fn get_config_response(value: &Value) -> GetConfigResponse {
    let member = match value {
        Value::Global(global) => configuration::Value::Global(global_config_to_proto(global)),
        Value::Project(project) => configuration::Value::Project(project_config_to_proto(project)),
    };
    GetConfigResponse {
        config: Some(Configuration {
            value: Some(member),
        }),
    }
}

/// Present a per-user configuration field by field.
pub fn global_config_to_proto(config: &GlobalConfig) -> GlobalConfiguration {
    GlobalConfiguration {
        // `usize` is never wider than `u64` on a supported target.
        max_file_size: config.max_file_size as u64,
        default_worker_threads: config.default_worker_threads as u64,
        enable_incremental_parsing: config.enable_incremental_parsing,
        cache_directory: config
            .cache_directory
            .as_ref()
            .map(|directory| directory.to_string_lossy().to_string()),
    }
}

/// Turn a per-user configuration into the domain value.
///
/// A count the domain cannot represent is `INVALID_ARGUMENT`: the domain stores `usize`
/// and silently truncating a client's number would change what it asked for.
pub fn global_config_from_proto(config: &GlobalConfiguration) -> Result<GlobalConfig, Status> {
    let max_file_size = usize::try_from(config.max_file_size)
        .map_err(|_| error_mapping::invalid_argument("max_file_size"))?;
    let default_worker_threads = usize::try_from(config.default_worker_threads)
        .map_err(|_| error_mapping::invalid_argument("default_worker_threads"))?;
    let cache_directory = match config.cache_directory.as_deref() {
        None => None,
        // A blank string is not a directory, and the proto already expresses "no cache
        // directory" as absence, so this is a client mistake rather than a value.
        Some(directory) if directory.trim().is_empty() => {
            return Err(error_mapping::invalid_argument("cache_directory"));
        }
        Some(directory) => Some(std::path::PathBuf::from(directory)),
    };

    Ok(GlobalConfig {
        max_file_size,
        default_worker_threads,
        enable_incremental_parsing: config.enable_incremental_parsing,
        cache_directory,
    })
}

/// Present a project's ignore rules field by field.
///
/// The five fields are the shared `common.proto` `IgnoreConfiguration`, so the mapping is
/// [`ignore_config_to_proto`] and not a second copy of it.
pub fn project_config_to_proto(config: &IgnoreConfig) -> ProjectConfiguration {
    ProjectConfiguration {
        ignore: Some(ignore_config_to_proto(config)),
    }
}

/// Turn a project configuration into the domain value.
///
/// The project member carries exactly one field, so its absence means the request does
/// not say what to write; replacing the stored rules with defaults would be a write the
/// client never asked for.
pub fn project_config_from_proto(config: &ProjectConfiguration) -> Result<IgnoreConfig, Status> {
    let ignore = config
        .ignore
        .as_ref()
        .ok_or_else(|| error_mapping::invalid_argument("config"))?;
    Ok(IgnoreConfig {
        use_gitignore: ignore.use_gitignore,
        use_ignore: ignore.use_ignore,
        use_archide_ignore: ignore.use_archide_ignore,
        custom_patterns: ignore.custom_patterns.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generated::IgnoreConfiguration;

    fn global_configuration() -> GlobalConfiguration {
        GlobalConfiguration {
            max_file_size: 4_096,
            default_worker_threads: 3,
            enable_incremental_parsing: true,
            cache_directory: Some("/tmp/architecture-ide-cache".to_string()),
        }
    }

    fn project_configuration() -> ProjectConfiguration {
        ProjectConfiguration {
            ignore: Some(IgnoreConfiguration {
                use_gitignore: false,
                use_ignore: true,
                use_archide_ignore: false,
                custom_patterns: vec!["*.tmp".to_string(), "/generated".to_string()],
            }),
        }
    }

    /// Both scopes go through the same five-step shape as the other services: validate,
    /// convert, call the use case, convert the answer, map the failure.
    ///
    /// The global row of the dispatch table: `GLOBAL` is answered for any
    /// `workspace_id`, which is what `config.proto` states for that scope (see the module
    /// doc and log entry L35).
    #[test]
    fn a_global_target_ignores_the_workspace_identifier() {
        for identifier in ["", "   ", "ws-1"] {
            let target = config_target(Some(ConfigTarget {
                scope: ConfigScope::Global as i32,
                workspace_id: identifier.to_string(),
            }))
            .expect("a global target is always valid");
            assert_eq!(target, Target::Global);
        }
    }

    /// A project target needs an identifier, and the identifier survives verbatim.
    #[test]
    fn a_project_target_requires_an_identifier() {
        let target = config_target(Some(ConfigTarget {
            scope: ConfigScope::Project as i32,
            workspace_id: " /fake/root ".to_string(),
        }))
        .expect("a non-blank identifier is accepted");
        assert_eq!(
            target,
            Target::Project(WorkspaceId::new(" /fake/root ".to_string()))
        );

        for blank in ["", "   "] {
            let status = config_target(Some(ConfigTarget {
                scope: ConfigScope::Project as i32,
                workspace_id: blank.to_string(),
            }))
            .expect_err("a project target without an identifier is rejected");
            assert_eq!(status.code(), tonic::Code::InvalidArgument);
            assert!(
                status.message().contains("workspace_id"),
                "unexpected message: {}",
                status.message()
            );
        }
    }

    /// An unspecified scope, a scope the enum does not define and an absent target are
    /// all `INVALID_ARGUMENT`, and none of them names a workspace.
    #[test]
    fn an_unspecified_or_unknown_scope_is_refused() {
        let unspecified = config_target(Some(ConfigTarget {
            scope: ConfigScope::Unspecified as i32,
            workspace_id: "ws-1".to_string(),
        }))
        .expect_err("the unspecified scope is refused");
        assert_eq!(unspecified.code(), tonic::Code::InvalidArgument);

        let undefined = config_target(Some(ConfigTarget {
            scope: 99,
            workspace_id: String::new(),
        }))
        .expect_err("an undefined scope is refused");
        assert_eq!(undefined.code(), tonic::Code::InvalidArgument);

        let absent = config_target(None).expect_err("a request must carry a target");
        assert_eq!(absent.code(), tonic::Code::InvalidArgument);
    }

    /// Every field of the per-user configuration crosses in both directions, including
    /// the cache directory's explicit presence and its absence.
    #[test]
    fn a_global_configuration_round_trips_field_by_field() {
        let presented =
            global_config_to_proto(&global_config_from_proto(&global_configuration()).unwrap());
        assert_eq!(presented, global_configuration());

        let domain = global_config_from_proto(&GlobalConfiguration {
            max_file_size: 1,
            default_worker_threads: 0,
            enable_incremental_parsing: false,
            cache_directory: None,
        })
        .unwrap();
        assert_eq!(domain.cache_directory, None, "absence stays absence");
        assert_eq!(domain.default_worker_threads, 0, "0 means automatic");
        assert_eq!(global_config_to_proto(&domain).cache_directory, None);
    }

    /// A value that is not a directory is refused instead of being stored as an empty
    /// path, and an unrepresentable count is refused instead of being truncated.
    #[test]
    fn an_unrepresentable_global_value_is_refused() {
        let blank = global_config_from_proto(&GlobalConfiguration {
            cache_directory: Some("   ".to_string()),
            ..global_configuration()
        })
        .expect_err("a blank cache directory is not a path");
        assert_eq!(blank.code(), tonic::Code::InvalidArgument);

        // Only reachable where `usize` is narrower than `u64`; on a 64-bit target the
        // conversion cannot fail, so there is nothing to assert there.
        if usize::BITS < u64::BITS {
            let oversized = global_config_from_proto(&GlobalConfiguration {
                max_file_size: u64::MAX,
                ..global_configuration()
            })
            .expect_err("a count the domain cannot hold is refused");
            assert_eq!(oversized.code(), tonic::Code::InvalidArgument);
        }
    }

    /// The oneof must match the scope; a mismatched member and an empty `Configuration`
    /// are both refused, and no store is involved in deciding either.
    #[test]
    fn a_configuration_whose_member_does_not_match_the_target_is_refused() {
        let mismatched = config_value(
            Some(Configuration {
                value: Some(configuration::Value::Global(global_configuration())),
            }),
            &Target::Project(WorkspaceId::new("/fake/root".to_string())),
        )
        .expect_err("a global member on a project target is refused");
        assert_eq!(mismatched.code(), tonic::Code::InvalidArgument);
        assert!(mismatched.message().contains("config"));

        let mismatched = config_value(
            Some(Configuration {
                value: Some(configuration::Value::Project(project_configuration())),
            }),
            &Target::Global,
        )
        .expect_err("a project member on a global target is refused");
        assert_eq!(mismatched.code(), tonic::Code::InvalidArgument);

        for absent in [None, Some(Configuration { value: None })] {
            assert_eq!(
                config_value(absent, &Target::Global)
                    .expect_err("a request must carry a value")
                    .code(),
                tonic::Code::InvalidArgument
            );
        }

        // A `ProjectConfiguration` without its one field is not a value either: writing
        // defaults would be a write the client did not ask for.
        let empty_project = config_value(
            Some(Configuration {
                value: Some(configuration::Value::Project(ProjectConfiguration {
                    ignore: None,
                })),
            }),
            &Target::Project(WorkspaceId::new("/fake/root".to_string())),
        )
        .expect_err("a project member without ignore rules is refused");
        assert_eq!(empty_project.code(), tonic::Code::InvalidArgument);
    }

    /// The response's member always matches the value's own scope, and a project's
    /// ignore rules cross field by field.
    #[test]
    fn a_response_is_tagged_by_the_scope_of_its_value() {
        let global = get_config_response(&Value::Global(
            global_config_from_proto(&global_configuration()).unwrap(),
        ));
        match global.config.expect("a configuration").value {
            Some(configuration::Value::Global(presented)) => {
                assert_eq!(presented, global_configuration());
            }
            other => panic!("a global value must be tagged global, got {other:?}"),
        }

        let ignore = project_config_from_proto(&project_configuration()).unwrap();
        assert_eq!(
            ignore,
            IgnoreConfig {
                use_gitignore: false,
                use_ignore: true,
                use_archide_ignore: false,
                custom_patterns: vec!["*.tmp".to_string(), "/generated".to_string()],
            }
        );
        let project = get_config_response(&Value::Project(ignore));
        match project.config.expect("a configuration").value {
            Some(configuration::Value::Project(presented)) => {
                assert_eq!(presented, project_configuration());
            }
            other => panic!("a project value must be tagged project, got {other:?}"),
        }
    }

    /// The rejections carry no client data and no path, the same rule the error table
    /// holds: a failure message states the rule, not the request.
    #[test]
    fn a_rejection_message_carries_no_client_data() {
        let status = config_target(Some(ConfigTarget {
            scope: ConfigScope::Project as i32,
            workspace_id: "   ".to_string(),
        }))
        .expect_err("a blank identifier is refused");
        assert!(
            !status.message().contains("   ") && !status.message().contains('/'),
            "unexpected message: {}",
            status.message()
        );
    }
}

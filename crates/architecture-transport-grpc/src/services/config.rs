//! `ConfigService` over `architecture-application`.
//!
//! Two RPCs over two scopes, and both RPCs are the same five steps as the rest of the
//! transport: validate, convert, call the use case, convert the answer, map the failure.
//! The only thing this service adds is the **dispatch**: `GetConfig` and `UpdateConfig`
//! each address one configuration, chosen by `ConfigTarget.scope`.
//!
//! # Scope dispatch
//!
//! | Target | Read | Write |
//! | --- | --- | --- |
//! | `CONFIG_SCOPE_GLOBAL` (any `workspace_id`) | `config_service::get_global_config` | `config_service::save_global_config` |
//! | `CONFIG_SCOPE_PROJECT` + identifier | `config_service::get_project_config` | `config_service::save_project_config` |
//!
//! The project rows resolve the identifier through the workspace registry inside the
//! use case, so an unknown workspace is `NOT_FOUND` and never a filesystem path the
//! transport guessed. The two scopes reach two different ports: a global write cannot
//! touch a project document, and the cross-scope test proves it end to end.
//!
//! # Rejections happen before any use case
//!
//! An unspecified scope, a project target with no identifier and a `Configuration` whose
//! oneof does not match the target are all `INVALID_ARGUMENT`, decided in
//! [`crate::conversion::config`]. Nothing has been read or written when they are
//! returned: the tests assert that the fixture's stores were never called.

use architecture_application::AppState;
use architecture_application::config_service;

use tonic::{Request, Response, Status};

use crate::conversion::config as conversion;
use crate::error_mapping;
use crate::generated::config_service_server::{
    ConfigService as ConfigServiceApi, ConfigServiceServer,
};
use crate::generated::{
    GetConfigRequest, GetConfigResponse, UpdateConfigRequest, UpdateConfigResponse,
};

/// The `ConfigService` implementation.
///
/// `Clone` because tonic's generated server wrapper clones the service per connection;
/// the state behind it is already shared.
#[derive(Clone)]
pub struct ConfigService {
    state: AppState,
}

impl ConfigService {
    /// Serve the configuration use cases over the application state the host composed.
    pub fn new(state: AppState) -> Self {
        Self { state }
    }
}

/// Build the generated server wrapper the transport registers.
pub(crate) fn server(state: AppState) -> ConfigServiceServer<ConfigService> {
    ConfigServiceServer::new(ConfigService::new(state))
}

#[tonic::async_trait]
impl ConfigServiceApi for ConfigService {
    /// Read the configuration one target addresses.
    ///
    /// An absent document is not an error in either scope: the use case answers the
    /// defaults the domain declares.
    async fn get_config(
        &self,
        request: Request<GetConfigRequest>,
    ) -> Result<Response<GetConfigResponse>, Status> {
        let target = conversion::config_target(request.into_inner().target)?;

        let value = match &target {
            conversion::Target::Global => conversion::Value::Global(
                config_service::get_global_config(&self.state)
                    .map_err(|error| error_mapping::application_status(&error))?,
            ),
            conversion::Target::Project(workspace_id) => conversion::Value::Project(
                config_service::get_project_config(&self.state, workspace_id)
                    .map_err(|error| error_mapping::application_status(&error))?,
            ),
        };

        Ok(Response::new(conversion::get_config_response(&value)))
    }

    /// Write the configuration one target addresses.
    ///
    /// A rejected value leaves the stored configuration unchanged: the validation runs
    /// before the use case, and a failing use case is reported as its own status.
    async fn update_config(
        &self,
        request: Request<UpdateConfigRequest>,
    ) -> Result<Response<UpdateConfigResponse>, Status> {
        let request = request.into_inner();
        let target = conversion::config_target(request.target)?;
        let value = conversion::config_value(request.config, &target)?;

        match (target, value) {
            (conversion::Target::Global, conversion::Value::Global(config)) => {
                config_service::save_global_config(&self.state, config)
                    .map_err(|error| error_mapping::application_status(&error))?;
            }
            (conversion::Target::Project(workspace_id), conversion::Value::Project(config)) => {
                config_service::save_project_config(&self.state, &workspace_id, config)
                    .map_err(|error| error_mapping::application_status(&error))?;
            }
            // `config_value` guarantees the member matches the target, so this arm is
            // unreachable by construction. It answers the documented rejection instead
            // of panicking, because a panic in a request path is never the better
            // failure.
            _ => return Err(error_mapping::invalid_argument("config")),
        }

        Ok(Response::new(UpdateConfigResponse {}))
    }
}

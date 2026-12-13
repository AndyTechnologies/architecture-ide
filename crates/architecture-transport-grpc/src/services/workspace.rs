//! `WorkspaceService` over `architecture-application`.
//!
//! Three unary RPCs, and each one is the same five steps: validate, convert, call the
//! use case, convert the answer, map the failure. The service owns no state beyond
//! the [`AppState`] the host built, and it reaches no adapter directly — the
//! application ports are what actually do the work.

use architecture_application::AppState;
use architecture_application::workspace_service;

use tonic::{Request, Response, Status};

use crate::conversion::workspace as conversion;
use crate::error_mapping;
use crate::generated::workspace_service_server::{
    WorkspaceService as WorkspaceServiceApi, WorkspaceServiceServer,
};
use crate::generated::{
    CloseWorkspaceRequest, CloseWorkspaceResponse, ListWorkspacesRequest, ListWorkspacesResponse,
    OpenWorkspaceRequest, OpenWorkspaceResponse,
};

/// The `WorkspaceService` implementation.
///
/// `Clone` because tonic's generated server wrapper clones the service per
/// connection; the state behind it is already shared.
#[derive(Clone)]
pub struct WorkspaceService {
    state: AppState,
}

impl WorkspaceService {
    /// Serve the workspace use cases over the application state the host composed.
    pub fn new(state: AppState) -> Self {
        Self { state }
    }
}

/// Build the generated server wrapper the transport registers.
pub(crate) fn server(state: AppState) -> WorkspaceServiceServer<WorkspaceService> {
    WorkspaceServiceServer::new(WorkspaceService::new(state))
}

#[tonic::async_trait]
impl WorkspaceServiceApi for WorkspaceService {
    /// Open a workspace. The application canonicalises and de-duplicates, so
    /// re-opening a registered root answers with the same workspace.
    async fn open_workspace(
        &self,
        request: Request<OpenWorkspaceRequest>,
    ) -> Result<Response<OpenWorkspaceResponse>, Status> {
        let root = conversion::open_workspace_root(&request.into_inner())?;
        let workspace = workspace_service::open_workspace(&self.state, root)
            .map_err(|error| error_mapping::application_status(&error))?;
        Ok(Response::new(conversion::open_workspace_response(
            &workspace,
        )))
    }

    /// Close a workspace. Idempotent by contract: the application's boolean — "was
    /// anything closed" — is not part of the wire response and is deliberately not
    /// converted into one. An *unreadable* registry is not idempotent success, so the
    /// poison is reported as `INTERNAL` rather than answered as a close that happened
    /// (`docs/rfc/f0.2/ERROR-BOUNDARIES.md` §5).
    async fn close_workspace(
        &self,
        request: Request<CloseWorkspaceRequest>,
    ) -> Result<Response<CloseWorkspaceResponse>, Status> {
        let workspace_id = conversion::workspace_id(&request.into_inner().workspace_id)?;
        workspace_service::close_workspace(&self.state, &workspace_id)
            .map_err(|error| error_mapping::application_status(&error))?;
        Ok(Response::new(CloseWorkspaceResponse {}))
    }

    /// List the open workspaces in the application's deterministic order.
    async fn list_workspaces(
        &self,
        _request: Request<ListWorkspacesRequest>,
    ) -> Result<Response<ListWorkspacesResponse>, Status> {
        let workspaces = workspace_service::list_workspaces(&self.state)
            .map_err(|error| error_mapping::application_status(&error))?;
        Ok(Response::new(conversion::list_workspaces_response(
            &workspaces,
        )))
    }
}

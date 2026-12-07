//! `WorkspaceService` request validation and response conversion.
//!
//! The three RPCs are unary and simple on purpose: the first service exists to prove
//! the path, not to add surface. Each request is validated here (transport-level
//! only), handed to `architecture_application::workspace_service`, and the answer is
//! converted back here.
//!
//! # What is deliberately not converted
//!
//! `CloseWorkspaceRequest` carries an identifier and nothing else: the application
//! operation is idempotent, the proto response is empty by design, and the boolean
//! the old IPC command reported is not part of the contract, so it is read by
//! nobody. `ListWorkspacesRequest` is empty: no operation paginates today.

use std::path::PathBuf;

use architecture_domain::{IgnoreConfig, ProjectRef, Workspace, WorkspaceId};
use tonic::Status;

use crate::conversion::{optional_timestamp_to_proto, timestamp_to_proto};
use crate::error_mapping;
use crate::generated::{
    IgnoreConfiguration, ListWorkspacesResponse, OpenWorkspaceResponse, ProjectReference,
    Workspace as ProtoWorkspace,
};

/// Validate an `OpenWorkspace` request and turn it into the root the application
/// opens.
///
/// A blank or NUL-containing path is refused here because it is not a path at all;
/// existence, directory-ness and canonicalisation stay the application's decision.
pub fn open_workspace_root(
    request: &crate::generated::OpenWorkspaceRequest,
) -> Result<PathBuf, Status> {
    let root = request.root_path.as_str();
    if root.trim().is_empty() || root.contains('\0') {
        return Err(error_mapping::invalid_argument("root_path"));
    }
    Ok(PathBuf::from(root))
}

/// Validate a workspace identifier carried by a request.
///
/// An empty identifier names nothing; the application's "not found" is a different
/// answer for a well-formed identifier that happens to be unopened.
pub fn workspace_id(identifier: &str) -> Result<WorkspaceId, Status> {
    if identifier.trim().is_empty() {
        return Err(error_mapping::invalid_argument("workspace_id"));
    }
    Ok(WorkspaceId::new(identifier.to_string()))
}

/// Convert an application workspace into its transport presentation.
pub fn workspace_to_proto(workspace: &Workspace) -> ProtoWorkspace {
    ProtoWorkspace {
        id: workspace.id.0.clone(),
        root_path: workspace.root_path.to_string_lossy().to_string(),
        name: workspace.name.clone(),
        is_active: workspace.is_active,
        projects: workspace.projects.iter().map(project_to_proto).collect(),
        ignore_config: Some(ignore_config_to_proto(&workspace.ignore_config)),
        created_at: Some(timestamp_to_proto(workspace.created_at)),
        last_indexed_at: optional_timestamp_to_proto(workspace.last_indexed_at),
    }
}

/// Build the `OpenWorkspace` response from the application's answer.
pub fn open_workspace_response(workspace: &Workspace) -> OpenWorkspaceResponse {
    OpenWorkspaceResponse {
        workspace: Some(workspace_to_proto(workspace)),
    }
}

/// Build the `ListWorkspaces` response, preserving the application's ordering.
///
/// The listing is ordered by canonical root path by the application; converting in
/// iteration order keeps that order, and nothing here re-sorts it.
pub fn list_workspaces_response(workspaces: &[Workspace]) -> ListWorkspacesResponse {
    ListWorkspacesResponse {
        workspaces: workspaces.iter().map(workspace_to_proto).collect(),
    }
}

fn project_to_proto(project: &ProjectRef) -> ProjectReference {
    ProjectReference {
        id: project.id.0.clone(),
        name: project.name.clone(),
        manifest_path: project.manifest_path.clone(),
    }
}

fn ignore_config_to_proto(config: &IgnoreConfig) -> IgnoreConfiguration {
    IgnoreConfiguration {
        use_gitignore: config.use_gitignore,
        use_ignore: config.use_ignore,
        use_archide_ignore: config.use_archide_ignore,
        custom_patterns: config.custom_patterns.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generated::OpenWorkspaceRequest;
    use architecture_domain::{ProjectId, Timestamp};

    fn workspace() -> Workspace {
        let root = PathBuf::from("/fake/root");
        let workspace_id = WorkspaceId::new("/fake/root".to_string());
        Workspace {
            id: workspace_id.clone(),
            root_path: root,
            name: "root".to_string(),
            is_active: true,
            projects: vec![ProjectRef {
                id: ProjectId::from_manifest_path(&workspace_id, "Cargo.toml"),
                name: "root-crate".to_string(),
                manifest_path: "Cargo.toml".to_string(),
            }],
            ignore_config: IgnoreConfig {
                use_gitignore: false,
                use_ignore: true,
                use_archide_ignore: false,
                custom_patterns: vec!["/dist".to_string()],
            },
            created_at: Timestamp::from_millis(1_700_000_000_001),
            last_indexed_at: None,
        }
    }

    /// Every field of the application's answer survives the conversion, including
    /// the absent optional instant.
    #[test]
    fn a_workspace_is_presented_field_by_field() {
        let domain = workspace();
        let proto = workspace_to_proto(&domain);

        assert_eq!(proto.id, "/fake/root");
        assert_eq!(proto.root_path, "/fake/root");
        assert_eq!(proto.name, "root");
        assert!(proto.is_active);
        assert_eq!(proto.projects.len(), 1);
        assert_eq!(proto.projects[0].id, domain.projects[0].id.0);
        assert_eq!(proto.projects[0].name, "root-crate");
        assert_eq!(proto.projects[0].manifest_path, "Cargo.toml");

        let ignore = proto.ignore_config.expect("an ignore configuration");
        assert!(!ignore.use_gitignore);
        assert!(ignore.use_ignore);
        assert!(!ignore.use_archide_ignore);
        assert_eq!(ignore.custom_patterns, vec!["/dist"]);

        assert_eq!(
            proto.created_at,
            Some(prost_types::Timestamp {
                seconds: 1_700_000_000,
                nanos: 1_000_000,
            })
        );
        assert_eq!(proto.last_indexed_at, None);
    }

    /// The listing keeps the order the application produced.
    #[test]
    fn a_listing_preserves_the_application_order() {
        let mut alpha = workspace();
        alpha.id = WorkspaceId::new("/fake/alpha".to_string());
        alpha.root_path = PathBuf::from("/fake/alpha");
        let mut zulu = workspace();
        zulu.id = WorkspaceId::new("/fake/zulu".to_string());
        zulu.root_path = PathBuf::from("/fake/zulu");

        let response = list_workspaces_response(&[alpha, zulu]);
        let ids: Vec<&str> = response
            .workspaces
            .iter()
            .map(|workspace| workspace.id.as_str())
            .collect();
        assert_eq!(ids, vec!["/fake/alpha", "/fake/zulu"]);
    }

    /// The transport-level validators reject only what is not a value at all.
    #[test]
    fn request_validation_rejects_blank_and_nul_but_not_a_real_path() {
        let valid = open_workspace_root(&OpenWorkspaceRequest {
            root_path: "/fake/root".to_string(),
        })
        .expect("a real path is accepted");
        assert_eq!(valid, PathBuf::from("/fake/root"));

        for rejected in ["", "   ", "/fake/\0root"] {
            let status = open_workspace_root(&OpenWorkspaceRequest {
                root_path: rejected.to_string(),
            })
            .expect_err("the request is rejected");
            assert_eq!(status.code(), tonic::Code::InvalidArgument);
        }

        assert!(workspace_id("ws-1").is_ok());
        assert!(workspace_id("  ").is_err());
    }
}

//! `GraphService` over `architecture-application`.
//!
//! Two unary RPCs, each the same five steps as the other services: validate,
//! convert, call the use case, convert the answer, map the failure.
//! `graph_service` now consults the real graph repository instead of returning
//! `InvalidState("not implemented yet")` (RFC-004 S2), so this service answers
//! with the graph the repository holds.

use architecture_application::AppState;
use architecture_application::graph_service;
use architecture_domain::{
    AbstractionLevel, ArchitectureEdge, ArchitectureNode, EdgeKind, GraphProjection, NodeKind,
    Projection, ResolutionStatus, Viewpoint,
};
use tonic::{Request, Response, Status};

use crate::error_mapping;
use crate::generated::graph_service_server::{GraphService as GraphServiceApi, GraphServiceServer};
use crate::generated::{
    Edge, GetGraphProjectionRequest, GetGraphProjectionResponse, GetGraphRequest, GetGraphResponse,
    Graph, Node, Projection as ProtoProjection,
};

/// The `GraphService` implementation.
///
/// `Clone` because tonic's generated server wrapper clones the service per
/// connection; the state behind it is already shared.
#[derive(Clone)]
pub struct GraphService {
    state: AppState,
}

impl GraphService {
    /// Serve the graph use cases over the application state the host composed.
    pub fn new(state: AppState) -> Self {
        Self { state }
    }
}

/// Build the generated server wrapper the transport registers.
pub(crate) fn server(state: AppState) -> GraphServiceServer<GraphService> {
    GraphServiceServer::new(GraphService::new(state))
}

#[tonic::async_trait]
impl GraphServiceApi for GraphService {
    /// The full graph of one workspace: every node and edge the repository holds
    /// for it.
    async fn get_graph(
        &self,
        request: Request<GetGraphRequest>,
    ) -> Result<Response<GetGraphResponse>, Status> {
        let request = request.into_inner();
        let workspace_id = workspace_id(&request.workspace_id)?;
        let graph = graph_service::get_full_graph(&self.state, &workspace_id)
            .map_err(|error| error_mapping::application_status(&error))?;
        Ok(Response::new(GetGraphResponse {
            graph: Some(graph_to_proto(&graph)),
        }))
    }

    /// One projection of the graph: the nodes and edges the requested view
    /// renders.
    async fn get_graph_projection(
        &self,
        request: Request<GetGraphProjectionRequest>,
    ) -> Result<Response<GetGraphProjectionResponse>, Status> {
        let request = request.into_inner();
        let workspace_id = workspace_id(&request.workspace_id)?;
        let projection = projection(request.projection)?;
        let graph_projection =
            graph_service::get_graph_projection(&self.state, &workspace_id, projection)
                .map_err(|error| error_mapping::application_status(&error))?;
        Ok(Response::new(GetGraphProjectionResponse {
            projection: Some(graph_projection_to_proto(&graph_projection)),
        }))
    }
}

/// Validate a workspace identifier carried by a request.
///
/// An empty identifier names nothing; the application's "not found" is a
/// different answer for a well-formed identifier that happens to be unopened.
fn workspace_id(identifier: &str) -> Result<architecture_domain::WorkspaceId, Status> {
    if identifier.trim().is_empty() {
        return Err(error_mapping::invalid_argument("workspace_id"));
    }
    Ok(architecture_domain::WorkspaceId::new(
        identifier.to_string(),
    ))
}

/// Validate the projection a request names and turn it into the domain value.
///
/// The wire carries the proto enum as `i32`; `Unspecified` (0) and any unknown
/// value name no projection at all, so they are `INVALID_ARGUMENT` before
/// anything is read.
fn projection(value: i32) -> Result<Projection, Status> {
    match ProtoProjection::try_from(value) {
        Ok(ProtoProjection::PhysicalProject) => Ok(Projection::PHYSICAL_PROJECT),
        Ok(ProtoProjection::PhysicalModule) => Ok(Projection::PHYSICAL_MODULE),
        Ok(ProtoProjection::LogicalProject) => Ok(Projection::LOGICAL_PROJECT),
        Ok(ProtoProjection::LogicalModule) => Ok(Projection::LOGICAL_MODULE),
        Ok(ProtoProjection::Unspecified) | Err(_) => {
            Err(error_mapping::invalid_argument("projection"))
        }
    }
}

/// Render one domain node as its transport presentation.
fn node_to_proto(node: &ArchitectureNode) -> Node {
    Node {
        id: node.id.hex(),
        kind: node_kind_to_proto(node.kind),
        name: node.name.clone(),
        workspace_id: node.workspace_id.0.clone(),
        qualified_name: node.qualified_name.as_deref().map(str::to_string),
        project_id: node.project_id.as_ref().map(|id| id.0.clone()),
        package_id: node.package_id.as_ref().map(|id| id.0.clone()),
        parent_id: node.parent_id.map(|id| id.hex()),
    }
}

/// Render one domain edge as its transport presentation.
fn edge_to_proto(edge: &ArchitectureEdge) -> Edge {
    Edge {
        id: edge.id.hex(),
        source: edge.source.hex(),
        target: edge.target.hex(),
        kind: edge_kind_to_proto(edge.kind),
        resolution: resolution_status_to_proto(edge.resolution),
    }
}

/// Render a domain graph as its transport presentation.
fn graph_to_proto(graph: &architecture_domain::ArchitectureGraph) -> Graph {
    Graph {
        workspace_id: graph.workspace_id.0.clone(),
        snapshot_id: graph.snapshot_id.hex(),
        nodes: graph.nodes.values().map(node_to_proto).collect(),
        edges: graph.edges.values().map(edge_to_proto).collect(),
    }
}

/// Render a domain graph projection as its transport presentation.
fn graph_projection_to_proto(
    graph_projection: &GraphProjection,
) -> crate::generated::GraphProjection {
    crate::generated::GraphProjection {
        projection: projection_to_proto(graph_projection.projection),
        nodes: graph_projection.nodes.iter().map(node_to_proto).collect(),
        edges: graph_projection.edges.iter().map(edge_to_proto).collect(),
    }
}

fn node_kind_to_proto(kind: NodeKind) -> String {
    kind.canonical_token().to_string()
}

fn edge_kind_to_proto(kind: EdgeKind) -> String {
    kind.canonical_token().to_string()
}

fn resolution_status_to_proto(status: ResolutionStatus) -> String {
    match status {
        ResolutionStatus::Resolved => "resolved",
        ResolutionStatus::External => "external",
        ResolutionStatus::Unresolved => "unresolved",
        ResolutionStatus::Ambiguous => "ambiguous",
        ResolutionStatus::Unsupported => "unsupported",
    }
    .to_string()
}

fn projection_to_proto(projection: Projection) -> i32 {
    match (projection.viewpoint, projection.abstraction) {
        (Viewpoint::Physical, AbstractionLevel::Project) => 1,
        (Viewpoint::Physical, AbstractionLevel::Module) => 2,
        (Viewpoint::Logical, AbstractionLevel::Project) => 3,
        (Viewpoint::Logical, AbstractionLevel::Module) => 4,
        // Only the four MVP projections exist; a projection validated by
        // [`projection`] can never reach this arm.
        _ => 0,
    }
}

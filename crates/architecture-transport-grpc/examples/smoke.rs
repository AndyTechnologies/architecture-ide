//! Smoke test for the graph gRPC service (RFC-004, Spec S3).
//!
//! Starts a `GrpcServer` with only the graph service registered over an
//! in-memory `AppState`, connects a real `GraphServiceClient` with the bearer
//! token, calls `GetGraph` for an open workspace, prints the number of nodes
//! and edges of the returned graph, and shuts the server down cleanly.
//!
//! The graph repository and every application port are fakes implemented
//! locally in this example, exactly as the option 2 of T7 approves: no type
//! from `architecture-infrastructure` (such as `PetgraphGraphRepository`) is
//! used, because it is not a dependency of this crate.

#![allow(
    dead_code,
    reason = "the fake ports implement every trait method; some methods exist only to satisfy the trait and are never called by the smoke flow"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use architecture_application::AppState;
use architecture_application::ports::{
    GlobalConfigStore, IndexingTaskLauncher, PortError, ProjectConfigStore, SessionCoordinator,
    WorkspaceDiscovery,
};
use architecture_application::session_event::{SessionWatch, WatchError};
use architecture_domain::{
    ArchitectureEdge, ArchitectureGraph, ArchitectureGraphRepository, ArchitectureNode, EdgeId,
    EdgeKind, EdgeWrite, EvidenceKind, GlobalConfig, GraphBatch, GraphCounts, GraphDiff,
    GraphElement, GraphHandle, GraphRepositoryError, GraphVerification, IgnoreConfig,
    IndexingConfig, IndexingSession, NodeAttributes, NodeId, NodeKind, NodeWrite, ResolutionStatus,
    SessionId, SnapshotId, Timestamp, Workspace, WorkspaceId,
};
use architecture_transport_grpc::generated::GetGraphRequest;
use architecture_transport_grpc::generated::graph_service_client::GraphServiceClient;
use architecture_transport_grpc::server::{GrpcServer, ServerSettings};
use tonic::Request;
use tonic::transport::Endpoint;

// ---- Fakes locales de los puertos de aplicación ---------------------------
// Todos implementan la totalidad de su trait con respuestas vacías o errores
// tipados, para que `AppState` se pueda compilar sin el adaptador real.

struct FakeCoordinator;

impl SessionCoordinator for FakeCoordinator {
    fn start_session(
        &self,
        _workspace_id: WorkspaceId,
        _config: IndexingConfig,
    ) -> Result<SessionId, PortError> {
        Err(PortError::new("indexing is not part of the smoke example"))
    }

    fn cancel_session(&self, _session_id: &SessionId) -> Result<(), PortError> {
        Err(PortError::new("indexing is not part of the smoke example"))
    }

    fn retry_session(&self, _session_id: &SessionId) -> Result<SessionId, PortError> {
        Err(PortError::new("indexing is not part of the smoke example"))
    }

    fn get_session(&self, _session_id: &SessionId) -> Result<Option<IndexingSession>, PortError> {
        Ok(None)
    }

    fn list_sessions(&self) -> Result<Vec<IndexingSession>, PortError> {
        Ok(Vec::new())
    }

    fn list_active_sessions(&self) -> Result<Vec<IndexingSession>, PortError> {
        Ok(Vec::new())
    }

    fn watch_session(
        &self,
        _session_id: &SessionId,
        _from_sequence: u64,
    ) -> Result<Box<dyn SessionWatch>, WatchError> {
        Err(WatchError::SessionNotFound {
            session_id: SessionId::from_string("unknown".to_string()),
        })
    }

    fn run_indexing(&self, _session_id: &SessionId) -> Result<(), PortError> {
        Err(PortError::new("indexing is not part of the smoke example"))
    }

    fn fail_session(&self, _session_id: &SessionId, _error: String) -> Result<(), PortError> {
        Err(PortError::new("indexing is not part of the smoke example"))
    }
}

struct FakeDiscovery;

impl WorkspaceDiscovery for FakeDiscovery {
    fn resolve_root(&self, _root_path: PathBuf) -> Result<PathBuf, PortError> {
        Err(PortError::new("discovery is not part of the smoke example"))
    }

    fn open_workspace(&self, _root_path: PathBuf) -> Result<Workspace, PortError> {
        Err(PortError::new("discovery is not part of the smoke example"))
    }
}

struct FakeProjectConfigStore;

impl ProjectConfigStore for FakeProjectConfigStore {
    fn load(&self, _workspace_root: &Path) -> Result<IgnoreConfig, PortError> {
        Ok(IgnoreConfig::default())
    }

    fn save(&self, _workspace_root: &Path, _config: IgnoreConfig) -> Result<(), PortError> {
        Ok(())
    }
}

struct FakeGlobalConfigStore;

impl GlobalConfigStore for FakeGlobalConfigStore {
    fn load(&self) -> Result<GlobalConfig, PortError> {
        Ok(GlobalConfig::default())
    }

    fn save(&self, _config: GlobalConfig) -> Result<(), PortError> {
        Ok(())
    }
}

struct FakeIndexingTaskLauncher;

impl IndexingTaskLauncher for FakeIndexingTaskLauncher {
    fn launch(&self, _session_id: SessionId) -> Result<(), PortError> {
        Err(PortError::new("indexing is not part of the smoke example"))
    }
}

// ---- Fake local de ArchitectureGraphRepository -----------------------------
// Almacenamiento en memoria con BTreeMap; lecturas devuelven valores vacíos
// cuando no hay nada almacenado y los manejadores desconocidos devuelven
// `GraphRepositoryError::InvalidHandle`.

#[derive(Default)]
struct FakeGraphRepository {
    graphs: Arc<Mutex<BTreeMap<GraphHandle, GraphSlot>>>,
    next_token: Arc<Mutex<u64>>,
}

struct GraphSlot {
    workspace: WorkspaceId,
    nodes: BTreeMap<NodeId, ArchitectureNode>,
    edges: BTreeMap<EdgeId, ArchitectureEdge>,
}

impl ArchitectureGraphRepository for FakeGraphRepository {
    fn create(&self, workspace: &WorkspaceId) -> Result<GraphHandle, GraphRepositoryError> {
        let mut graphs = self.graphs.lock().unwrap();
        let mut token = self.next_token.lock().unwrap();
        *token += 1;
        let handle = GraphHandle::from_repository_token(*token);
        graphs.insert(
            handle.clone(),
            GraphSlot {
                workspace: workspace.clone(),
                nodes: BTreeMap::new(),
                edges: BTreeMap::new(),
            },
        );
        Ok(handle)
    }

    fn open(&self, handle: &GraphHandle) -> Result<(), GraphRepositoryError> {
        let graphs = self.graphs.lock().unwrap();
        if graphs.contains_key(handle) {
            Ok(())
        } else {
            Err(GraphRepositoryError::InvalidHandle)
        }
    }

    fn drop_graph(&self, handle: &GraphHandle) -> Result<(), GraphRepositoryError> {
        let mut graphs = self.graphs.lock().unwrap();
        graphs
            .remove(handle)
            .map(|_| ())
            .ok_or(GraphRepositoryError::InvalidHandle)
    }

    fn list(&self, workspace: &WorkspaceId) -> Result<Vec<GraphHandle>, GraphRepositoryError> {
        let graphs = self.graphs.lock().unwrap();
        Ok(graphs
            .iter()
            .filter(|(_, slot)| &slot.workspace == workspace)
            .map(|(handle, _)| handle.clone())
            .collect())
    }

    fn upsert_node(
        &self,
        handle: &GraphHandle,
        node: ArchitectureNode,
    ) -> Result<NodeWrite, GraphRepositoryError> {
        let mut graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get_mut(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        let is_new = slot.nodes.insert(node.id, node).is_none();
        Ok(if is_new {
            NodeWrite::Inserted
        } else {
            NodeWrite::Updated
        })
    }

    fn remove_node(
        &self,
        handle: &GraphHandle,
        node: &NodeId,
    ) -> Result<Vec<EdgeId>, GraphRepositoryError> {
        let mut graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get_mut(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        let removed_edges: Vec<EdgeId> = slot
            .edges
            .iter()
            .filter(|(_, edge)| edge.source == *node || edge.target == *node)
            .map(|(id, _)| *id)
            .collect();
        for id in &removed_edges {
            slot.edges.remove(id);
        }
        slot.nodes.remove(node);
        Ok(removed_edges)
    }

    fn insert_edge(
        &self,
        handle: &GraphHandle,
        edge: ArchitectureEdge,
    ) -> Result<EdgeWrite, GraphRepositoryError> {
        let mut graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get_mut(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        if !slot.nodes.contains_key(&edge.source) {
            return Err(GraphRepositoryError::OrphanEndpoint {
                edge_id: edge.id,
                missing: edge.source,
            });
        }
        if !slot.nodes.contains_key(&edge.target) {
            return Err(GraphRepositoryError::OrphanEndpoint {
                edge_id: edge.id,
                missing: edge.target,
            });
        }
        let is_new = slot.edges.insert(edge.id, edge).is_none();
        Ok(if is_new {
            EdgeWrite::Inserted
        } else {
            EdgeWrite::Updated
        })
    }

    fn remove_edge(&self, handle: &GraphHandle, edge: &EdgeId) -> Result<(), GraphRepositoryError> {
        let mut graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get_mut(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        slot.edges
            .remove(edge)
            .map(|_| ())
            .ok_or(GraphRepositoryError::NotFound(GraphElement::Edge(*edge)))
    }

    fn node(
        &self,
        handle: &GraphHandle,
        node: &NodeId,
    ) -> Result<Option<ArchitectureNode>, GraphRepositoryError> {
        let graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        Ok(slot.nodes.get(node).cloned())
    }

    fn edge(
        &self,
        handle: &GraphHandle,
        edge: &EdgeId,
    ) -> Result<Option<ArchitectureEdge>, GraphRepositoryError> {
        let graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        Ok(slot.edges.get(edge).cloned())
    }

    fn outgoing(
        &self,
        handle: &GraphHandle,
        node: &NodeId,
    ) -> Result<Vec<EdgeId>, GraphRepositoryError> {
        let graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        Ok(slot
            .edges
            .iter()
            .filter(|(_, edge)| edge.source == *node)
            .map(|(id, _)| *id)
            .collect())
    }

    fn incoming(
        &self,
        handle: &GraphHandle,
        node: &NodeId,
    ) -> Result<Vec<EdgeId>, GraphRepositoryError> {
        let graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        Ok(slot
            .edges
            .iter()
            .filter(|(_, edge)| edge.target == *node)
            .map(|(id, _)| *id)
            .collect())
    }

    fn edges_of_kind(
        &self,
        handle: &GraphHandle,
        kind: EdgeKind,
    ) -> Result<Vec<ArchitectureEdge>, GraphRepositoryError> {
        let graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        Ok(slot
            .edges
            .values()
            .filter(|edge| edge.kind == kind)
            .cloned()
            .collect())
    }

    fn counts(&self, handle: &GraphHandle) -> Result<GraphCounts, GraphRepositoryError> {
        let graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        Ok(GraphCounts {
            nodes: slot.nodes.len(),
            edges: slot.edges.len(),
        })
    }

    fn replace_with(
        &self,
        handle: &GraphHandle,
        batch: GraphBatch,
    ) -> Result<GraphDiff, GraphRepositoryError> {
        if !batch.replace {
            return Err(GraphRepositoryError::UnsupportedBatch);
        }
        let mut graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get_mut(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        let removed_nodes: Vec<NodeId> = slot.nodes.keys().cloned().collect();
        let removed_edges: Vec<EdgeId> = slot.edges.keys().cloned().collect();
        let mut added_nodes: Vec<NodeId> = Vec::new();
        let mut added_edges: Vec<EdgeId> = Vec::new();
        let mut nodes_changed: Vec<NodeId> = Vec::new();
        for node in batch.nodes {
            if slot.nodes.contains_key(&node.id) {
                nodes_changed.push(node.id);
            } else {
                added_nodes.push(node.id);
            }
            slot.nodes.insert(node.id, node);
        }
        for edge in batch.edges {
            if !slot.edges.contains_key(&edge.id) {
                added_edges.push(edge.id);
            }
            slot.edges.insert(edge.id, edge);
        }
        added_nodes.sort();
        added_edges.sort();
        nodes_changed.sort();
        Ok(GraphDiff {
            added_nodes,
            removed_nodes,
            added_edges,
            removed_edges,
            nodes_changed,
        })
    }

    fn verify(&self, handle: &GraphHandle) -> Result<GraphVerification, GraphRepositoryError> {
        let graphs = self.graphs.lock().unwrap();
        graphs
            .get(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        Ok(GraphVerification { issues: Vec::new() })
    }

    fn snapshot(&self, handle: &GraphHandle) -> Result<ArchitectureGraph, GraphRepositoryError> {
        let graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        let mut graph =
            ArchitectureGraph::new(slot.workspace.clone(), SnapshotId([0u8; 32]), String::new());
        for node in slot.nodes.values() {
            graph.add_node(node.clone());
        }
        for edge in slot.edges.values() {
            graph.add_edge(edge.clone());
        }
        Ok(graph)
    }
}

// ---- Flujo de humo ---------------------------------------------------------

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let workspace_id = WorkspaceId::new("/tmp/smoke-workspace".to_string());

    // 1. Fake local del repositorio de grafos, poblado con dos nodos y una arista.
    let graph_repository: Arc<dyn ArchitectureGraphRepository> =
        Arc::new(FakeGraphRepository::default());
    let handle = graph_repository.create(&workspace_id)?;
    let node_a = ArchitectureNode::new(
        NodeId::from_bytes([1u8; 32]),
        NodeKind::File,
        "main.rs".to_string(),
        Some("src/main.rs".to_string()),
        workspace_id.clone(),
        None,
        None,
        None,
        None,
        NodeAttributes::default(),
    );
    let node_b = ArchitectureNode::new(
        NodeId::from_bytes([2u8; 32]),
        NodeKind::File,
        "lib.rs".to_string(),
        Some("src/lib.rs".to_string()),
        workspace_id.clone(),
        None,
        None,
        None,
        None,
        NodeAttributes::default(),
    );
    graph_repository.upsert_node(&handle, node_a)?;
    graph_repository.upsert_node(&handle, node_b)?;
    let edge = ArchitectureEdge::new(
        EdgeId::from_bytes([3u8; 32]),
        NodeId::from_bytes([1u8; 32]),
        NodeId::from_bytes([2u8; 32]),
        EdgeKind::Imports,
        ResolutionStatus::Resolved,
        EvidenceKind::Syntax,
        None,
    );
    graph_repository.insert_edge(&handle, edge)?;

    // 2. AppState con los fakes de puerto y el repositorio de grafos local.
    let state = AppState::new(
        Arc::new(FakeCoordinator),
        Arc::new(FakeIndexingTaskLauncher),
        Arc::new(FakeDiscovery),
        Arc::new(FakeProjectConfigStore),
        Arc::new(FakeGlobalConfigStore),
        graph_repository,
    );

    // 3. Registrar el workspace como abierto.
    let workspace = Workspace {
        id: workspace_id.clone(),
        root_path: PathBuf::from("/tmp/smoke-workspace"),
        name: "smoke-workspace".to_string(),
        is_active: true,
        projects: Vec::new(),
        ignore_config: IgnoreConfig::default(),
        created_at: Timestamp::from_millis(0),
        last_indexed_at: None,
    };
    state
        .workspaces
        .write()
        .unwrap()
        .insert(workspace_id.clone(), workspace);

    // 4. Servidor gRPC con solo el servicio de grafo, preparado en un puerto
    //    efímero de loopback.
    let settings = ServerSettings::for_desktop();
    let prepared = GrpcServer::new(settings)
        .with_graph_service(state.clone())
        .prepare()
        .await?;

    let endpoint = prepared.endpoint();
    let address = endpoint.address();
    let token = endpoint.token().clone();
    let authorization = token
        .bearer()
        .expect("el servidor preparado tiene una credencial de bearer");

    let shutdown = prepared.shutdown_handle();
    let serve_task = tokio::spawn(prepared.serve());

    // 5. Cliente gRPC real conectado al endpoint, con el bearer token.
    let channel = Endpoint::from_shared(format!("http://{address}"))
        .expect("un endpoint de loopback válido")
        .connect()
        .await?;

    let mut client = GraphServiceClient::new(channel);
    let mut request = Request::new(GetGraphRequest {
        workspace_id: workspace_id.0.clone(),
    });
    request
        .metadata_mut()
        .insert("authorization", authorization.parse()?);

    // 6. Llamada e impresión del resultado.
    let graph = client
        .get_graph(request)
        .await?
        .into_inner()
        .graph
        .expect("el servicio de grafo responde con un grafo");
    println!(
        "grafo: {} nodos, {} aristas",
        graph.nodes.len(),
        graph.edges.len()
    );

    // 7. Cierre limpio del servidor.
    shutdown.shutdown();
    serve_task.await??;

    Ok(())
}

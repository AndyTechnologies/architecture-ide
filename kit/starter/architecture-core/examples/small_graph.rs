use architecture_core_starter::{
    layout_grid, GraphNode, GraphRelation, GraphSnapshot, NodeKind, RelationKind,
    SnapshotStore, SourceEvidence, StableId,
};

fn stable_id(name: &str) -> StableId {
    StableId::from_parts(&["demo", "typescript", "src/order.ts", name]).unwrap()
}

fn evidence() -> SourceEvidence {
    SourceEvidence { provider: "codegraph".into(), relative_path: "src/order.ts".into(), source_version: 1 }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut graph = GraphSnapshot::new(1);
    let service = stable_id("OrderService");
    let repository = stable_id("OrderRepository");
    graph.add_node(GraphNode { id: service.clone(), name: "OrderService".into(), kind: NodeKind::Class, evidence: evidence() })?;
    graph.add_node(GraphNode { id: repository.clone(), name: "OrderRepository".into(), kind: NodeKind::Class, evidence: evidence() })?;
    graph.add_relation(GraphRelation {
        id: StableId::from_parts(&["demo", "uses", "OrderService", "OrderRepository"])?,
        source: service, target: repository, kind: RelationKind::Imports, evidence: evidence(),
    })?;
    let mut snapshots = SnapshotStore::new();
    snapshots.publish(graph, None)?;
    for placement in layout_grid(snapshots.current().unwrap(), 2)? {
        println!("{} => ({}, {})", placement.id, placement.x, placement.y);
    }
    Ok(())
}

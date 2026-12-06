use crate::graph::{GraphError, GraphSnapshot};
use crate::identity::StableId;

#[derive(Debug, Clone, PartialEq)]
pub struct NodePlacement {
    pub id: StableId,
    pub x: f64,
    pub y: f64,
}

/// Demostración determinista (grid). NO es el layout jerárquico final.
pub fn layout_grid(graph: &GraphSnapshot, columns: usize) -> Result<Vec<NodePlacement>, GraphError> {
    graph.validate()?;
    let columns = columns.max(1);
    Ok(graph.nodes.keys().enumerate().map(|(i, id)| NodePlacement {
        id: id.clone(),
        x: (i % columns) as f64 * 260.0,
        y: (i / columns) as f64 * 140.0,
    }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{GraphNode, NodeKind, SourceEvidence};

    #[test]
    fn layout_es_reproducible_ante_diferente_orden_de_insercion() {
        fn build(reverse: bool) -> GraphSnapshot {
            let mut graph = GraphSnapshot::new(1);
            let names = if reverse { ["B", "A"] } else { ["A", "B"] };
            for name in names {
                graph.add_node(GraphNode {
                    id: StableId::from_parts(&[name]).unwrap(),
                    name: name.into(),
                    kind: NodeKind::Class,
                    evidence: SourceEvidence { provider: "codegraph".into(), relative_path: "x.rs".into(), source_version: 1 },
                }).unwrap();
            }
            graph
        }
        assert_eq!(layout_grid(&build(false), 2).unwrap(), layout_grid(&build(true), 2).unwrap());
    }
}

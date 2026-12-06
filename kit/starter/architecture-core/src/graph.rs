use std::collections::BTreeMap;
use std::fmt::{Display, Formatter};

use crate::identity::StableId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    Project,
    Package,
    Module,
    File,
    Class,
    Interface,
    Function,
    Method,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelationKind {
    Contains,
    Imports,
    Calls,
    Implements,
    Extends,
}

/// Evidencia de una relación confirmada. Las referencias dudosas NO son aristas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceEvidence {
    pub provider: String,
    pub relative_path: String,
    pub source_version: u64,
}

impl SourceEvidence {
    pub fn validate(&self) -> Result<(), GraphError> {
        if self.provider.trim().is_empty() || self.relative_path.trim().is_empty() {
            return Err(GraphError::MissingEvidence);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphNode {
    pub id: StableId,
    pub name: String,
    pub kind: NodeKind,
    pub evidence: SourceEvidence,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphRelation {
    pub id: StableId,
    pub source: StableId,
    pub target: StableId,
    pub kind: RelationKind,
    pub evidence: SourceEvidence,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraphError {
    DuplicateNode,
    DuplicateRelation,
    UnknownEndpoint,
    MissingEvidence,
    InvalidName,
    StaleRevision,
    InvalidRevision,
}

impl Display for GraphError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self)
    }
}

impl std::error::Error for GraphError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphSnapshot {
    pub revision: u64,
    pub nodes: BTreeMap<StableId, GraphNode>,
    pub relations: BTreeMap<StableId, GraphRelation>,
}

impl GraphSnapshot {
    pub fn new(revision: u64) -> Self {
        Self { revision, nodes: BTreeMap::new(), relations: BTreeMap::new() }
    }

    pub fn add_node(&mut self, node: GraphNode) -> Result<(), GraphError> {
        if node.name.trim().is_empty() { return Err(GraphError::InvalidName); }
        node.evidence.validate()?;
        if self.nodes.contains_key(&node.id) { return Err(GraphError::DuplicateNode); }
        self.nodes.insert(node.id.clone(), node);
        Ok(())
    }

    pub fn add_relation(&mut self, relation: GraphRelation) -> Result<(), GraphError> {
        relation.evidence.validate()?;
        if self.relations.contains_key(&relation.id) { return Err(GraphError::DuplicateRelation); }
        if !self.nodes.contains_key(&relation.source) || !self.nodes.contains_key(&relation.target) {
            return Err(GraphError::UnknownEndpoint);
        }
        self.relations.insert(relation.id.clone(), relation);
        Ok(())
    }

    pub fn validate(&self) -> Result<(), GraphError> {
        for (key, node) in &self.nodes {
            if key != &node.id || node.name.trim().is_empty() { return Err(GraphError::InvalidName); }
            node.evidence.validate()?;
        }
        for (key, relation) in &self.relations {
            if key != &relation.id || !self.nodes.contains_key(&relation.source)
                || !self.nodes.contains_key(&relation.target) { return Err(GraphError::UnknownEndpoint); }
            relation.evidence.validate()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(value: &str) -> StableId { StableId::from_parts(&[value]).unwrap() }
    fn evidence() -> SourceEvidence {
        SourceEvidence { provider: "codegraph".into(), relative_path: "lib.rs".into(), source_version: 1 }
    }

    #[test]
    fn aristas_sin_destino_confirmado_se_rechazan() {
        let mut graph = GraphSnapshot::new(1);
        graph.add_node(GraphNode { id: id("a"), name: "A".into(), kind: NodeKind::Class, evidence: evidence() }).unwrap();
        let relation = GraphRelation { id: id("rel"), source: id("a"), target: id("b"), kind: RelationKind::Calls, evidence: evidence() };
        assert_eq!(graph.add_relation(relation), Err(GraphError::UnknownEndpoint));
    }

    #[test]
    fn evidencia_vacia_se_rechaza() {
        let mut graph = GraphSnapshot::new(1);
        let bad = SourceEvidence { provider: String::new(), relative_path: "a.rs".into(), source_version: 1 };
        let node = GraphNode { id: id("a"), name: "A".into(), kind: NodeKind::Class, evidence: bad };
        assert_eq!(graph.add_node(node), Err(GraphError::MissingEvidence));
    }
}

//! The Petgraph graph backend.
//!
//! Storage lives in `petgraph_graph`, the domain-identifier-to-index translation in
//! `index_mapping`; the adapter that implements the domain contract lives in
//! `crate::graph::repositories::petgraph_repository`.
//!
//! The whole module is crate-private for one reason: `NodeIndex` and `EdgeIndex` are
//! an implementation detail of this backend and appear in no public signature (S3).
//! A consumer selects a backend through `crate::graph::repositories` and never names
//! a storage type or an index.

pub(crate) mod index_mapping;
pub(crate) mod petgraph_graph;

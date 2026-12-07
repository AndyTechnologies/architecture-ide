//! Repository implementations of the domain contract.
//!
//! Both implementations of `ArchitectureGraphRepository` live here:
//! `LegacyGraphRepository` (ordered `BTreeMap` storage) and `PetgraphGraphRepository`
//! (`StableGraph` storage). Neither is a default: choosing a backend is the
//! composition root's decision, not a constant baked into this module.

pub mod legacy_repository;
pub mod petgraph_repository;

pub use legacy_repository::LegacyGraphRepository;
pub use petgraph_repository::PetgraphGraphRepository;

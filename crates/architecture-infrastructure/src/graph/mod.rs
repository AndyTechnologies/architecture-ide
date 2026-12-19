//! Graph adapters: the storage backends of `ArchitectureGraphRepository` and the
//! reusable contract suite that every backend must satisfy.
//!
//! `legacy` and `petgraph` are crate-private storage: a consumer selects a backend
//! through `repositories` and never names a storage type or an index.
//! `contract_suite` is public on purpose — it is the shared Level A suite, and every
//! backend is proved by it rather than by a bespoke test of its own.
//!
//! Two backends exist and neither is selectable from here: choosing between Legacy
//! and Petgraph belongs to the composition root (a later slice), so this module
//! exposes both implementations and no default.

pub mod contract_suite;
pub(crate) mod legacy;
pub(crate) mod petgraph;
pub mod repositories;
#[cfg(test)]
mod resolution_status_tests;

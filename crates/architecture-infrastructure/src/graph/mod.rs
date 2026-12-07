//! Graph adapters: the storage backends of `ArchitectureGraphRepository` and the
//! reusable contract suite that every backend must satisfy.
//!
//! `legacy` is crate-private storage: a consumer selects a backend through
//! `repositories` and never names a storage type. `contract_suite` is public on
//! purpose — it is the shared Level A suite, and every backend, including the one F3
//! adds, is proved by it rather than by a bespoke test of its own.

pub mod contract_suite;
pub(crate) mod legacy;
pub mod repositories;

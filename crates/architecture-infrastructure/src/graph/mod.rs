//! Graph adapters: the storage backends of `ArchitectureGraphRepository` and the
//! reusable contract suite that every backend must satisfy.
//!
//! `legacy` is crate-private storage. Only `repositories` is public API: a consumer
//! selects a backend and never names a storage type.

pub mod contract_suite;
pub(crate) mod legacy;
pub mod repositories;

//! Language frontends: the parsers RFC-003 puts behind `ports::LanguageFrontend`.
//!
//! One module per grammar. RFC-002 §8.8 keeps every parser, grammar and language
//! library out of the IR and the domain, so this is the only place in the workspace
//! where one is named.

pub mod rust;

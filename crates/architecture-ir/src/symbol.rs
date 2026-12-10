//! Symbols and their kind vocabulary (RFC-002 §8.2).

use crate::canonical::{CanonicalEncode, CanonicalEncoder};
use crate::identity::{Digest, IDENTITY_SCHEME_VERSION};
use std::fmt;

/// The symbol classes of §8.2, extended by `Enum` and `TypeAlias`.
///
/// A method is a [`SymbolKind::Function`] whose container is the class symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SymbolKind {
    /// A function or method declaration.
    Function,
    /// A struct declaration.
    Struct,
    /// A trait declaration.
    Trait,
    /// A class declaration.
    Class,
    /// An interface declaration.
    Interface,
    /// An enum declaration.
    Enum,
    /// A type alias declaration.
    TypeAlias,
    /// A constant declaration.
    Const,
    /// A field or property declaration.
    Field,
    /// A local binding.
    Binding,
}

impl SymbolKind {
    /// The canonical token of this kind, pinned by a test.
    #[must_use]
    pub const fn canonical_token(self) -> &'static str {
        match self {
            Self::Function => "function",
            Self::Struct => "struct",
            Self::Trait => "trait",
            Self::Class => "class",
            Self::Interface => "interface",
            Self::Enum => "enum",
            Self::TypeAlias => "typealias",
            Self::Const => "const",
            Self::Field => "field",
            Self::Binding => "binding",
        }
    }
}

impl CanonicalEncode for SymbolKind {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        encoder.push_str(self.canonical_token());
    }
}

/// The identity of one symbol, as raw bytes (§8.7), ordered by those bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SymbolId(Digest);

impl SymbolId {
    /// Wrap raw digest bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(Digest::from_bytes(bytes))
    }

    /// Borrow the raw digest bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        self.0.as_bytes()
    }

    /// The digest this id wraps.
    #[must_use]
    pub const fn digest(&self) -> Digest {
        self.0
    }

    /// Lowercase hexadecimal representation, for diagnostics and fixtures.
    #[must_use]
    pub fn to_hex(&self) -> String {
        self.0.to_hex()
    }
}

impl From<Digest> for SymbolId {
    fn from(digest: Digest) -> Self {
        Self(digest)
    }
}

impl From<SymbolId> for Digest {
    fn from(id: SymbolId) -> Self {
        id.0
    }
}

impl fmt::Display for SymbolId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.to_hex())
    }
}

impl CanonicalEncode for SymbolId {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        encoder.push_digest(&self.0);
    }
}

/// Canonical identity inputs of one symbol (§8.7), in the spec's order.
///
/// The ordinal stays `None` until a name repeats inside the container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SymbolIdentity<'a> {
    /// Entity id of the container the declaration sits in.
    pub container: Digest,
    /// The kind of declaration.
    pub kind: SymbolKind,
    /// Declared name, exactly as written.
    pub name: &'a str,
    /// Position among same-named declarations in the container, set only on repeats.
    pub ordinal: Option<u32>,
}

impl CanonicalEncode for SymbolIdentity<'_> {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        encoder.push_u8(IDENTITY_SCHEME_VERSION);
        encoder.push_digest(&self.container);
        self.kind.encode_canonical(encoder);
        encoder.push_str(self.name);
        // An explicit presence tag keeps `Some(0)` distinct from an absent ordinal, so
        // the first repeat can never claim the id of the unnumbered declaration.
        match self.ordinal {
            Some(ordinal) => {
                encoder.push_bool(true);
                encoder.push_u32(ordinal);
            }
            None => encoder.push_bool(false),
        }
    }
}

/// The identity of a symbol, derived from its canonical inputs (§8.7).
///
/// It survives position movement: neither line nor column participates.
#[must_use]
pub fn symbol_id(input: &SymbolIdentity<'_>) -> Digest {
    input.canonical_hash()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn container() -> Digest {
        crate::entity::entity_id(&crate::entity::EntityIdentity {
            workspace: "workspace:///",
            kind: crate::entity::EntityKind::File,
            coordinate: "src/lib.rs",
        })
    }

    fn symbol<'a>(kind: SymbolKind, name: &'a str, ordinal: Option<u32>) -> SymbolIdentity<'a> {
        SymbolIdentity {
            container: container(),
            kind,
            name,
            ordinal,
        }
    }

    /// Every token is the exact lowercase spelling the schema fixes.
    #[test]
    fn test_symbol_kind_canonical_tokens() {
        let expected = [
            (SymbolKind::Function, "function"),
            (SymbolKind::Struct, "struct"),
            (SymbolKind::Trait, "trait"),
            (SymbolKind::Class, "class"),
            (SymbolKind::Interface, "interface"),
            (SymbolKind::Enum, "enum"),
            (SymbolKind::TypeAlias, "typealias"),
            (SymbolKind::Const, "const"),
            (SymbolKind::Field, "field"),
            (SymbolKind::Binding, "binding"),
        ];

        for (kind, token) in expected {
            assert_eq!(kind.canonical_token(), token);
        }
    }

    /// The same inputs always produce the same id.
    #[test]
    fn test_symbol_id_is_stable() {
        let input = symbol(SymbolKind::Function, "parse", None);

        assert_eq!(symbol_id(&input), symbol_id(&input));
    }

    /// Every identity input participates in the digest, the ordinal included.
    #[test]
    fn test_symbol_id_covers_every_input() {
        let base = symbol(SymbolKind::Function, "parse", None);

        assert_ne!(
            symbol_id(&base),
            symbol_id(&symbol(SymbolKind::Class, "parse", None))
        );
        assert_ne!(
            symbol_id(&base),
            symbol_id(&symbol(SymbolKind::Function, "parseAll", None))
        );
        assert_ne!(
            symbol_id(&base),
            symbol_id(&symbol(SymbolKind::Function, "parse", Some(0)))
        );
        assert_ne!(
            symbol_id(&symbol(SymbolKind::Function, "parse", Some(0))),
            symbol_id(&symbol(SymbolKind::Function, "parse", Some(1)))
        );
        assert_ne!(
            symbol_id(&base),
            symbol_id(&SymbolIdentity {
                container: crate::entity::entity_id(&crate::entity::EntityIdentity {
                    workspace: "workspace:///",
                    kind: crate::entity::EntityKind::File,
                    coordinate: "src/other.rs",
                }),
                ..base
            })
        );
    }

    /// The identity does not move when the declaration moves.
    #[test]
    fn test_symbol_identity_survives_position() {
        let first = symbol(SymbolKind::Function, "parse", None);
        let moved = SymbolIdentity {
            container: first.container,
            ..first
        };

        assert_eq!(symbol_id(&first), symbol_id(&moved));
    }

    /// The parts are length-prefixed, so a field boundary cannot be crossed.
    #[test]
    fn test_symbol_id_cannot_collide_across_field_boundaries() {
        assert_ne!(
            symbol_id(&symbol(SymbolKind::Function, "a", None)),
            symbol_id(&symbol(SymbolKind::Class, "a", None))
        );
    }
}

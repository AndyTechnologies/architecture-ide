//! Canonical byte encoding of IR documents (RFC-002 §11 IR-1, FR-IR-017).
//!
//! # Why the encoding lives here
//!
//! RFC-002 requires byte-for-byte comparison (FR-IR-017, FR-IR-008, NFR-IR-001) but
//! names **no format crate** for the IR: §7.2 budgets `serde`, `blake3`, `hex` and
//! `thiserror` and lists `ron` among the crates the IR must never depend on, §9
//! grants `serde` and states that the IR adds no external crate (D-IR-11), and the
//! one crate that could encode a document, `serde_json`, is granted to
//! `architecture-models` only. `serde` on its own is a serialization *framework*
//! with no format in it, so the format is defined in this crate: no dependency is
//! added, and the layout below is the specification the golden tests pin.
//!
//! # Framing
//!
//! Every element is self-delimiting, so the encoding of a sequence never depends on
//! how a reader counts its members:
//!
//! | Element | Bytes |
//! | --- | --- |
//! | `u8` / `bool` | 1 byte (`0` or `1` for `bool`) |
//! | `u32` | 4 bytes, big-endian |
//! | `i64` | 8 bytes, two's complement, big-endian |
//! | finite float | the 8 IEEE-754 bits, big-endian — never repaired, only accepted |
//! | string | 8-byte big-endian byte length, then the UTF-8 bytes |
//! | byte slice / digest | 8-byte length for a slice, then the bytes; a digest is fixed width, so 32 raw bytes |
//! | sequence / map | 8-byte big-endian element count, then the elements |
//!
//! # Ordering
//!
//! The encoder never sorts and never iterates an unordered container: it appends
//! what the caller walks. Every collection that reaches it — facts, attribute
//! entries and their nested maps — is a [`BTreeMap`], so the order is the key order
//! and two equal contents encode to identical bytes (§8.12 invariant 1).
//!
//! # What the hash is, and what it is not
//!
//! [`CanonicalEncode::canonical_hash`] is BLAKE3 over the encoded bytes: a content
//! digest of the document. It is **not** `IrDocumentId` (§8.7), whose inputs are
//! the version tuple rather than the bytes and which belongs to IR-3, and it is not
//! a derived identity under [`crate::identity::IDENTITY_SCHEME_VERSION`], whose
//! scheme covers fact and node identities and no document bytes.
//!
//! [`BTreeMap`]: std::collections::BTreeMap

use crate::attribute::FiniteFloat;
use crate::identity::Digest;

/// A growable buffer written in the canonical framing described in the module
/// documentation.
#[derive(Debug, Clone, Default)]
pub struct CanonicalEncoder {
    buffer: Vec<u8>,
}

impl CanonicalEncoder {
    /// An empty buffer.
    #[must_use]
    pub const fn new() -> Self {
        Self { buffer: Vec::new() }
    }

    /// The bytes written so far.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.buffer
    }

    /// Consume the encoder, yielding the bytes.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.buffer
    }

    /// Append one byte.
    pub fn push_u8(&mut self, value: u8) {
        self.buffer.push(value);
    }

    /// Append a boolean as `0` or `1`, so its encoding is fixed-width and total.
    pub fn push_bool(&mut self, value: bool) {
        self.buffer.push(u8::from(value));
    }

    /// Append a `u32` in big-endian order.
    pub fn push_u32(&mut self, value: u32) {
        self.buffer.extend_from_slice(&value.to_be_bytes());
    }

    /// Append an `i64` in big-endian order.
    pub fn push_i64(&mut self, value: i64) {
        self.buffer.extend_from_slice(&value.to_be_bytes());
    }

    /// Append a float's IEEE-754 bit pattern in big-endian order.
    ///
    /// The parameter is a [`FiniteFloat`], not an `f64`, so a non-finite value has
    /// no way to reach the encoding: it was rejected when the value was built
    /// (§8.12 invariant 2) and the encoder never has to check or repair one.
    pub fn push_finite_float(&mut self, value: FiniteFloat) {
        self.buffer
            .extend_from_slice(&value.get().to_bits().to_be_bytes());
    }

    /// Append an element or byte count.
    ///
    /// Lengths are 64-bit on purpose: a 32-bit prefix would silently truncate a
    /// value a caller cannot avoid producing, and a truncated prefix is a collision.
    pub fn push_len(&mut self, length: usize) {
        self.buffer
            .extend_from_slice(&(length as u64).to_be_bytes());
    }

    /// Append a length-prefixed UTF-8 string.
    pub fn push_str(&mut self, value: &str) {
        self.push_len(value.len());
        self.buffer.extend_from_slice(value.as_bytes());
    }

    /// Append a length-prefixed byte slice.
    pub fn push_bytes(&mut self, value: &[u8]) {
        self.push_len(value.len());
        self.buffer.extend_from_slice(value);
    }

    /// Append a digest as its 32 raw bytes.
    ///
    /// A digest is fixed width, so it needs no length prefix and no separator: two
    /// adjacent digests can never be confused for one.
    pub fn push_digest(&mut self, value: &Digest) {
        self.buffer.extend_from_slice(value.as_bytes());
    }
}

/// A type that defines its own canonical byte encoding.
///
/// The trait is deliberately infallible: every input is bounded by the type — fixed
/// widths, finite floats, closed enums — so encoding is total. A shape that cannot
/// be encoded has to be rejected where it is constructed, not where it is written.
pub trait CanonicalEncode {
    /// Append this value's canonical encoding to `encoder`.
    ///
    /// Implementations append fields in declaration order and iterate only ordered
    /// containers; they never sort, and never read the clock, an address or a
    /// thread identity.
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder);

    /// The canonical bytes of this value.
    fn canonical_bytes(&self) -> Vec<u8> {
        let mut encoder = CanonicalEncoder::new();
        self.encode_canonical(&mut encoder);
        encoder.into_bytes()
    }

    /// BLAKE3 over [`Self::canonical_bytes`], as a raw digest.
    ///
    /// See the module documentation for what this hash is — a content digest — and
    /// what it is not — `IrDocumentId`.
    fn canonical_hash(&self) -> Digest {
        Digest::from_bytes(*blake3::hash(&self.canonical_bytes()).as_bytes())
    }
}

impl CanonicalEncode for Digest {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        encoder.push_digest(self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The framing table in the module documentation is the specification, so it is
    /// pinned byte by byte rather than left to the readers of this module.
    #[test]
    fn framing_is_the_documented_one() {
        let mut encoder = CanonicalEncoder::new();
        encoder.push_u8(0x01);
        encoder.push_bool(true);
        encoder.push_bool(false);
        encoder.push_u32(0x0102_0304);
        encoder.push_i64(-2);
        encoder.push_len(1);
        encoder.push_str("a");
        encoder.push_bytes(&[0xaa]);
        encoder.push_digest(&Digest::from_bytes([0xbb; 32]));

        let mut expected = vec![0x01, 0x01, 0x00];
        expected.extend_from_slice(&[0x01, 0x02, 0x03, 0x04]);
        expected.extend_from_slice(&(-2_i64).to_be_bytes());
        expected.extend_from_slice(&1_u64.to_be_bytes());
        expected.extend_from_slice(&1_u64.to_be_bytes());
        expected.push(b'a');
        expected.extend_from_slice(&1_u64.to_be_bytes());
        expected.push(0xaa);
        expected.extend_from_slice(&[0xbb; 32]);

        assert_eq!(encoder.as_bytes(), expected.as_slice());
    }

    /// Two adjacent digests stay distinguishable, and the hash covers the bytes and
    /// nothing else: no scheme version, no clock, no address.
    #[test]
    fn framing_is_unambiguous_and_the_hash_covers_the_bytes() {
        assert_ne!(
            Digest::from_bytes([0x01; 32]).canonical_hash(),
            Digest::from_bytes([0x02; 32]).canonical_hash()
        );

        let mut encoder = CanonicalEncoder::new();
        encoder.push_digest(&Digest::from_bytes([0x01; 32]));
        assert_eq!(encoder.as_bytes().len(), 32);

        let mut two = CanonicalEncoder::new();
        two.push_digest(&Digest::from_bytes([0x01; 32]));
        two.push_digest(&Digest::from_bytes([0x02; 32]));
        assert_ne!(two.as_bytes(), encoder.as_bytes());
    }

    /// The length prefix counts bytes, not characters, so a multi-byte string and a
    /// byte slice of the same width stay separable.
    #[test]
    fn string_lengths_count_bytes() {
        let mut encoder = CanonicalEncoder::new();
        encoder.push_str("ñ");

        assert_eq!(encoder.as_bytes().len(), 8 + 2);
        assert_eq!(&encoder.as_bytes()[8..], "ñ".as_bytes());
    }
}

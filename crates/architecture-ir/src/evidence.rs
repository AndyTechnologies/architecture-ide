//! Evidence and provenance of a fact (RFC-002 §8.4, crate step IR-4).
//!
//! §8.1's third property makes a fact *attributed*: at least one evidence record with
//! a producer id and version. This module is that record, and it is the reason a fact
//! in a [`crate::fact::FactSet`] can answer "who asserts this, over which content, from
//! which rule".
//!
//! # What each field is for
//!
//! | Field | Rule |
//! | --- | --- |
//! | [`Producer`] | `id` and `version` are **required and non-empty**: an anonymous assertion is unattributable, and a cache cannot invalidate what it cannot version |
//! | [`EvidenceKind`] | the same four-way partition the domain already uses; consumers switch on it |
//! | [`EvidenceLocation`] | a workspace-relative path and a zero-based range, resolved against `content_hash` |
//! | `mode` | extracted, declared, inferred or derived (§8.1 property 6) |
//! | `content_hash` | the hash of the analysed bytes, so evidence points at content and not at a mutable file |
//! | [`RuleRef`] | required for a derived fact, absent for an extracted one — a derived fact without its rule is unexplainable (§8.4) |
//! | `inputs` | the fact ids a derivation read; empty otherwise |
//!
//! # Evidence is additive, never replaced
//!
//! Two frontends asserting the same relation produce **one** fact with two evidence
//! records (§8.4), which is why a fact holds a set: agreement and disagreement stay
//! visible instead of last-writer-wins. The set is ordered by content, so the bytes do
//! not depend on which producer ran first.
//!
//! `context: Option<String>` is deliberately **not** here: §8.4 says free text is for
//! display, and anything a consumer reasons about becomes a typed field or a namespaced
//! attribute.

use crate::canonical::{CanonicalEncode, CanonicalEncoder};
use crate::fact::{FactId, FactMode};
use crate::identity::Digest;
use std::collections::BTreeSet;

/// The evidence kinds of §8.4, kept verbatim from the domain's partition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EvidenceKind {
    /// Read from the syntax tree of a source file.
    Syntax,
    /// Read from a manifest.
    Manifest,
    /// Read from configuration.
    Configuration,
    /// Produced by semantic analysis.
    Semantic,
}

impl EvidenceKind {
    /// The canonical token of this kind, pinned by a test.
    #[must_use]
    pub const fn canonical_token(self) -> &'static str {
        match self {
            Self::Syntax => "syntax",
            Self::Manifest => "manifest",
            Self::Configuration => "configuration",
            Self::Semantic => "semantic",
        }
    }
}

impl CanonicalEncode for EvidenceKind {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        encoder.push_str(self.canonical_token());
    }
}

/// Rejected evidence construction.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EvidenceError {
    /// The producer id is empty.
    #[error("a producer id is required and cannot be empty")]
    EmptyProducerId,
    /// The producer version is empty.
    #[error("a producer version is required and cannot be empty")]
    EmptyProducerVersion,
    /// A derived fact arrived without the rule that produced it.
    #[error("a derived fact requires a rule id and version")]
    MissingRule,
    /// An extracted fact arrived with a rule.
    #[error("an extracted fact cannot carry a rule")]
    UnexpectedRule,
    /// A derived fact arrived without the inputs it read.
    #[error("a derived fact requires at least one input fact")]
    MissingInputs,
    /// The evidence location path is empty.
    #[error("an evidence location requires a workspace-relative path")]
    EmptyLocationPath,
    /// The evidence range is inverted.
    #[error("an evidence range ends before it starts")]
    InvertedRange,
    /// The rule id is empty.
    #[error("a rule id is required and cannot be empty")]
    EmptyRuleId,
    /// The rule version is empty.
    #[error("a rule version is required and cannot be empty")]
    EmptyRuleVersion,
}

/// The producer that asserted a fact: an id and a version, both required.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Producer {
    id: String,
    version: String,
}

impl Producer {
    /// Build a producer, rejecting an empty id or version (§8.4).
    pub fn new(id: impl Into<String>, version: impl Into<String>) -> Result<Self, EvidenceError> {
        let id = id.into();
        let version = version.into();
        if id.is_empty() {
            return Err(EvidenceError::EmptyProducerId);
        }
        if version.is_empty() {
            return Err(EvidenceError::EmptyProducerVersion);
        }
        Ok(Self { id, version })
    }

    /// The producer id, e.g. `ts-frontend`.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The producer version, bumped whenever its output changes (§8.6).
    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
    }
}

impl CanonicalEncode for Producer {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        encoder.push_str(&self.id);
        encoder.push_str(&self.version);
    }
}

/// The rule that produced a derived fact, with its version (§8.4, §8.5 rule 3).
///
/// A rule version is an identity input of a derived relation (§8.7), which is why it is
/// a typed record here instead of a string in a context field.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuleRef {
    id: String,
    version: String,
}

impl RuleRef {
    /// Build a rule reference, rejecting an empty id or version.
    pub fn new(id: impl Into<String>, version: impl Into<String>) -> Result<Self, EvidenceError> {
        let id = id.into();
        let version = version.into();
        if id.is_empty() {
            return Err(EvidenceError::EmptyRuleId);
        }
        if version.is_empty() {
            return Err(EvidenceError::EmptyRuleVersion);
        }
        Ok(Self { id, version })
    }

    /// The rule id.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The rule version.
    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
    }
}

impl CanonicalEncode for RuleRef {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        encoder.push_str(&self.id);
        encoder.push_str(&self.version);
    }
}

/// Where in the analysed content the evidence was found.
///
/// The path is workspace-relative and the range is zero-based, the two rules §8.4
/// states; `content_hash` on [`Evidence`] is what makes the range reproducible when the
/// file changes.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EvidenceLocation {
    path: String,
    start_line: u32,
    start_column: u32,
    end_line: u32,
    end_column: u32,
}

impl EvidenceLocation {
    /// Build a location over a workspace-relative path and a zero-based range.
    pub fn new(
        path: impl Into<String>,
        start_line: u32,
        start_column: u32,
        end_line: u32,
        end_column: u32,
    ) -> Result<Self, EvidenceError> {
        let path = path.into();
        if path.is_empty() {
            return Err(EvidenceError::EmptyLocationPath);
        }
        if (end_line, end_column) < (start_line, start_column) {
            return Err(EvidenceError::InvertedRange);
        }
        Ok(Self {
            path,
            start_line,
            start_column,
            end_line,
            end_column,
        })
    }

    /// The workspace-relative path.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Zero-based start line.
    #[must_use]
    pub const fn start_line(&self) -> u32 {
        self.start_line
    }

    /// Zero-based start column.
    #[must_use]
    pub const fn start_column(&self) -> u32 {
        self.start_column
    }

    /// Zero-based end line.
    #[must_use]
    pub const fn end_line(&self) -> u32 {
        self.end_line
    }

    /// Zero-based end column.
    #[must_use]
    pub const fn end_column(&self) -> u32 {
        self.end_column
    }
}

impl CanonicalEncode for EvidenceLocation {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        encoder.push_str(&self.path);
        encoder.push_u32(self.start_line);
        encoder.push_u32(self.start_column);
        encoder.push_u32(self.end_line);
        encoder.push_u32(self.end_column);
    }
}

/// One evidence record of a fact (§8.4).
///
/// Construct it with [`Evidence::new`]: the rule and input rules are enforced there, so
/// a record that exists is a record whose attribution is complete.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Evidence {
    kind: EvidenceKind,
    location: EvidenceLocation,
    producer: Producer,
    mode: FactMode,
    content_hash: Digest,
    rule: Option<RuleRef>,
    inputs: BTreeSet<FactId>,
}

impl Evidence {
    /// Build one evidence record, enforcing §8.4's attribution rules.
    ///
    /// A derived fact carries its rule and at least one input; an extracted fact
    /// carries neither. `Inferred` and `Declared` are not constrained here: §8.5 and
    /// IR-7 own what an inference must record, and IR-6 owns the declared path.
    pub fn new(
        kind: EvidenceKind,
        location: EvidenceLocation,
        producer: Producer,
        mode: FactMode,
        content_hash: Digest,
        rule: Option<RuleRef>,
        inputs: BTreeSet<FactId>,
    ) -> Result<Self, EvidenceError> {
        match mode {
            FactMode::Derived => {
                if rule.is_none() {
                    return Err(EvidenceError::MissingRule);
                }
                if inputs.is_empty() {
                    return Err(EvidenceError::MissingInputs);
                }
            }
            FactMode::Extracted => {
                if rule.is_some() {
                    return Err(EvidenceError::UnexpectedRule);
                }
            }
            FactMode::Declared | FactMode::Inferred => {}
        }

        Ok(Self {
            kind,
            location,
            producer,
            mode,
            content_hash,
            rule,
            inputs,
        })
    }

    /// The evidence kind.
    #[must_use]
    pub const fn kind(&self) -> EvidenceKind {
        self.kind
    }

    /// Where the evidence was found.
    #[must_use]
    pub const fn location(&self) -> &EvidenceLocation {
        &self.location
    }

    /// The producer that asserted it.
    #[must_use]
    pub const fn producer(&self) -> &Producer {
        &self.producer
    }

    /// The mode the producer recorded.
    #[must_use]
    pub const fn mode(&self) -> FactMode {
        self.mode
    }

    /// The hash of the analysed content.
    #[must_use]
    pub const fn content_hash(&self) -> Digest {
        self.content_hash
    }

    /// The rule, for a derived fact.
    #[must_use]
    pub const fn rule(&self) -> Option<&RuleRef> {
        self.rule.as_ref()
    }

    /// The fact ids a derivation read.
    #[must_use]
    pub const fn inputs(&self) -> &BTreeSet<FactId> {
        &self.inputs
    }
}

impl CanonicalEncode for Evidence {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        self.kind.encode_canonical(encoder);
        self.location.encode_canonical(encoder);
        self.producer.encode_canonical(encoder);
        self.mode.encode_canonical(encoder);
        encoder.push_digest(&self.content_hash);
        match &self.rule {
            Some(rule) => {
                encoder.push_bool(true);
                rule.encode_canonical(encoder);
            }
            None => encoder.push_bool(false),
        }
        encoder.push_len(self.inputs.len());
        for input in &self.inputs {
            input.encode_canonical(encoder);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn producer() -> Producer {
        Producer::new("ts-frontend", "1.0.0").expect("non-empty producer")
    }

    fn location() -> EvidenceLocation {
        EvidenceLocation::new("src/lib.rs", 0, 0, 1, 10).expect("valid location")
    }

    fn content_hash() -> Digest {
        Digest::from_bytes([0x22; 32])
    }

    fn extracted() -> Evidence {
        Evidence::new(
            EvidenceKind::Syntax,
            location(),
            producer(),
            FactMode::Extracted,
            content_hash(),
            None,
            BTreeSet::new(),
        )
        .expect("valid extracted evidence")
    }

    /// Every token is the exact lowercase spelling the schema fixes.
    #[test]
    fn test_evidence_kind_canonical_tokens() {
        let expected = [
            (EvidenceKind::Syntax, "syntax"),
            (EvidenceKind::Manifest, "manifest"),
            (EvidenceKind::Configuration, "configuration"),
            (EvidenceKind::Semantic, "semantic"),
        ];

        for (kind, token) in expected {
            assert_eq!(kind.canonical_token(), token);
        }
    }

    /// An anonymous producer is rejected in both directions, and a rejected producer
    /// leaves no value behind.
    #[test]
    fn test_producer_requires_id_and_version() {
        assert_eq!(
            Producer::new("", "1.0.0"),
            Err(EvidenceError::EmptyProducerId)
        );
        assert_eq!(
            Producer::new("ts-frontend", ""),
            Err(EvidenceError::EmptyProducerVersion)
        );
        assert_eq!(producer().id(), "ts-frontend");
        assert_eq!(producer().version(), "1.0.0");
    }

    /// A location requires a path and an ordered range.
    #[test]
    fn test_location_rejects_empty_path_and_inverted_range() {
        assert_eq!(
            EvidenceLocation::new("", 0, 0, 0, 0),
            Err(EvidenceError::EmptyLocationPath)
        );
        assert_eq!(
            EvidenceLocation::new("src/lib.rs", 5, 0, 4, 9),
            Err(EvidenceError::InvertedRange)
        );
        assert_eq!(location().start_line(), 0);
        assert_eq!(location().end_column(), 10);
    }

    /// §8.4: a derived fact without a rule, or without inputs, is rejected; an
    /// extracted fact cannot carry a rule.
    #[test]
    fn test_rule_and_inputs_follow_the_mode() {
        assert_eq!(
            Evidence::new(
                EvidenceKind::Syntax,
                location(),
                producer(),
                FactMode::Derived,
                content_hash(),
                None,
                BTreeSet::from([FactId::from_bytes([0x01; 32])]),
            ),
            Err(EvidenceError::MissingRule)
        );
        assert_eq!(
            Evidence::new(
                EvidenceKind::Syntax,
                location(),
                producer(),
                FactMode::Derived,
                content_hash(),
                Some(RuleRef::new("transitive-closure", "1").expect("rule")),
                BTreeSet::new(),
            ),
            Err(EvidenceError::MissingInputs)
        );
        assert_eq!(
            Evidence::new(
                EvidenceKind::Syntax,
                location(),
                producer(),
                FactMode::Extracted,
                content_hash(),
                Some(RuleRef::new("transitive-closure", "1").expect("rule")),
                BTreeSet::new(),
            ),
            Err(EvidenceError::UnexpectedRule)
        );
    }

    /// A derived record carries its rule and inputs through to the encoding.
    #[test]
    fn test_derived_evidence_encodes_rule_and_inputs() {
        let derived = Evidence::new(
            EvidenceKind::Semantic,
            location(),
            producer(),
            FactMode::Derived,
            content_hash(),
            Some(RuleRef::new("transitive-closure", "1").expect("rule")),
            BTreeSet::from([FactId::from_bytes([0x03; 32])]),
        )
        .expect("valid derived evidence");

        assert_eq!(derived.rule().expect("rule").id(), "transitive-closure");
        assert_eq!(derived.inputs().len(), 1);
        assert_ne!(
            derived.canonical_bytes(),
            extracted().canonical_bytes(),
            "two different records cannot encode alike"
        );
    }

    /// Evidence is additive: a second record is a second entry, and the set orders by
    /// content so the encoding does not depend on which producer ran first.
    #[test]
    fn test_evidence_is_additive_and_order_independent() {
        let syntax = extracted();
        let manifest = Evidence::new(
            EvidenceKind::Manifest,
            location(),
            Producer::new("manifest-reader", "2").expect("producer"),
            FactMode::Declared,
            content_hash(),
            None,
            BTreeSet::new(),
        )
        .expect("valid manifest evidence");

        let forward = BTreeSet::from([syntax.clone(), manifest.clone()]);
        let backward = BTreeSet::from([manifest, syntax]);

        assert_eq!(forward.len(), 2);
        assert_eq!(forward, backward);
    }
}

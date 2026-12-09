//! `IndexingService` request validation and message conversion.
//!
//! One direction only, as in [`crate::conversion::workspace`]: a request is validated
//! at the transport level and turned into what `architecture-application` names, and
//! the application's answer is turned into a generated message. The service
//! implementations contain no field mapping of their own.
//!
//! # The event envelope is projected, never invented
//!
//! `architecture-application::session_event` is the only session event model in the
//! workspace: it owns the sequence, the instant and the payload
//! (`docs/rfc/f0.2/STREAMING-PROTOCOL.md` §2). [`event_to_proto`] copies the
//! envelope's `sequence` into every proto payload's own `sequence` field, so the
//! number on the wire and the number the bus assigned cannot disagree, and the oneof
//! member is chosen by the payload variant — never synthesised, never defaulted.
//!
//! # What the wire does not carry
//!
//! `proto.architecture.v1.Warning` is the projection of the warning the frontend
//! consumes: the domain's `source_location`, `evidence` and `context` have no field
//! in the contract and are therefore not converted. `IndexingStatus`'s four stages
//! with no production code path (`Parsing`, `Extracting`, `Resolving`,
//! `BuildingGraph`) have no wire member either — the F5 gate is "either implemented
//! or absent" (RFC-002 G-07) — so [`status_to_proto`] maps them to
//! `INDEXING_STATUS_UNSPECIFIED`, which no reachable state can produce.

use architecture_application::session_event::{
    SessionDelta, SessionEvent, SessionEventPayload, SessionSnapshot, SessionTerminal, WarningBatch,
};
use architecture_domain::metadata::{FiniteFloat, MetadataMap, MetadataValue};
use architecture_domain::{
    AnalysisWarning, IndexingConfig, IndexingProgress, IndexingSession, IndexingStatus, SessionId,
    Severity, SnapshotId, WarningCode,
};
use tonic::Status;

use crate::conversion::{optional_timestamp_to_proto, timestamp_to_proto};
use crate::error_mapping;
use crate::generated::{
    IndexingConfiguration as ProtoConfiguration, IndexingEvent as ProtoEvent,
    IndexingProgress as ProtoProgress, IndexingSession as ProtoSession,
    IndexingStatus as ProtoStatus, MetadataEntry, MetadataList, MetadataMap as ProtoMetadataMap,
    MetadataValue as ProtoMetadataValue, SessionDelta as ProtoDelta,
    SessionSnapshot as ProtoSnapshot, SessionTerminal as ProtoTerminal, Severity as ProtoSeverity,
    Warning as ProtoWarning, WarningBatch as ProtoBatch, WarningCode as ProtoWarningCode,
    indexing_event, metadata_value,
};

/// Validate a session identifier carried by a request.
///
/// An empty identifier names nothing, which is a malformed request; an identifier
/// that is well formed but unknown is the application's `None` and becomes
/// `NOT_FOUND`. Keeping the two apart is why this is validation and not a lookup.
pub fn session_id(identifier: &str) -> Result<SessionId, Status> {
    if identifier.trim().is_empty() || identifier.contains('\0') {
        return Err(error_mapping::invalid_argument("session_id"));
    }
    Ok(SessionId::from_string(identifier.to_string()))
}

/// Turn a request's configuration into the domain's, or the defaults when absent.
///
/// The one field that can fail is `language_config`: the domain's floats are finite
/// by construction (`FiniteFloat`), so a `NaN` or an infinity a client sends cannot
/// be represented and is refused rather than silently replaced.
pub fn indexing_config(config: Option<ProtoConfiguration>) -> Result<IndexingConfig, Status> {
    let Some(config) = config else {
        return Ok(IndexingConfig::default());
    };
    Ok(IndexingConfig {
        max_file_size: usize::try_from(config.max_file_size).unwrap_or(usize::MAX),
        follow_symlinks: config.follow_symlinks,
        incremental_parsing: config.incremental_parsing,
        worker_threads: usize::try_from(config.worker_threads).unwrap_or(usize::MAX),
        custom_ignore_patterns: config.custom_ignore_patterns,
        language_config: metadata_map_from_proto(config.language_config.as_ref())?,
    })
}

/// Present a session's configuration.
pub fn config_to_proto(config: &IndexingConfig) -> ProtoConfiguration {
    ProtoConfiguration {
        max_file_size: config.max_file_size as u64,
        follow_symlinks: config.follow_symlinks,
        incremental_parsing: config.incremental_parsing,
        worker_threads: config.worker_threads as u64,
        custom_ignore_patterns: config.custom_ignore_patterns.clone(),
        language_config: Some(metadata_map_to_proto(&config.language_config)),
    }
}

/// Present progress field by field, including the explicit-presence estimate.
///
/// `eta_millis` is `optional` in the contract because the domain holds
/// `Option<Duration>` and `0` is a legitimate estimate: "unknown" and "zero
/// milliseconds" stay distinguishable.
pub fn progress_to_proto(progress: &IndexingProgress) -> ProtoProgress {
    ProtoProgress {
        status: status_to_proto(progress.status),
        total_files: progress.total_files as u64,
        processed_files: progress.processed_files as u64,
        current_file: progress.current_file.clone(),
        message: progress.message.clone(),
        eta_millis: progress
            .eta
            .map(|eta| u64::try_from(eta.as_millis()).unwrap_or(u64::MAX)),
        warning_count: progress.warning_count as u64,
        error_count: progress.error_count as u64,
    }
}

/// Present one session.
pub fn session_to_proto(session: &IndexingSession) -> ProtoSession {
    ProtoSession {
        id: session.id.0.clone(),
        workspace_id: session.workspace_id.0.clone(),
        config: Some(config_to_proto(&session.config)),
        progress: Some(progress_to_proto(&session.progress)),
        warnings: session.warnings.iter().map(warning_to_proto).collect(),
        started_at: Some(timestamp_to_proto(session.started_at)),
        completed_at: optional_timestamp_to_proto(session.completed_at),
        snapshot_id: session.snapshot_id.map(snapshot_id_to_proto),
    }
}

/// Present a listing, preserving the application's order.
pub fn sessions_to_proto(sessions: &[IndexingSession]) -> Vec<ProtoSession> {
    sessions.iter().map(session_to_proto).collect()
}

/// Present one analysis warning.
///
/// The identity travels verbatim: it is content derived, so a client uses it to
/// remove a warning it already applied and never has to re-derive it.
pub fn warning_to_proto(warning: &AnalysisWarning) -> ProtoWarning {
    ProtoWarning {
        id: warning.id.0.clone(),
        code: warning_code_to_proto(warning.code) as i32,
        subject: warning.subject.clone(),
        message: warning.message.clone(),
        severity: severity_to_proto(warning.severity) as i32,
        workspace_id: warning.workspace_id.0.clone(),
        project_id: warning.project_id.as_ref().map(|id| id.0.clone()),
        file_path: warning.file_path.clone(),
        adapter_id: warning.adapter_id.clone(),
    }
}

/// Project one sequenced event onto the wire envelope.
///
/// The sequence and the instant come from the envelope, and each payload fills its
/// own message; the oneof member is the payload's variant. Nothing here reads a
/// clock, assigns a position or reorders anything.
pub fn event_to_proto(event: &SessionEvent) -> ProtoEvent {
    let sequence = event.sequence;
    let payload = match &event.payload {
        SessionEventPayload::Snapshot(snapshot) => {
            indexing_event::Payload::Snapshot(snapshot_to_proto(sequence, snapshot))
        }
        SessionEventPayload::Delta(delta) => {
            indexing_event::Payload::Delta(delta_to_proto(sequence, delta))
        }
        SessionEventPayload::Warnings(batch) => {
            indexing_event::Payload::Warnings(warnings_to_proto(sequence, batch))
        }
        SessionEventPayload::Terminal(terminal) => {
            indexing_event::Payload::Terminal(terminal_to_proto(sequence, terminal))
        }
    };
    ProtoEvent {
        sequence,
        emitted_at: Some(timestamp_to_proto(event.emitted_at)),
        payload: Some(payload),
    }
}

/// Map the domain status onto the wire enum.
///
/// The four stages the wire deliberately does not carry map to the zero value. That
/// is not a lossy shortcut: no production code path and no test constructs them
/// (`proto/architecture/v1/indexing.proto`, `IndexingStatus`), so the mapping cannot
/// be reached, and the wire enum gains a member only when a stage becomes reachable.
pub fn status_to_proto(status: IndexingStatus) -> i32 {
    let mapped = match status {
        IndexingStatus::Pending => ProtoStatus::Pending,
        IndexingStatus::Discovering => ProtoStatus::Discovering,
        IndexingStatus::Hashing => ProtoStatus::Hashing,
        IndexingStatus::Verifying => ProtoStatus::Verifying,
        IndexingStatus::Completed => ProtoStatus::Completed,
        IndexingStatus::Cancelled => ProtoStatus::Cancelled,
        IndexingStatus::Failed => ProtoStatus::Failed,
        IndexingStatus::Parsing
        | IndexingStatus::Extracting
        | IndexingStatus::Resolving
        | IndexingStatus::BuildingGraph => ProtoStatus::Unspecified,
    };
    mapped as i32
}

fn snapshot_to_proto(sequence: u64, snapshot: &SessionSnapshot) -> ProtoSnapshot {
    ProtoSnapshot {
        session_id: snapshot.session_id.0.clone(),
        sequence,
        status: status_to_proto(snapshot.status),
        progress: Some(progress_to_proto(&snapshot.progress)),
        warnings: snapshot.warnings.iter().map(warning_to_proto).collect(),
        snapshot_id: snapshot.snapshot_id.map(snapshot_id_to_proto),
        terminal: snapshot.terminal,
    }
}

fn delta_to_proto(sequence: u64, delta: &SessionDelta) -> ProtoDelta {
    ProtoDelta {
        sequence,
        status: delta.status.map(status_to_proto),
        progress: Some(progress_to_proto(&delta.progress)),
        snapshot_id: delta.snapshot_id.map(snapshot_id_to_proto),
    }
}

fn warnings_to_proto(sequence: u64, batch: &WarningBatch) -> ProtoBatch {
    ProtoBatch {
        sequence,
        added: batch.added.iter().map(warning_to_proto).collect(),
        removed: batch.removed.iter().map(|id| id.0.clone()).collect(),
    }
}

fn terminal_to_proto(sequence: u64, terminal: &SessionTerminal) -> ProtoTerminal {
    ProtoTerminal {
        sequence,
        status: status_to_proto(terminal.status),
        snapshot_id: terminal.snapshot_id.map(snapshot_id_to_proto),
    }
}

/// The published snapshot's wire form: the lowercase hex identity the consumer-facing
/// DTOs carry (`IndexingSessionDTO`), not a decimal array. That DTO lives in
/// `architecture-models`, which the host serves and this crate does not depend on:
/// the wire shape is shared, the crate is not.
fn snapshot_id_to_proto(snapshot_id: SnapshotId) -> String {
    snapshot_id.hex()
}

fn severity_to_proto(severity: Severity) -> ProtoSeverity {
    match severity {
        Severity::Info => ProtoSeverity::Info,
        Severity::Warning => ProtoSeverity::Warning,
        Severity::Error => ProtoSeverity::Error,
    }
}

fn warning_code_to_proto(code: WarningCode) -> ProtoWarningCode {
    match code {
        WarningCode::UnresolvedImport => ProtoWarningCode::UnresolvedImport,
        WarningCode::AmbiguousImport => ProtoWarningCode::AmbiguousImport,
        WarningCode::UnsupportedImportSyntax => ProtoWarningCode::UnsupportedImportSyntax,
        WarningCode::ManifestConflict => ProtoWarningCode::ManifestConflict,
        WarningCode::MissingManifest => ProtoWarningCode::MissingManifest,
        WarningCode::MalformedManifest => ProtoWarningCode::MalformedManifest,
        WarningCode::SnapshotInvalidated => ProtoWarningCode::SnapshotInvalidated,
        WarningCode::SnapshotConsistencyFailure => ProtoWarningCode::SnapshotConsistencyFailure,
        WarningCode::FileTooLarge => ProtoWarningCode::FileTooLarge,
        WarningCode::FileUnreadable => ProtoWarningCode::FileUnreadable,
        WarningCode::BinaryFileSkipped => ProtoWarningCode::BinaryFileSkipped,
        WarningCode::SymlinkNotFollowed => ProtoWarningCode::SymlinkNotFollowed,
        WarningCode::ExcludedByIgnoreRule => ProtoWarningCode::ExcludedByIgnoreRule,
        WarningCode::MalformedSource => ProtoWarningCode::MalformedSource,
        WarningCode::ParserError => ProtoWarningCode::ParserError,
        WarningCode::UnsupportedLanguageFeature => ProtoWarningCode::UnsupportedLanguageFeature,
        WarningCode::InternalError => ProtoWarningCode::InternalError,
        WarningCode::NotSupported => ProtoWarningCode::NotSupported,
    }
}

fn metadata_map_to_proto(map: &MetadataMap) -> ProtoMetadataMap {
    ProtoMetadataMap {
        entries: map
            .iter()
            .map(|(key, value)| MetadataEntry {
                key: key.clone(),
                value: Some(metadata_value_to_proto(value)),
            })
            .collect(),
    }
}

fn metadata_value_to_proto(value: &MetadataValue) -> ProtoMetadataValue {
    let kind = match value {
        MetadataValue::Null => {
            metadata_value::Kind::NullValue(prost_types::NullValue::NullValue as i32)
        }
        MetadataValue::Bool(inner) => metadata_value::Kind::BoolValue(*inner),
        MetadataValue::Int(inner) => metadata_value::Kind::IntValue(*inner),
        MetadataValue::Float(inner) => metadata_value::Kind::FloatValue(inner.get()),
        MetadataValue::Str(inner) => metadata_value::Kind::StringValue(inner.clone()),
        MetadataValue::List(items) => metadata_value::Kind::ListValue(MetadataList {
            values: items.iter().map(metadata_value_to_proto).collect(),
        }),
        MetadataValue::Nested(inner) => {
            metadata_value::Kind::MapValue(metadata_map_to_proto(inner))
        }
    };
    ProtoMetadataValue { kind: Some(kind) }
}

/// Read a request's metadata back into the domain's ordered, typed map.
fn metadata_map_from_proto(map: Option<&ProtoMetadataMap>) -> Result<MetadataMap, Status> {
    let Some(map) = map else {
        return Ok(MetadataMap::new());
    };
    let mut converted = MetadataMap::new();
    for entry in &map.entries {
        let value = match entry.value.as_ref() {
            Some(value) => metadata_value_from_proto(value)?,
            // An entry with no value says nothing; the domain's explicit absence is
            // `Null`, which keeps the key and the fact that it was sent.
            None => MetadataValue::Null,
        };
        converted.insert(entry.key.clone(), value);
    }
    Ok(converted)
}

fn metadata_value_from_proto(value: &ProtoMetadataValue) -> Result<MetadataValue, Status> {
    let Some(kind) = value.kind.as_ref() else {
        return Ok(MetadataValue::Null);
    };
    let converted = match kind {
        metadata_value::Kind::NullValue(_) => MetadataValue::Null,
        metadata_value::Kind::BoolValue(inner) => MetadataValue::Bool(*inner),
        metadata_value::Kind::IntValue(inner) => MetadataValue::Int(*inner),
        metadata_value::Kind::FloatValue(inner) => MetadataValue::Float(
            FiniteFloat::new(*inner)
                .map_err(|_| error_mapping::invalid_argument("language_config"))?,
        ),
        metadata_value::Kind::StringValue(inner) => MetadataValue::Str(inner.clone()),
        metadata_value::Kind::ListValue(inner) => MetadataValue::List(
            inner
                .values
                .iter()
                .map(metadata_value_from_proto)
                .collect::<Result<Vec<_>, Status>>()?,
        ),
        metadata_value::Kind::MapValue(inner) => {
            MetadataValue::Nested(metadata_map_from_proto(Some(inner))?)
        }
    };
    Ok(converted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use architecture_domain::{ProjectId, WarningId, WorkspaceId};
    use std::time::Duration;

    fn session() -> IndexingSession {
        let mut session = IndexingSession::new(
            SessionId::from_string("sess-1".to_string()),
            WorkspaceId::new("/fake/alpha".to_string()),
            IndexingConfig {
                max_file_size: 4096,
                follow_symlinks: true,
                incremental_parsing: true,
                worker_threads: 3,
                custom_ignore_patterns: vec!["/dist".to_string()],
                language_config: {
                    let mut map = MetadataMap::new();
                    map.insert("rust", "2024");
                    map
                },
            },
            architecture_domain::Timestamp::from_millis(1_700_000_000_123),
        );
        session.progress = IndexingProgress {
            status: IndexingStatus::Completed,
            total_files: 7,
            processed_files: 7,
            current_file: Some("src/main.rs".to_string()),
            message: Some("done".to_string()),
            eta: Some(Duration::from_millis(0)),
            warning_count: 1,
            error_count: 2,
        };
        session.completed_at = Some(architecture_domain::Timestamp::from_millis(
            1_700_000_001_999,
        ));
        session.snapshot_id = Some(SnapshotId::from_bytes([0x5a; 32]));
        session.warnings.extend(vec![warning()]);
        session
    }

    fn warning() -> AnalysisWarning {
        AnalysisWarning::new(
            WarningId("warn-1".to_string()),
            WarningCode::FileTooLarge,
            Severity::Warning,
            WorkspaceId::new("/fake/alpha".to_string()),
            "src/huge.rs".to_string(),
            "file exceeds the configured size limit".to_string(),
        )
        .with_project(ProjectId::from_manifest_path(
            &WorkspaceId::new("/fake/alpha".to_string()),
            "Cargo.toml",
        ))
        .with_file_path("src/huge.rs".to_string())
        .with_adapter("rust".to_string())
    }

    /// Every field of the application's session reaches the wire, including the
    /// absent-vs-zero distinctions the contract makes explicit.
    #[test]
    fn every_field_of_a_session_is_presented() {
        let domain = session();
        let proto = session_to_proto(&domain);

        assert_eq!(proto.id, "sess-1");
        assert_eq!(proto.workspace_id, "/fake/alpha");
        assert_eq!(
            proto.started_at,
            Some(prost_types::Timestamp {
                seconds: 1_700_000_000,
                nanos: 123_000_000,
            })
        );
        assert_eq!(
            proto.completed_at,
            Some(prost_types::Timestamp {
                seconds: 1_700_000_001,
                nanos: 999_000_000,
            })
        );
        assert_eq!(proto.snapshot_id.as_deref(), Some("5a".repeat(32).as_str()));

        let config = proto
            .config
            .expect("the session presents its configuration");
        assert_eq!(config.max_file_size, 4096);
        assert!(config.follow_symlinks);
        assert!(config.incremental_parsing);
        assert_eq!(config.worker_threads, 3);
        assert_eq!(config.custom_ignore_patterns, vec!["/dist"]);
        assert_eq!(
            config
                .language_config
                .expect("the language metadata is presented")
                .entries,
            vec![MetadataEntry {
                key: "rust".to_string(),
                value: Some(ProtoMetadataValue {
                    kind: Some(metadata_value::Kind::StringValue("2024".to_string())),
                }),
            }]
        );

        let progress = proto.progress.expect("the session presents its progress");
        assert_eq!(progress.status, ProtoStatus::Completed as i32);
        assert_eq!(progress.total_files, 7);
        assert_eq!(progress.processed_files, 7);
        assert_eq!(progress.current_file.as_deref(), Some("src/main.rs"));
        assert_eq!(progress.message.as_deref(), Some("done"));
        assert_eq!(
            progress.eta_millis,
            Some(0),
            "an explicit zero estimate is not the same fact as an absent one"
        );
        assert_eq!(progress.warning_count, 1);
        assert_eq!(progress.error_count, 2);

        assert_eq!(proto.warnings.len(), 1);
        let warning = &proto.warnings[0];
        assert_eq!(warning.id, "warn-1");
        assert_eq!(warning.code, ProtoWarningCode::FileTooLarge as i32);
        assert_eq!(warning.severity, ProtoSeverity::Warning as i32);
        assert_eq!(warning.workspace_id, "/fake/alpha");
        assert_eq!(
            warning.project_id,
            Some(
                ProjectId::from_manifest_path(
                    &WorkspaceId::new("/fake/alpha".to_string()),
                    "Cargo.toml"
                )
                .0
            )
        );
        assert_eq!(warning.file_path.as_deref(), Some("src/huge.rs"));
        assert_eq!(warning.adapter_id.as_deref(), Some("rust"));
        assert_eq!(warning.subject, "src/huge.rs");
    }

    /// The envelope's sequence is copied into every payload and the oneof member is
    /// the payload's own variant: no payload invents a position and none is defaulted.
    #[test]
    fn the_envelope_copies_its_sequence_into_every_payload() {
        let session = session();
        let snapshot = SessionSnapshot::capture(&session);
        let cases = [
            SessionEventPayload::Snapshot(snapshot.clone()),
            SessionEventPayload::Delta(SessionDelta {
                status: Some(IndexingStatus::Hashing),
                progress: session.progress.clone(),
                snapshot_id: session.snapshot_id,
            }),
            SessionEventPayload::Warnings(WarningBatch {
                added: vec![warning()],
                removed: vec![WarningId("warn-old".to_string())],
            }),
            SessionEventPayload::Terminal(SessionTerminal::of(&session)),
        ];

        for (offset, payload) in cases.into_iter().enumerate() {
            let sequence = 7 + offset as u64;
            let event = SessionEvent::new(
                sequence,
                architecture_domain::Timestamp::from_millis(1_700_000_000_000),
                payload,
            );
            let proto = event_to_proto(&event);

            assert_eq!(proto.sequence, sequence);
            assert_eq!(
                proto.emitted_at,
                Some(prost_types::Timestamp {
                    seconds: 1_700_000_000,
                    nanos: 0,
                })
            );
            let payload_sequence = match proto.payload.expect("exactly one payload") {
                indexing_event::Payload::Snapshot(inner) => {
                    assert_eq!(inner.session_id, "sess-1");
                    assert!(inner.terminal);
                    assert_eq!(inner.snapshot_id.as_deref(), Some("5a".repeat(32).as_str()));
                    inner.sequence
                }
                indexing_event::Payload::Delta(inner) => {
                    assert_eq!(inner.status, Some(ProtoStatus::Hashing as i32));
                    assert_eq!(
                        inner
                            .progress
                            .expect("a delta carries progress")
                            .total_files,
                        7
                    );
                    inner.sequence
                }
                indexing_event::Payload::Warnings(inner) => {
                    assert_eq!(inner.added.len(), 1);
                    assert_eq!(inner.added[0].id, "warn-1");
                    assert_eq!(inner.removed, vec!["warn-old"]);
                    inner.sequence
                }
                indexing_event::Payload::Terminal(inner) => {
                    assert_eq!(inner.status, ProtoStatus::Completed as i32);
                    inner.sequence
                }
            };
            assert_eq!(
                payload_sequence, sequence,
                "a payload never carries a position of its own"
            );
        }
    }

    /// The seven statuses the pipeline reaches map one to one; the four the contract
    /// deliberately omits never appear as a wire value.
    #[test]
    fn the_reachable_statuses_map_one_to_one() {
        let reachable = [
            (IndexingStatus::Pending, ProtoStatus::Pending),
            (IndexingStatus::Discovering, ProtoStatus::Discovering),
            (IndexingStatus::Hashing, ProtoStatus::Hashing),
            (IndexingStatus::Verifying, ProtoStatus::Verifying),
            (IndexingStatus::Completed, ProtoStatus::Completed),
            (IndexingStatus::Cancelled, ProtoStatus::Cancelled),
            (IndexingStatus::Failed, ProtoStatus::Failed),
        ];
        for (domain, wire) in reachable {
            assert_eq!(status_to_proto(domain), wire as i32);
            assert_ne!(status_to_proto(domain), ProtoStatus::Unspecified as i32);
        }

        for unreachable in [
            IndexingStatus::Parsing,
            IndexingStatus::Extracting,
            IndexingStatus::Resolving,
            IndexingStatus::BuildingGraph,
        ] {
            assert_eq!(
                status_to_proto(unreachable),
                ProtoStatus::Unspecified as i32,
                "a stage the contract omits has no wire member to be mapped onto"
            );
        }
    }

    /// The ordered, typed metadata model survives a round trip through the entries,
    /// including nesting and the explicit absence.
    #[test]
    fn the_ordered_metadata_round_trips_through_the_entries() {
        let mut nested = MetadataMap::new();
        nested.insert("depth", 2_i64);
        let mut config = IndexingConfig::default();
        config.language_config.insert("bool", true);
        config.language_config.insert("int", -7_i64);
        config
            .language_config
            .insert("float", FiniteFloat::new(0.5).unwrap());
        config.language_config.insert("str", "text");
        config.language_config.insert("null", MetadataValue::Null);
        config.language_config.insert(
            "list",
            vec![MetadataValue::Int(1), MetadataValue::Str("two".to_string())],
        );
        config.language_config.insert("nested", nested.clone());

        let presented = config_to_proto(&config);
        let keys: Vec<&str> = presented
            .language_config
            .as_ref()
            .expect("the map is presented")
            .entries
            .iter()
            .map(|entry| entry.key.as_str())
            .collect();
        assert_eq!(
            keys,
            vec!["bool", "float", "int", "list", "nested", "null", "str"],
            "the entries keep the domain map's key order"
        );

        let recovered = indexing_config(Some(presented)).expect("the configuration is accepted");
        assert_eq!(recovered, config);
    }

    /// A client cannot smuggle a value the domain refuses: a non-finite float is a
    /// malformed request, not a silent default.
    #[test]
    fn a_non_finite_metadata_float_is_refused() {
        let request = ProtoConfiguration {
            language_config: Some(ProtoMetadataMap {
                entries: vec![MetadataEntry {
                    key: "ratio".to_string(),
                    value: Some(ProtoMetadataValue {
                        kind: Some(metadata_value::Kind::FloatValue(f64::NAN)),
                    }),
                }],
            }),
            ..ProtoConfiguration::default()
        };
        let status = indexing_config(Some(request)).expect_err("NaN is refused");
        assert_eq!(status.code(), tonic::Code::InvalidArgument);
    }

    /// An absent configuration means the defaults, and a present one is taken as
    /// given rather than merged with them.
    #[test]
    fn an_absent_configuration_is_the_defaults() {
        assert_eq!(indexing_config(None).unwrap(), IndexingConfig::default());

        let given = indexing_config(Some(ProtoConfiguration {
            max_file_size: 1,
            follow_symlinks: true,
            incremental_parsing: true,
            worker_threads: 2,
            custom_ignore_patterns: vec!["*.tmp".to_string()],
            language_config: None,
        }))
        .unwrap();
        assert_eq!(given.max_file_size, 1);
        assert!(given.follow_symlinks);
        assert!(given.incremental_parsing);
        assert_eq!(given.worker_threads, 2);
        assert_eq!(given.custom_ignore_patterns, vec!["*.tmp"]);
        assert!(given.language_config.is_empty());
    }

    /// The transport-level validator rejects only what is not an identifier at all.
    #[test]
    fn request_validation_rejects_a_blank_or_nul_session_id() {
        assert_eq!(
            session_id("sess-1")
                .expect("a real identifier is accepted")
                .0,
            "sess-1"
        );
        for rejected in ["", "   ", "sess\0-1"] {
            let status = session_id(rejected).expect_err("the request is rejected");
            assert_eq!(status.code(), tonic::Code::InvalidArgument);
        }
    }
}

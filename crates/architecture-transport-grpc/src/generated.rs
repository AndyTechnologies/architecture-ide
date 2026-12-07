//! The Rust generated from `proto/architecture/v1/`.
//!
//! `build.rs` compiles `common.proto`, `workspace.proto`, `config.proto` and
//! `indexing.proto` with `tonic-prost-build` and writes one module into `OUT_DIR`,
//! named after the single package they share: `architecture.v1.rs`. This file
//! includes that module, so its items are members of
//! [`architecture_transport_grpc::generated`] directly — messages such as
//! [`Workspace`] and [`IndexingEvent`], and service stubs such as
//! [`workspace_service_server::WorkspaceService`]. F6 implements the services
//! against them.
//!
//! Nothing here is edited by hand: the contract is the `.proto` files
//! (`proto/README.md`), so a generated change always arrives with a contract change.
//! Hand-editing generated code would pass a local build and disappear on the next
//! clean one.

include!(concat!(env!("OUT_DIR"), "/architecture.v1.rs"));

#[cfg(test)]
mod tests {
    use super::*;
    use prost::Message;

    /// One generated message survives a round trip through the protobuf wire format
    /// and keeps every field it was given, including the explicit-presence ones.
    ///
    /// This is the property the whole slice rests on: the `.proto` files are the
    /// source of truth, so what a client encodes is what a server decodes, with no
    /// hand-written conversion in between.
    #[test]
    fn a_generated_message_round_trips_through_the_wire_format() {
        let session = IndexingSession {
            id: "session-1".to_string(),
            workspace_id: "workspace-1".to_string(),
            config: Some(IndexingConfiguration {
                max_file_size: 1024,
                follow_symlinks: true,
                incremental_parsing: false,
                worker_threads: 4,
                custom_ignore_patterns: vec!["target".to_string()],
                language_config: Some(MetadataMap {
                    entries: vec![MetadataEntry {
                        key: "rust".to_string(),
                        value: Some(MetadataValue {
                            kind: Some(metadata_value::Kind::StringValue("2024".to_string())),
                        }),
                    }],
                }),
            }),
            progress: Some(IndexingProgress {
                status: IndexingStatus::Hashing as i32,
                total_files: 10,
                processed_files: 3,
                current_file: Some("src/main.rs".to_string()),
                message: None,
                eta_millis: Some(0),
                warning_count: 1,
                error_count: 0,
            }),
            warnings: vec![Warning {
                id: "warning-1".to_string(),
                code: WarningCode::UnresolvedImport as i32,
                subject: "subject".to_string(),
                message: "message".to_string(),
                severity: Severity::Warning as i32,
                workspace_id: "workspace-1".to_string(),
                project_id: None,
                file_path: Some("src/main.rs".to_string()),
                adapter_id: None,
            }],
            started_at: Some(prost_types::Timestamp {
                seconds: 1_700_000_000,
                nanos: 0,
            }),
            completed_at: None,
            snapshot_id: None,
        };

        let encoded = session.encode_to_vec();
        let decoded =
            IndexingSession::decode(encoded.as_slice()).expect("a generated message decodes");

        assert_eq!(decoded, session);
        // `None` (absent) stays distinguishable from a zero value on the wire.
        assert_eq!(decoded.completed_at, None);
        assert_eq!(
            decoded.progress.expect("progress is present").eta_millis,
            Some(0),
            "an explicit zero estimate is not the same fact as an absent one"
        );
    }

    /// The stream envelope carries exactly one payload, and the sequence and the
    /// emitted instant survive the round trip beside it.
    ///
    /// `documented in docs/rfc/f0.2/STREAMING-PROTOCOL.md` §2: one event carries one
    /// payload, and the oneof is what makes "exactly one" structural rather than a
    /// convention.
    #[test]
    fn the_event_envelope_carries_exactly_one_payload() {
        let event = IndexingEvent {
            sequence: 1,
            emitted_at: Some(prost_types::Timestamp {
                seconds: 1_700_000_000,
                nanos: 250_000_000,
            }),
            payload: Some(indexing_event::Payload::Snapshot(SessionSnapshot {
                session_id: "session-1".to_string(),
                sequence: 1,
                status: IndexingStatus::Discovering as i32,
                progress: None,
                warnings: Vec::new(),
                snapshot_id: None,
                terminal: false,
            })),
        };

        let decoded = IndexingEvent::decode(event.encode_to_vec().as_slice())
            .expect("a generated event decodes");

        assert_eq!(decoded.sequence, 1, "sequences start at 1");
        assert_eq!(decoded.emitted_at, event.emitted_at);
        match decoded.payload {
            Some(indexing_event::Payload::Snapshot(snapshot)) => {
                assert_eq!(snapshot.session_id, "session-1");
                assert_eq!(
                    snapshot.sequence, decoded.sequence,
                    "a snapshot carries the sequence assigned at capture time"
                );
            }
            other => panic!("expected a snapshot payload, got {other:?}"),
        }
    }

    /// The generated server trait of `WorkspaceService` exists and can be
    /// implemented: F6 builds the real service on this exact trait.
    #[test]
    fn the_generated_workspace_service_trait_is_implementable() {
        struct Stub;

        #[tonic::async_trait]
        impl workspace_service_server::WorkspaceService for Stub {
            async fn open_workspace(
                &self,
                _request: tonic::Request<OpenWorkspaceRequest>,
            ) -> Result<tonic::Response<OpenWorkspaceResponse>, tonic::Status> {
                Err(tonic::Status::unimplemented("F6"))
            }

            async fn close_workspace(
                &self,
                _request: tonic::Request<CloseWorkspaceRequest>,
            ) -> Result<tonic::Response<CloseWorkspaceResponse>, tonic::Status> {
                Err(tonic::Status::unimplemented("F6"))
            }

            async fn list_workspaces(
                &self,
                _request: tonic::Request<ListWorkspacesRequest>,
            ) -> Result<tonic::Response<ListWorkspacesResponse>, tonic::Status> {
                Err(tonic::Status::unimplemented("F6"))
            }
        }

        // The stub satisfies the trait's `Send + Sync + 'static` bound, which is what
        // `WorkspaceServiceServer::new` requires.
        let _server: workspace_service_server::WorkspaceServiceServer<Stub> =
            workspace_service_server::WorkspaceServiceServer::new(Stub);
    }

    /// Every enum carries the proto3 zero value the contract requires, and the
    /// `IndexingStatus` wire enum stops where the pipeline stops.
    ///
    /// The four domain stages with no production code path (`Parsing`,
    /// `Extracting`, `Resolving`, `BuildingGraph`) must not appear on the wire: the
    /// recorded F5 gate is "either implemented or absent" at the moment the enum
    /// becomes a wire contract (F1 log entry L7, RFC-002 G-07).
    #[test]
    fn enums_start_at_unspecified_and_carry_no_unreachable_stage() {
        assert_eq!(ErrorCode::Unspecified as i32, 0);
        assert_eq!(ConfigScope::Unspecified as i32, 0);
        assert_eq!(IndexingStatus::Unspecified as i32, 0);
        assert_eq!(Severity::Unspecified as i32, 0);
        assert_eq!(WarningCode::Unspecified as i32, 0);

        assert_eq!(IndexingStatus::try_from(7), Ok(IndexingStatus::Failed));
        for absent in 8..16 {
            assert!(
                IndexingStatus::try_from(absent).is_err(),
                "no wire value {absent}: an unreachable stage must not be in the contract"
            );
        }
    }
}

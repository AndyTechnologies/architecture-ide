//! `IndexingService` over `architecture-application`.
//!
//! Five unary RPCs and one server stream. The unary ones are the same five steps as
//! [`crate::services::workspace`]: validate, convert, call the use case, convert the
//! answer, map the failure. `StartIndexing` and `RetryIndexing` add one step the
//! workspace RPCs do not need — starting the work — because a created session that
//! nobody runs would be a session that never leaves `PENDING`.
//!
//! # The streaming adapter
//!
//! `WatchIndexingSession` is an **adapter**, not a second model. It asks the session
//! port for a watch (`SessionCoordinator::watch_session`), pulls that handle on a
//! blocking task and forwards each poll onto an async channel the response stream
//! consumes. There is no buffer, no sequencing, no replay and no lag policy here: the
//! bus in `architecture-infrastructure` owns all of it and
//! `architecture-application::session_event` is the only event vocabulary in the
//! workspace, so this file maps values and nothing else.
//!
//! # Ends, rejections and a poison
//!
//! A watch can be rejected before the first message for three reasons — an unknown
//! session, a position the session cannot satisfy, and a state behind a poisoned lock —
//! and the first two are the client's while the third is the server's. It can also end
//! in two ways, one of which is a failure.
//!
//! | Port outcome | Wire result |
//! | --- | --- |
//! | `WatchError::SessionNotFound` | `NOT_FOUND`, before the first message |
//! | `WatchError::SequenceOutOfRange` | `INVALID_ARGUMENT`, before the first message |
//! | `WatchError::Poisoned` | `INTERNAL`, before the first message |
//! | `WatchPoll::Poisoned` | `INTERNAL`, then the stream stops |
//! | `WatchPoll::Finished(WatchEnd::Terminal)` | the stream ends cleanly (`OK`) |
//! | `WatchPoll::Finished(WatchEnd::Lagged)` | `RESOURCE_EXHAUSTED` |
//!
//! A poisoned lock is the one row that is neither an end of stream nor a client
//! error. It is not reported as an end and not as an empty stream, because a store
//! nobody can read is not a session that ended (`docs/rfc/f0.2/ERROR-BOUNDARIES.md`
//! §5).
//!
//! Neither end touches the session's cancellation token: dropping the stream removes
//! the subscription, and only `CancelIndexing` fires the token
//! (`docs/rfc/f0.2/STREAMING-PROTOCOL.md` §9).

use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use architecture_application::AppState;
use architecture_application::indexing_service;
use architecture_application::session_event::{SessionWatch, WatchEnd, WatchPoll};
use architecture_domain::SessionId;
use tokio::sync::mpsc;
use tonic::{Request, Response, Status};

use crate::conversion::indexing as conversion;
use crate::conversion::workspace as workspace_conversion;
use crate::error_mapping;
use crate::generated::indexing_service_server::{
    IndexingService as IndexingServiceApi, IndexingServiceServer,
};
use crate::generated::{
    CancelIndexingRequest, CancelIndexingResponse, GetIndexingSessionRequest,
    GetIndexingSessionResponse, IndexingEvent, ListIndexingSessionsRequest,
    ListIndexingSessionsResponse, RetryIndexingRequest, RetryIndexingResponse,
    StartIndexingRequest, StartIndexingResponse, WatchIndexingSessionRequest,
};

/// How many mapped events may wait between the blocking pull and the async stream.
///
/// One is enough. The puller and the stream are the same adapter, so a wider buffer
/// would only hold events the bus already queues — and a client that stops reading
/// then falls behind where the protocol expects it to (the subscriber's queue, which
/// is bounded and has a documented resync), instead of in a second queue the
/// transport invented.
const STREAM_BUFFER: usize = 1;

/// The `IndexingService` implementation.
///
/// `Clone` because tonic's generated server wrapper clones the service per connection;
/// the state behind it is already shared.
#[derive(Clone)]
pub struct IndexingService {
    state: AppState,
}

impl IndexingService {
    /// Serve the indexing use cases over the application state the host composed.
    pub fn new(state: AppState) -> Self {
        Self { state }
    }

    /// Start the work of a session this service just created, off the async runtime.
    ///
    /// The run is detached on purpose: the RPC answers with the session, and the run
    /// reports its progress and its end through the session state and the event bus,
    /// not through this call's result. `spawn_blocking` keeps a synchronous engine off
    /// the async runtime's worker threads, which is what makes the blocking port
    /// method safe to call from a request handler.
    fn start_work(&self, session_id: &SessionId) {
        let coordinator = Arc::clone(&self.state.coordinator);
        let session_id = session_id.clone();
        drop(tokio::task::spawn_blocking(move || {
            // The failure is already reflected in the session state the coordinator
            // publishes (an unknown session is the only one, and it cannot happen for
            // an id this call just created), so the answer is not a wire result.
            let _ = coordinator.run_indexing(&session_id);
        }));
    }

    /// Read a session back for a response that carries it, as its wire presentation.
    fn read_session(
        &self,
        session_id: &SessionId,
    ) -> Result<crate::generated::IndexingSession, Status> {
        indexing_service::get_session_status(&self.state, session_id)
            .map_err(|error| error_mapping::application_status(&error))?
            .map(|session| conversion::session_to_proto(&session))
            .ok_or_else(error_mapping::session_not_readable)
    }
}

/// Build the generated server wrapper the transport registers.
pub(crate) fn server(state: AppState) -> IndexingServiceServer<IndexingService> {
    IndexingServiceServer::new(IndexingService::new(state))
}

#[tonic::async_trait]
impl IndexingServiceApi for IndexingService {
    /// Create a session and start its work. The response carries the created session
    /// so a client needs no follow-up read (`indexing.proto`).
    async fn start_indexing(
        &self,
        request: Request<StartIndexingRequest>,
    ) -> Result<Response<StartIndexingResponse>, Status> {
        let request = request.into_inner();
        let workspace_id = workspace_conversion::workspace_id(&request.workspace_id)?;
        let config = conversion::indexing_config(request.config)?;
        let session_id = indexing_service::start_indexing(&self.state, workspace_id, config)
            .map_err(|error| error_mapping::application_status(&error))?;
        self.start_work(&session_id);
        Ok(Response::new(StartIndexingResponse {
            session: Some(self.read_session(&session_id)?),
        }))
    }

    /// Read one session. An unknown identifier is `NOT_FOUND`, not an empty response, and
    /// a store nobody can read is `INTERNAL` rather than the same `NOT_FOUND`
    /// (`docs/rfc/f0.2/ERROR-BOUNDARIES.md` §5).
    async fn get_indexing_session(
        &self,
        request: Request<GetIndexingSessionRequest>,
    ) -> Result<Response<GetIndexingSessionResponse>, Status> {
        let session_id = conversion::session_id(&request.into_inner().session_id)?;
        let session = indexing_service::get_session_status(&self.state, &session_id)
            .map_err(|error| error_mapping::application_status(&error))?
            .ok_or_else(error_mapping::session_not_found)?;
        Ok(Response::new(GetIndexingSessionResponse {
            session: Some(conversion::session_to_proto(&session)),
        }))
    }

    /// List the sessions of one workspace, terminal and active alike.
    async fn list_indexing_sessions(
        &self,
        request: Request<ListIndexingSessionsRequest>,
    ) -> Result<Response<ListIndexingSessionsResponse>, Status> {
        let workspace_id = workspace_conversion::workspace_id(&request.into_inner().workspace_id)?;
        let sessions = indexing_service::list_sessions_for_workspace(&self.state, &workspace_id)
            .map_err(|error| error_mapping::application_status(&error))?;
        Ok(Response::new(ListIndexingSessionsResponse {
            sessions: conversion::sessions_to_proto(&sessions),
        }))
    }

    /// Cancel a session. The only path that fires the cancellation token.
    async fn cancel_indexing(
        &self,
        request: Request<CancelIndexingRequest>,
    ) -> Result<Response<CancelIndexingResponse>, Status> {
        let session_id = conversion::session_id(&request.into_inner().session_id)?;
        indexing_service::cancel_session(&self.state, &session_id)
            .map_err(|error| error_mapping::application_status(&error))?;
        Ok(Response::new(CancelIndexingResponse {}))
    }

    /// Retry a terminal session: a new session with its own identity and its own
    /// sequence, never a continuation of the one that was retried.
    async fn retry_indexing(
        &self,
        request: Request<RetryIndexingRequest>,
    ) -> Result<Response<RetryIndexingResponse>, Status> {
        let session_id = conversion::session_id(&request.into_inner().session_id)?;
        let retried = indexing_service::retry_session(&self.state, &session_id)
            .map_err(|error| error_mapping::application_status(&error))?;
        self.start_work(&retried);
        Ok(Response::new(RetryIndexingResponse {
            session: Some(self.read_session(&retried)?),
        }))
    }

    type WatchIndexingSessionStream = WatchStream;

    /// Observe a session.
    ///
    /// The rejections are answered here, before a stream exists: opening the watch is
    /// the call that reports them, so the client receives a failed RPC and never a
    /// message followed by a failure.
    async fn watch_indexing_session(
        &self,
        request: Request<WatchIndexingSessionRequest>,
    ) -> Result<Response<Self::WatchIndexingSessionStream>, Status> {
        let request = request.into_inner();
        let session_id = conversion::session_id(&request.session_id)?;
        let watch = self
            .state
            .coordinator
            .watch_session(&session_id, request.from_sequence)
            .map_err(|error| error_mapping::watch_status(&error))?;

        let (sender, receiver) = mpsc::channel(STREAM_BUFFER);
        // The pull blocks by contract, so it runs on a blocking thread and hands each
        // mapped event to the async stream through the channel.
        drop(tokio::task::spawn_blocking(move || forward(watch, sender)));
        Ok(Response::new(WatchStream { receiver }))
    }
}

/// Pull the watch on this blocking thread and forward each poll onto the channel.
///
/// This is the adapter's whole job. It ends when the port reports the end of the
/// stream, when the client goes away (`blocking_send` fails because the receiver was
/// dropped), or — for a lagged close — after sending the one status that is a failure.
/// Dropping the watch removes the subscription and nothing else: it never fires the
/// cancellation token and never changes the session's status (§9).
fn forward(mut watch: Box<dyn SessionWatch>, sender: mpsc::Sender<Result<IndexingEvent, Status>>) {
    loop {
        match watch.pull() {
            WatchPoll::Event(event) => {
                if sender
                    .blocking_send(Ok(conversion::event_to_proto(&event)))
                    .is_err()
                {
                    // The client disconnected. The watch is dropped with this task,
                    // which is a subscription removal, not a cancellation.
                    return;
                }
            }
            // An orderly end is success: the stream simply closes.
            WatchPoll::Finished(WatchEnd::Terminal) => return,
            // The one end that is a failure: the subscriber did not drain its queue.
            WatchPoll::Finished(WatchEnd::Lagged) => {
                let _ = sender.blocking_send(Err(error_mapping::watch_lagged()));
                return;
            }
            // A poisoned bus is a server defect, not the end of the session. The
            // client is told the failure is internal and the stream stops; the
            // alternative — closing as if the session had finished — is the one thing
            // `ERROR-BOUNDARIES.md` §5 forbids reporting a poisoned store as.
            WatchPoll::Poisoned { .. } => {
                let _ = sender.blocking_send(Err(error_mapping::poisoned_lock()));
                return;
            }
        }
    }
}

/// The stream `WatchIndexingSession` answers with.
///
/// A hand-written `Stream` over the channel the blocking puller feeds, rather than an
/// adapter type from a stream crate: the crate already depends on `tokio-stream` for
/// its `Stream` trait and on `tokio` for its channel, so nothing new is named and the
/// whole adapter is the three lines below.
pub struct WatchStream {
    receiver: mpsc::Receiver<Result<IndexingEvent, Status>>,
}

impl tokio_stream::Stream for WatchStream {
    type Item = Result<IndexingEvent, Status>;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.receiver.poll_recv(context)
    }
}

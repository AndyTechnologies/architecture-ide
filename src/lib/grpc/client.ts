/**
 * The gRPC-Web client: the only place in `src/` that dials the engine.
 *
 * # Where the endpoint comes from
 *
 * From the bootstrap and nowhere else. `createEngineClient` takes the result of
 * {@link readBootstrap} — the one reader of `window.__ARCHITECTURE_IDE_BOOTSTRAP__` —
 * and uses its `endpoint` and `token` verbatim: no default, no environment variable, no
 * build-time constant, no second configuration file. The endpoint exists only because
 * the host bound a listener; inventing one would be dialling a port nobody promised
 * (`docs/rfc/f0.2/HOST-BOOTSTRAP-CONTRACT.md` §2).
 *
 * # Absence
 *
 * An absent bootstrap builds nothing: no transport, no channel, no client, no request.
 * The result is the explicit `absent` arm, which is the state the UI renders instead of
 * connecting, and there is no fallback to the business IPC in `src/lib/tauri/` — F6
 * retires that, it is not a second route to the engine (S2).
 *
 * # The wire
 *
 * gRPC-Web through the generated generic definitions, never hand-written protobuf. The
 * request messages are built with the generated `fromPartial`, which is the same shape
 * the generated `encode` consumes, so a field the proto does not have cannot be sent.
 *
 * `watchIndexingSession` is the contract's only server-streaming method, and the progress
 * channel S3 names: the session's progress is consumed from that stream, never
 * synthesised by polling `getIndexingSession` and never carried by a Tauri `listen`. It is
 * exposed here as a subscription built with `./stream`'s convention, so every stream the
 * frontend ever consumes is consumed the same way; see that module for the rule.
 *
 * # Failures
 *
 * A call never throws. It resolves to {@link EngineCallResult}, whose failure arm is the
 * mapped value from `./errors` — so "the endpoint is gone" is a value a caller switches
 * on, not a string it has to recognise. The stream reports its failures through the same
 * value model, in the observer's `onError`.
 */

import { createChannel, createClient, FetchTransport, Metadata } from "nice-grpc-web";
import type { BootstrapReadResult } from "./bootstrap";
import { mapClientError, type EngineClientError } from "./errors";
import {
  IndexingServiceDefinition,
  StartIndexingRequest,
  WatchIndexingSessionRequest,
  type IndexingConfiguration,
  type IndexingEvent,
  type StartIndexingResponse,
} from "./generated/architecture/v1/indexing";
import {
  OpenWorkspaceRequest,
  OpenWorkspaceResponse,
  WorkspaceServiceDefinition,
} from "./generated/architecture/v1/workspace";
import {
  consumeServerStream,
  type EngineStreamObserver,
  type EngineStreamSubscription,
} from "./stream";

/**
 * The transport contract `nice-grpc-web` defines: one call in, gRPC-Web frames out.
 *
 * Derived from `FetchTransport` rather than imported from the library's `lib/` internals:
 * the type is public through that function even though the library does not export the
 * alias itself, and deriving it keeps this module off a deep import path.
 */
export type EngineTransport = ReturnType<typeof FetchTransport>;

/** What the client needs from outside; only tests pass it, and production does not. */
export interface EngineClientDeps {
  /** Builds the transport. Production uses `FetchTransport`; a test supplies a fake one. */
  readonly transportFactory?: () => EngineTransport;
}

/** A call that returned, and the generated response it returned. */
export interface EngineCallSucceeded<T> {
  readonly ok: true;
  readonly value: T;
}

/** A call that failed, and the mapped value that says how. */
export interface EngineCallFailed {
  readonly ok: false;
  readonly error: EngineClientError;
}

/** What every client call resolves to. It never rejects: a failure is a value. */
export type EngineCallResult<T> = EngineCallSucceeded<T> | EngineCallFailed;

/** The unary operations the open-and-index flow needs, over one channel. */
export interface EngineClient {
  /** Opens a workspace rooted at `rootPath`, which travels to the engine unchanged. */
  openWorkspace(rootPath: string): Promise<EngineCallResult<OpenWorkspaceResponse>>;
  /**
   * Starts an indexing session for one workspace.
   *
   * `config` is omitted rather than defaulted: in the contract, absent means "the
   * engine's defaults", which is not the same fact as a configuration full of zeroes.
   */
  startIndexing(
    workspaceId: string,
    config?: IndexingConfiguration,
  ): Promise<EngineCallResult<StartIndexingResponse>>;
  /**
   * Subscribes to one session's progress.
   *
   * `fromSequence` is the contract's resume position: `0` means "no sequence", and the
   * server answers with the current snapshot followed by the deltas from there. The flow
   * passes `0` and never resumes — the `lastSeenSeq` reconnect rule of ADR-033 decision 3
   * is recorded as not implemented, and a failed stream is not a reason to reconnect
   * (S2: absence means "no server in this process", not "retry").
   *
   * The returned subscription is the caller's: cancelling it aborts the request.
   */
  watchIndexingSession(
    sessionId: string,
    fromSequence: number,
    observer: EngineStreamObserver<IndexingEvent>,
  ): EngineStreamSubscription;
}

/** There is a client, built from the published bootstrap. */
export interface EngineClientAvailable {
  readonly status: "available";
  readonly client: EngineClient;
}

/** There is no client and none was built: the bootstrap was absent (S2). */
export interface EngineClientAbsent {
  readonly status: "absent";
}

/** What {@link createEngineClient} yields. Both arms are states, not exceptions. */
export type EngineClientResult = EngineClientAvailable | EngineClientAbsent;

const ABSENT: EngineClientAbsent = { status: "absent" };

/**
 * Builds the client the bootstrap describes, or reports that there is nothing to build.
 *
 * Construction is the whole connection attempt: it happens only for an available
 * bootstrap, and it creates no request — the channel is lazy and a call is what reaches
 * the network.
 */
export function createEngineClient(
  bootstrap: BootstrapReadResult,
  deps?: EngineClientDeps,
): EngineClientResult {
  if (bootstrap.status !== "available") {
    return ABSENT;
  }

  const { endpoint, token } = bootstrap.bootstrap;

  const channel = createChannel(endpoint, buildTransport(deps));

  // The credential is fixed for the process lifetime, so it is attached once as the
  // default for every method of both services instead of being rebuilt per call. The
  // library clones the metadata into each request, so this object is never shared with
  // the caller or mutated by a call.
  const callOptions = { "*": { metadata: Metadata({ authorization: `Bearer ${token}` }) } };

  const workspaceService = createClient(WorkspaceServiceDefinition, channel, callOptions);
  const indexingService = createClient(IndexingServiceDefinition, channel, callOptions);

  return {
    status: "available",
    client: {
      openWorkspace: (rootPath) =>
        call(() => workspaceService.openWorkspace(OpenWorkspaceRequest.fromPartial({ rootPath }))),
      startIndexing: (workspaceId, config) =>
        call(() => indexingService.startIndexing(StartIndexingRequest.fromPartial({ workspaceId, config }))),
      watchIndexingSession: (sessionId, fromSequence, observer) =>
        consumeServerStream(
          // The signal goes to the transport, so cancelling aborts the request that is
          // holding the stream open instead of only stopping us from reading it.
          (signal) =>
            indexingService.watchIndexingSession(
              WatchIndexingSessionRequest.fromPartial({ sessionId, fromSequence }),
              { signal },
            ),
          observer,
        ),
    },
  };
}

function buildTransport(deps?: EngineClientDeps): EngineTransport {
  // No bootstrap, no factory, no transport: the default is the browser's `fetch` and it
  // is only ever reached through this function, i.e. only for an available bootstrap.
  return deps?.transportFactory === undefined ? FetchTransport() : deps.transportFactory();
}

async function call<T>(invoke: () => Promise<T>): Promise<EngineCallResult<T>> {
  try {
    return { ok: true, value: await invoke() };
  } catch (error) {
    return { ok: false, error: mapClientError(error) };
  }
}

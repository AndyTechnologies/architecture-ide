/**
 * Tests for the gRPC-Web client.
 *
 * The tests are driven by a fake *transport*, not by a mock of this client: the
 * transport is the seam `nice-grpc-web` itself defines (`FetchTransport` is one
 * implementation of it), so what the fake captures — the URL it was handed, the
 * metadata the client attached, and the bytes of the request body — is what would have
 * gone on the wire. A stub of our own client would prove only that the stub was called.
 *
 * Two consequences are deliberate. The captured request is decoded with the generated
 * messages, so a message built by hand would fail here. And every failure is produced
 * the way the server or the network produces it — a gRPC status in the trailer, or a
 * transport that never answers — so the mapped error is the library's real output, not
 * a fabricated object.
 */

import { describe, expect, it, vi } from "vitest";
import { Metadata } from "nice-grpc-web";
import type { BootstrapReadResult } from "./bootstrap";
import type { EngineCallResult, EngineTransport } from "./client";
import { createEngineClient } from "./client";
import type { EngineClientError } from "./errors";
import {
  IndexingEvent,
  IndexingStatus,
  StartIndexingRequest,
  WatchIndexingSessionRequest,
} from "./generated/architecture/v1/indexing";
import type { EngineStreamObserver } from "./stream";
import { OpenWorkspaceRequest, OpenWorkspaceResponse } from "./generated/architecture/v1/workspace";

/** The endpoint the host would publish; never a default, so the test spells one out. */
const ENDPOINT = "http://127.0.0.1:37019";

/** The credential the host would publish: 64 lower-case hex characters. */
const TOKEN = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/** A path with spaces and a non-ASCII character, so "unchanged" means unchanged. */
const WORKSPACE_PATH = "/home/andy/Proyectos/arquitectura con espacios/ñandú";

const OPEN_WORKSPACE_PATH = "/architecture.v1.WorkspaceService/OpenWorkspace";
const START_INDEXING_PATH = "/architecture.v1.IndexingService/StartIndexing";
const WATCH_INDEXING_PATH = "/architecture.v1.IndexingService/WatchIndexingSession";

type FrameMetadata = ReturnType<typeof Metadata>;

type Frame =
  | { type: "header"; header: FrameMetadata }
  | { type: "data"; data: Uint8Array }
  | { type: "trailer"; trailer: FrameMetadata };

/** What the client put on the wire for one call, as the transport received it. */
interface CapturedCall {
  /** `channel.address + method.path`, the URL the transport was given. */
  readonly url: string;
  /** The `authorization` metadata value, or undefined when the client sent none. */
  readonly authorization: string | undefined;
  readonly path: string;
  /** The un-framed request message: the bytes the generated encoder produced. */
  readonly request: Uint8Array;
}

interface FakeTransport {
  readonly transport: EngineTransport;
  readonly calls: CapturedCall[];
}

/**
 * A transport that records each call and answers with the frames the plan returns.
 *
 * A plan that throws is the network that never answers; a plan whose header already
 * carries `grpc-status` is the gRPC-Web "trailers-only" response a failing status is
 * delivered in.
 */
function fakeTransport(plan: (call: CapturedCall) => Frame[]): FakeTransport {
  const calls: CapturedCall[] = [];

  const transport: EngineTransport = async function* (params) {
    const chunks: Uint8Array[] = [];
    for await (const chunk of params.body) {
      chunks.push(chunk);
    }

    const call: CapturedCall = {
      url: params.url,
      authorization: params.metadata.get("authorization"),
      path: params.method.path,
      request: unframe(concat(chunks)),
    };
    calls.push(call);

    yield* plan(call);
  };

  return { transport, calls };
}

function concat(chunks: Uint8Array[]): Uint8Array {
  const total = chunks.reduce((length, chunk) => length + chunk.length, 0);
  const joined = new Uint8Array(total);
  let offset = 0;
  for (const chunk of chunks) {
    joined.set(chunk, offset);
    offset += chunk.length;
  }
  return joined;
}

/** Strips the 5-byte gRPC-Web length prefix a single unary request carries. */
function unframe(framed: Uint8Array): Uint8Array {
  const length = new DataView(framed.buffer, framed.byteOffset, framed.byteLength).getUint32(1);
  return framed.subarray(5, 5 + length);
}

/** Wraps a message in the length-prefixed frame the transport is handed. */
function frame(message: Uint8Array): Frame {
  const framed = new Uint8Array(5 + message.length);
  new DataView(framed.buffer).setUint32(1, message.length, false);
  framed.set(message, 5);
  return { type: "data", data: framed };
}

/** A response: header, one message, and an OK status in the trailer. */
function answered(message: Uint8Array): Frame[] {
  return [
    { type: "header", header: Metadata() },
    frame(message),
    { type: "trailer", trailer: Metadata({ "grpc-status": "0" }) },
  ];
}

/** A failure the server answered: status and message arrive as trailers-only. */
function refused(status: number, message: string): Frame[] {
  return [{ type: "header", header: Metadata({ "grpc-status": String(status), "grpc-message": message }) }];
}

/** A stream response: header, one frame per event, and an OK status after them. */
function streamed(events: IndexingEvent[]): Frame[] {
  return [
    { type: "header", header: Metadata() },
    ...events.map((event) => frame(IndexingEvent.encode(event).finish())),
    { type: "trailer", trailer: Metadata({ "grpc-status": "0" }) },
  ];
}

/** One progress event as the server would emit it: a delta carrying the new progress. */
function progressEvent(sequence: number, processedFiles: number): IndexingEvent {
  return IndexingEvent.fromPartial({
    sequence,
    delta: {
      sequence,
      status: IndexingStatus.INDEXING_STATUS_HASHING,
      progress: {
        status: IndexingStatus.INDEXING_STATUS_HASHING,
        totalFiles: 10,
        processedFiles,
        warningCount: 0,
        errorCount: 0,
      },
    },
  });
}

/**
 * Collects what the stream delivered. `ended` and `failed` are both resolvers rather
 * than a promise pair, so a test that expects one outcome never leaves the other
 * pending as an unhandled rejection.
 */
function observeStream() {
  const events: IndexingEvent[] = [];
  let end: () => void = () => {};
  let fail: (error: EngineClientError) => void = () => {};

  const ended = new Promise<void>((resolve) => {
    end = resolve;
  });
  const failed = new Promise<EngineClientError>((resolve) => {
    fail = resolve;
  });

  const observer: EngineStreamObserver<IndexingEvent> = {
    onEvent: (event) => {
      events.push(event);
    },
    onEnd: () => {
      end();
    },
    onError: (error) => {
      fail(error);
    },
  };

  return { observer, events, ended, failed };
}

function openWorkspaceAnswer(): Uint8Array {
  return OpenWorkspaceResponse.encode(
    OpenWorkspaceResponse.fromPartial({
      workspace: { id: "workspace-1", rootPath: WORKSPACE_PATH, name: "arquitectura con espacios", isActive: true },
    }),
  ).finish();
}

function published(): BootstrapReadResult {
  return {
    status: "available",
    bootstrap: Object.freeze({ schemaVersion: 1, endpoint: ENDPOINT, token: TOKEN }),
  };
}

function clientOf(fake: FakeTransport) {
  const result = createEngineClient(published(), { transportFactory: () => fake.transport });
  if (result.status !== "available") {
    throw new Error(`expected a client, got the ${result.status} result`);
  }
  return result.client;
}

/** Narrows the result once, so a wrong arm fails with a readable message. */
function valueOf<T>(result: EngineCallResult<T>): T {
  if (!result.ok) {
    throw new Error(`expected a value, got the mapped error ${JSON.stringify(result.error)}`);
  }
  return result.value;
}

function errorOf<T>(result: EngineCallResult<T>): EngineClientError {
  if (result.ok) {
    throw new Error("expected a mapped error, got a value");
  }
  return result.error;
}

/** The sentence S1's contract uses for a call that cannot reach the process's server. */
const ENDPOINT_GONE = "The engine endpoint is gone.";

describe("createEngineClient", () => {
  it("builds no client and no transport when the bootstrap is absent", () => {
    const transportFactory = () => {
      throw new Error("no transport may be built without a bootstrap");
    };

    const result = createEngineClient({ status: "absent" }, { transportFactory });

    expect(result).toEqual({ status: "absent" });
  });

  it("dials the bootstrap's endpoint and sends the token as the authorization metadata", async () => {
    const fake = fakeTransport(() => answered(openWorkspaceAnswer()));

    const response = valueOf(await clientOf(fake).openWorkspace(WORKSPACE_PATH));

    expect(fake.calls).toHaveLength(1);
    const [call] = fake.calls;
    expect(call.url).toBe(`${ENDPOINT}${OPEN_WORKSPACE_PATH}`);
    expect(call.path).toBe(OPEN_WORKSPACE_PATH);
    expect(call.authorization).toBe(`Bearer ${TOKEN}`);
    // The endpoint never contains the credential, so neither may the URL.
    expect(call.url).not.toContain(TOKEN);
    expect(response.workspace?.rootPath).toBe(WORKSPACE_PATH);
  });

  it("sends the token on the indexing call too", async () => {
    const fake = fakeTransport(() => answered(new Uint8Array()));

    await clientOf(fake).startIndexing("workspace-1");

    expect(fake.calls[0].authorization).toBe(`Bearer ${TOKEN}`);
    expect(fake.calls[0].url).toBe(`${ENDPOINT}${START_INDEXING_PATH}`);
  });

  it("passes the workspace path through unchanged", async () => {
    const fake = fakeTransport(() => answered(openWorkspaceAnswer()));

    await clientOf(fake).openWorkspace(WORKSPACE_PATH);

    expect(OpenWorkspaceRequest.decode(fake.calls[0].request).rootPath).toBe(WORKSPACE_PATH);
  });

  it("passes the workspace identifier through unchanged and no configuration when none was given", async () => {
    const fake = fakeTransport(() => answered(new Uint8Array()));

    await clientOf(fake).startIndexing("workspace-1");

    const request = StartIndexingRequest.decode(fake.calls[0].request);
    expect(request.workspaceId).toBe("workspace-1");
    // Absent means "the defaults" in the contract; nothing is invented here.
    expect(request.config).toBeUndefined();
  });

  it("maps an UNAUTHENTICATED failure to the endpoint-gone value", async () => {
    const fake = fakeTransport(() => refused(16, "the credential was invalidated"));

    const error = errorOf(await clientOf(fake).openWorkspace(WORKSPACE_PATH));

    expect(error).toEqual({ kind: "endpoint-gone", cause: "unauthenticated", message: ENDPOINT_GONE });
  });

  it("maps an UNAVAILABLE failure to the endpoint-gone value", async () => {
    const fake = fakeTransport(() => refused(14, "the server stopped"));

    const error = errorOf(await clientOf(fake).openWorkspace(WORKSPACE_PATH));

    expect(error).toEqual({ kind: "endpoint-gone", cause: "unavailable", message: ENDPOINT_GONE });
  });

  it("maps a transport that never answered to the endpoint-gone value", async () => {
    const fake = fakeTransport(() => {
      throw new TypeError("Failed to fetch");
    });

    const error = errorOf(await clientOf(fake).openWorkspace(WORKSPACE_PATH));

    expect(error).toEqual({ kind: "endpoint-gone", cause: "transport", message: ENDPOINT_GONE });
  });

  it("does not map a failure the server answered to the endpoint-gone value", async () => {
    const fake = fakeTransport(() => refused(3, "rootPath is not a directory"));

    const error = errorOf(await clientOf(fake).openWorkspace(WORKSPACE_PATH));

    expect(error).toEqual({
      kind: "server-rejected",
      status: 3,
      code: "INVALID_ARGUMENT",
      message: "rootPath is not a directory",
    });
  });

  it("maps a FAILED_PRECONDITION from startIndexing as the server's answer, not as a gone endpoint", async () => {
    const fake = fakeTransport(() => refused(9, "a session is already running for this workspace"));

    const error = errorOf(await clientOf(fake).startIndexing("workspace-1"));

    expect(error).toEqual({
      kind: "server-rejected",
      status: 9,
      code: "FAILED_PRECONDITION",
      message: "a session is already running for this workspace",
    });
  });

  it("does not throw: every failure comes back as a value", async () => {
    const fake = fakeTransport(() => refused(16, "the credential was invalidated"));

    await expect(clientOf(fake).openWorkspace(WORKSPACE_PATH)).resolves.toEqual(
      expect.objectContaining({ ok: false }),
    );
  });
});

/**
 * The progress channel over the same fake transport.
 *
 * `watchIndexingSession` is the contract's only server-streaming method, so what it puts
 * on the wire and what it hands its observer are asserted here, against frames the test
 * produces: a stream of messages followed by an OK trailer is a session's progress, a
 * trailers-only response is a status the server answered, and a transport that never
 * answers is a gone endpoint.
 */
describe("watchIndexingSession", () => {
  it("sends the session and the resume position, and delivers the events in the order the server emitted them", async () => {
    const fake = fakeTransport(() => streamed([progressEvent(1, 0), progressEvent(2, 1), progressEvent(3, 2)]));
    const stream = observeStream();

    clientOf(fake).watchIndexingSession("session-1", 0, stream.observer);
    await stream.ended;

    expect(stream.events.map((event) => event.sequence)).toEqual([1, 2, 3]);
    expect(fake.calls).toHaveLength(1);
    expect(fake.calls[0].path).toBe(WATCH_INDEXING_PATH);
    expect(fake.calls[0].url).toBe(`${ENDPOINT}${WATCH_INDEXING_PATH}`);
    // The stream carries the same credential the unary calls do.
    expect(fake.calls[0].authorization).toBe(`Bearer ${TOKEN}`);

    const request = WatchIndexingSessionRequest.decode(fake.calls[0].request);
    expect(request.sessionId).toBe("session-1");
    // `0` is the contract's "no sequence": the server answers with the current snapshot.
    expect(request.fromSequence).toBe(0);
  });

  it("reports an unknown session as the server's answer, not as a gone endpoint", async () => {
    const fake = fakeTransport(() => refused(5, "no such session"));
    const stream = observeStream();

    clientOf(fake).watchIndexingSession("session-404", 0, stream.observer);

    expect(await stream.failed).toEqual({
      kind: "server-rejected",
      status: 5,
      code: "NOT_FOUND",
      message: "no such session",
    });
    expect(stream.events).toEqual([]);
  });

  it("reports a stream that never connected as the endpoint being gone", async () => {
    const fake = fakeTransport(() => {
      throw new TypeError("Failed to fetch");
    });
    const stream = observeStream();

    clientOf(fake).watchIndexingSession("session-1", 0, stream.observer);

    expect(await stream.failed).toEqual({
      kind: "endpoint-gone",
      cause: "transport",
      message: ENDPOINT_GONE,
    });
  });

  it("aborts the transport and delivers nothing more when the subscription is cancelled", async () => {
    const onEvent = vi.fn();
    const onError = vi.fn();
    const onEnd = vi.fn();
    let abortedAfterFirstMessage = false;

    // A live stream does not end after its last message: it waits for the server, and the
    // abort is what tells the transport to stop waiting — what `fetch` does.
    const transport: EngineTransport = async function* (params) {
      for await (const chunk of params.body) {
        void chunk;
      }
      yield { type: "header", header: Metadata() };
      yield frame(IndexingEvent.encode(progressEvent(1, 0)).finish());
      await new Promise<void>((resolve) => {
        params.signal.addEventListener("abort", () => {
          resolve();
        });
      });
      abortedAfterFirstMessage = params.signal.aborted;
    };

    const subscription = clientOf({ transport, calls: [] }).watchIndexingSession("session-1", 0, {
      onEvent,
      onEnd,
      onError,
    });

    await vi.waitFor(() => {
      expect(onEvent).toHaveBeenCalledTimes(1);
    });
    subscription.cancel();
    await vi.waitFor(() => {
      expect(abortedAfterFirstMessage).toBe(true);
    });

    expect(onEvent).toHaveBeenCalledTimes(1);
    // A cancelled subscription is neither an end nor a failure.
    expect(onEnd).not.toHaveBeenCalled();
    expect(onError).not.toHaveBeenCalled();
  });
});

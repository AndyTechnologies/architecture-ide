/**
 * Tests for the hook that owns the progress stream.
 *
 * The hook is driven by a fake *client* — the same `EngineClient` value the real one
 * produces, with `openWorkspace`, `startIndexing` and `watchIndexingSession` recording
 * what they were asked for and, in the stream's case, keeping the observer so the test
 * can push events, a failure or the end at the moment it chooses. That is the seam the
 * client itself defines, so what is asserted here is the hook's own work: the order of
 * the three calls, the order of the events it keeps, and that its subscription's
 * `cancel` actually reached the client when the component went away.
 *
 * The bootstrap is a plain value, so "absent" is the same absence T1 returns and no
 * global has to be published, patched or removed between tests.
 */

import { describe, expect, it, vi } from "vitest";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { EngineClient } from "../lib/grpc/client";
import { ENDPOINT_GONE_MESSAGE, type EngineClientError } from "../lib/grpc/errors";
import type {
  IndexingEvent,
  IndexingSession,
} from "../lib/grpc/generated/architecture/v1/indexing";
import { IndexingEvent as IndexingEventMessage, IndexingStatus } from "../lib/grpc/generated/architecture/v1/indexing";
import type { Workspace } from "../lib/grpc/generated/architecture/v1/workspace";
import type { EngineStreamObserver } from "../lib/grpc/stream";
import type { IndexingFlowDeps } from "./useIndexingFlow";
import { useIndexingFlow } from "./useIndexingFlow";

/** A path with spaces and a non-ASCII character, so "unchanged" means unchanged. */
const WORKSPACE_PATH = "/home/andy/Proyectos/arquitectura con espacios/ñandú";

/** The platform's home directory as the fake reports it; never read from Tauri here. */
const HOME = "/home/andy";

/** The endpoint and credential the host would publish; never defaults. */
const ENDPOINT = "http://127.0.0.1:37019";
const TOKEN = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

interface FakeEngine {
  readonly client: EngineClient;
  /** Every call in the order it happened, spelled so a diff reads as the flow. */
  readonly calls: readonly string[];
  /** The subscription's own `cancel`, which is the only way a stream is released. */
  readonly cancel: ReturnType<typeof vi.fn>;
  emit(event: IndexingEvent): void;
  fail(error: EngineClientError): void;
  end(): void;
  /** How many times the progress channel was opened. */
  readonly subscriptions: () => number;
}

interface FakeEngineOptions {
  readonly openFails?: EngineClientError;
  readonly startFails?: EngineClientError;
  /** Leaves the workspace call in flight, so a test can read the state before it lands. */
  readonly holdOpen?: boolean;
}

function workspaceOf(rootPath: string): Workspace {
  return {
    id: "workspace-1",
    rootPath,
    name: "arquitectura con espacios",
    isActive: true,
    projects: [],
    ignoreConfig: undefined,
    createdAt: undefined,
    lastIndexedAt: undefined,
  };
}

function sessionOf(workspaceId: string): IndexingSession {
  return {
    id: "session-1",
    workspaceId,
    config: undefined,
    progress: undefined,
    warnings: [],
    startedAt: undefined,
    completedAt: undefined,
    snapshotId: undefined,
  };
}

function fakeEngine(options: FakeEngineOptions = {}): FakeEngine {
  const calls: string[] = [];
  const cancel = vi.fn();
  let observer: EngineStreamObserver<IndexingEvent> | undefined;

  const client: EngineClient = {
    openWorkspace: (rootPath) => {
      calls.push(`openWorkspace:${rootPath}`);
      if (options.holdOpen === true) {
        return new Promise(() => {});
      }
      return Promise.resolve(
        options.openFails === undefined
          ? { ok: true, value: { workspace: workspaceOf(rootPath) } }
          : { ok: false, error: options.openFails },
      );
    },
    startIndexing: (workspaceId) => {
      calls.push(`startIndexing:${workspaceId}`);
      return Promise.resolve(
        options.startFails === undefined
          ? { ok: true, value: { session: sessionOf(workspaceId) } }
          : { ok: false, error: options.startFails },
      );
    },
    watchIndexingSession: (sessionId, fromSequence, next) => {
      calls.push(`watchIndexingSession:${sessionId}:${fromSequence}`);
      observer = next;
      return { cancel };
    },
  };

  return {
    client,
    calls,
    cancel,
    emit: (event) => {
      observer?.onEvent(event);
    },
    fail: (error) => {
      observer?.onError(error);
    },
    end: () => {
      observer?.onEnd?.();
    },
    subscriptions: () => calls.filter((call) => call.startsWith("watchIndexingSession")).length,
  };
}

function depsOf(client: EngineClient, homeDirectory = HOME): IndexingFlowDeps {
  return {
    readBootstrap: () => ({
      status: "available",
      bootstrap: Object.freeze({ schemaVersion: 1, endpoint: ENDPOINT, token: TOKEN }),
    }),
    createEngineClient: () => ({ status: "available", client }),
    // The home directory is a value here; `homeDir()` is the adapter's job, not a test's.
    readHomeDirectory: () => Promise.resolve(homeDirectory),
  };
}

/** One progress event as the server emits it: a delta carrying the progress after it. */
function deltaEvent(sequence: number, processedFiles: number, status = IndexingStatus.INDEXING_STATUS_HASHING): IndexingEvent {
  return IndexingEventMessage.fromPartial({
    sequence,
    delta: {
      sequence,
      status,
      progress: {
        status,
        totalFiles: 4,
        processedFiles,
        warningCount: 0,
        errorCount: 0,
      },
    },
  });
}

describe("useIndexingFlow", () => {
  it("opens the workspace, starts indexing and only then subscribes to the progress stream", async () => {
    const engine = fakeEngine();
    const { result } = renderHook(() => useIndexingFlow(depsOf(engine.client)));

    await act(async () => {
      result.current.start(WORKSPACE_PATH);
    });
    await waitFor(() => {
      expect(engine.subscriptions()).toBe(1);
    });

    expect(engine.calls).toEqual([
      `openWorkspace:${WORKSPACE_PATH}`,
      "startIndexing:workspace-1",
      // `0` is the contract's "no sequence": the server answers with the current snapshot.
      "watchIndexingSession:session-1:0",
    ]);
    expect(result.current.state.workspace?.rootPath).toBe(WORKSPACE_PATH);
    expect(result.current.state.sessionId).toBe("session-1");
    expect(result.current.state.phase).toBe("streaming");
  });

  it("feeds the progress events into state in the order the stream emits them", async () => {
    const engine = fakeEngine();
    const { result } = renderHook(() => useIndexingFlow(depsOf(engine.client)));

    await act(async () => {
      result.current.start(WORKSPACE_PATH);
    });
    await waitFor(() => {
      expect(engine.subscriptions()).toBe(1);
    });

    await act(async () => {
      engine.emit(deltaEvent(1, 0, IndexingStatus.INDEXING_STATUS_DISCOVERING));
      engine.emit(deltaEvent(2, 1));
      engine.emit(deltaEvent(3, 2));
    });

    expect(result.current.state.events.map((event) => event.sequence)).toEqual([1, 2, 3]);
    expect(result.current.state.progress?.processedFiles).toBe(2);
    expect(result.current.state.progress?.status).toBe(IndexingStatus.INDEXING_STATUS_HASHING);
    expect(result.current.state.error).toBeNull();
  });

  it("ends the flow on the terminal event", async () => {
    const engine = fakeEngine();
    const { result } = renderHook(() => useIndexingFlow(depsOf(engine.client)));

    await act(async () => {
      result.current.start(WORKSPACE_PATH);
    });
    await waitFor(() => {
      expect(engine.subscriptions()).toBe(1);
    });

    await act(async () => {
      engine.emit(deltaEvent(1, 4));
      engine.emit(
        IndexingEventMessage.fromPartial({
          sequence: 2,
          terminal: {
            sequence: 2,
            status: IndexingStatus.INDEXING_STATUS_COMPLETED,
            snapshotId: "snapshot-1",
          },
        }),
      );
    });

    expect(result.current.state.phase).toBe("finished");
    expect(result.current.state.terminal?.status).toBe(IndexingStatus.INDEXING_STATUS_COMPLETED);
  });

  it("cancels the subscription when the component is unmounted mid-stream", async () => {
    const engine = fakeEngine();
    const { result, unmount } = renderHook(() => useIndexingFlow(depsOf(engine.client)));

    await act(async () => {
      result.current.start(WORKSPACE_PATH);
    });
    await waitFor(() => {
      expect(engine.subscriptions()).toBe(1);
    });
    await act(async () => {
      engine.emit(deltaEvent(1, 0));
    });

    unmount();

    expect(engine.cancel).toHaveBeenCalledTimes(1);
    // The events a dead stream might still deliver are dropped, not applied.
    engine.emit(deltaEvent(2, 1));
    expect(result.current.state.events.map((event) => event.sequence)).toEqual([1]);
  });

  it("reports a gone endpoint differently from a rejection by the server", async () => {
    const goneEngine = fakeEngine();
    const gone = renderHook(() => useIndexingFlow(depsOf(goneEngine.client)));
    await act(async () => {
      gone.result.current.start(WORKSPACE_PATH);
    });
    await waitFor(() => {
      expect(goneEngine.subscriptions()).toBe(1);
    });

    await act(async () => {
      goneEngine.fail({ kind: "endpoint-gone", cause: "unavailable", message: ENDPOINT_GONE_MESSAGE });
    });

    const rejectedEngine = fakeEngine();
    const rejected = renderHook(() => useIndexingFlow(depsOf(rejectedEngine.client)));
    await act(async () => {
      rejected.result.current.start(WORKSPACE_PATH);
    });
    await waitFor(() => {
      expect(rejectedEngine.subscriptions()).toBe(1);
    });

    await act(async () => {
      rejectedEngine.fail({
        kind: "server-rejected",
        status: 9,
        code: "FAILED_PRECONDITION",
        message: "a session is already running for this workspace",
      });
    });

    expect(gone.result.current.state.error).toEqual({
      kind: "endpoint-gone",
      cause: "unavailable",
      message: ENDPOINT_GONE_MESSAGE,
    });
    expect(rejected.result.current.state.error).toEqual({
      kind: "server-rejected",
      status: 9,
      code: "FAILED_PRECONDITION",
      message: "a session is already running for this workspace",
    });
    expect(gone.result.current.state.error?.kind).not.toBe(rejected.result.current.state.error?.kind);
  });

  it("stops before starting anything when opening the workspace fails", async () => {
    const engine = fakeEngine({
      openFails: { kind: "server-rejected", status: 3, code: "INVALID_ARGUMENT", message: "rootPath is not a directory" },
    });
    const { result } = renderHook(() => useIndexingFlow(depsOf(engine.client)));

    await act(async () => {
      result.current.start(WORKSPACE_PATH);
    });
    await waitFor(() => {
      expect(result.current.state.phase).toBe("failed");
    });

    expect(engine.calls).toEqual([`openWorkspace:${WORKSPACE_PATH}`]);
    expect(result.current.state.error).toEqual({
      kind: "server-rejected",
      status: 3,
      code: "INVALID_ARGUMENT",
      message: "rootPath is not a directory",
    });
  });

  it("builds no client and subscribes to nothing when the bootstrap is absent", async () => {
    const createEngineClient = vi.fn(() => {
      throw new Error("no client may be built without a bootstrap");
    });

    const { result } = renderHook(() =>
      useIndexingFlow({ readBootstrap: () => ({ status: "absent" }), createEngineClient }),
    );

    expect(result.current.engine).toEqual({ status: "absent" });

    await act(async () => {
      result.current.start(WORKSPACE_PATH);
    });

    expect(createEngineClient).not.toHaveBeenCalled();
    expect(result.current.state.phase).toBe("idle");
  });

  it("expands a bare ~ to the home directory before the path leaves the window", async () => {
    const engine = fakeEngine();
    const { result } = renderHook(() => useIndexingFlow(depsOf(engine.client)));

    await act(async () => {
      result.current.start("~");
    });

    expect(engine.calls[0]).toBe(`openWorkspace:${HOME}`);
    expect(result.current.state.resolvedPath).toBe(HOME);
  });

  it("expands ~/x and a relative path under the same home directory", async () => {
    const tildeEngine = fakeEngine();
    const tilde = renderHook(() => useIndexingFlow(depsOf(tildeEngine.client)));
    await act(async () => {
      tilde.result.current.start("~/Proyectos/architecture-ide");
    });

    const relativeEngine = fakeEngine();
    const relative = renderHook(() => useIndexingFlow(depsOf(relativeEngine.client)));
    await act(async () => {
      relative.result.current.start("a/b");
    });

    expect(tildeEngine.calls[0]).toBe(`openWorkspace:${HOME}/Proyectos/architecture-ide`);
    expect(relativeEngine.calls[0]).toBe(`openWorkspace:${HOME}/a/b`);
  });

  it("trims the surrounding whitespace and sends an absolute path unchanged", async () => {
    const relativeEngine = fakeEngine();
    const relative = renderHook(() => useIndexingFlow(depsOf(relativeEngine.client)));
    await act(async () => {
      relative.result.current.start("  ~/Proyectos/architecture-ide  ");
    });

    const absoluteEngine = fakeEngine();
    const absolute = renderHook(() => useIndexingFlow(depsOf(absoluteEngine.client)));
    await act(async () => {
      absolute.result.current.start("  /srv/workspaces/architecture-ide  ");
    });

    expect(relativeEngine.calls[0]).toBe(`openWorkspace:${HOME}/Proyectos/architecture-ide`);
    expect(absoluteEngine.calls[0]).toBe("openWorkspace:/srv/workspaces/architecture-ide");
    expect(absolute.result.current.state.resolvedPath).toBe("/srv/workspaces/architecture-ide");
  });

  it("publishes the resolved path before the workspace call has completed", async () => {
    const engine = fakeEngine({ holdOpen: true });
    const { result } = renderHook(() => useIndexingFlow(depsOf(engine.client)));

    await act(async () => {
      result.current.start("~/Proyectos/architecture-ide");
    });

    // The call is still in flight, and what the window shows is already the real path.
    expect(result.current.state.phase).toBe("opening-workspace");
    expect(result.current.state.resolvedPath).toBe(`${HOME}/Proyectos/architecture-ide`);
    expect(engine.calls).toEqual([`openWorkspace:${HOME}/Proyectos/architecture-ide`]);
  });

  it("reads no home directory when the path is already absolute", async () => {
    const engine = fakeEngine();
    const readHomeDirectory = vi.fn(() => Promise.resolve(HOME));
    const { result } = renderHook(() =>
      useIndexingFlow({ ...depsOf(engine.client), readHomeDirectory }),
    );

    await act(async () => {
      result.current.start(WORKSPACE_PATH);
    });

    expect(readHomeDirectory).not.toHaveBeenCalled();
    expect(engine.calls[0]).toBe(`openWorkspace:${WORKSPACE_PATH}`);
  });

  it("refuses ~someoneelse at the field, without calling the client", async () => {
    const engine = fakeEngine();
    const { result } = renderHook(() => useIndexingFlow(depsOf(engine.client)));

    await act(async () => {
      result.current.start("~someoneelse");
    });

    expect(engine.calls).toEqual([]);
    expect(result.current.state.phase).toBe("refused");
    expect(result.current.state.resolvedPath).toBeNull();
    expect(result.current.state.error).toMatchObject({
      kind: "path-refused",
      reason: "unsupported-home",
    });
  });

  it("refuses an empty or whitespace-only input, without calling the client", async () => {
    const engine = fakeEngine();
    const { result } = renderHook(() => useIndexingFlow(depsOf(engine.client)));

    await act(async () => {
      result.current.start("   \t ");
    });

    expect(engine.calls).toEqual([]);
    expect(result.current.state.phase).toBe("refused");
    expect(result.current.state.error).toMatchObject({ kind: "path-refused", reason: "empty" });
  });

  it("refuses the path when the home directory cannot be read, instead of sending a guess", async () => {
    const engine = fakeEngine();
    const { result } = renderHook(() =>
      useIndexingFlow({
        ...depsOf(engine.client),
        readHomeDirectory: () => Promise.reject(new Error("not running in a Tauri host")),
      }),
    );

    await act(async () => {
      result.current.start("~/Proyectos/architecture-ide");
    });

    expect(engine.calls).toEqual([]);
    expect(result.current.state.phase).toBe("refused");
    expect(result.current.state.error).toMatchObject({
      kind: "path-refused",
      reason: "home-unavailable",
    });
  });
});

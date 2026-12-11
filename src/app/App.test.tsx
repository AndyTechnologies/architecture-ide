/**
 * Tests for the application shell.
 *
 * `App` is the composition point: it decides between the unavailable state and the
 * indexing flow, and it is the only place where the real flow is reachable. So the
 * assertions here are the ones a user would make — the screen says the engine is
 * unavailable, a path is typed, a button is pressed, progress lines appear in the order
 * the stream emitted them — with the fake *client* standing in for the server and
 * recording what the application asked it to do.
 *
 * The business IPC is not the subject of these tests and is not touched: the statistics
 * demo keeps its `invoke` (`src/lib/tauri/commands.ts`), and it is stubbed here only so
 * that a jsdom with no Tauri host does not answer it.
 */

import { describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import App from "./App";
import type { EngineClient } from "../lib/grpc/client";
import { ENDPOINT_GONE_MESSAGE, type EngineClientError } from "../lib/grpc/errors";
import type { IndexingEvent } from "../lib/grpc/generated/architecture/v1/indexing";
import { IndexingEvent as IndexingEventMessage, IndexingStatus } from "../lib/grpc/generated/architecture/v1/indexing";
import type { EngineStreamObserver } from "../lib/grpc/stream";
import type { IndexingFlowDeps } from "../hooks/useIndexingFlow";

vi.mock("../lib/tauri/commands", () => ({
  calculateStatistics: vi.fn(async () => ({
    count: 0,
    sum: 0,
    mean: 0,
    median: 0,
    min: 0,
    max: 0,
    stdDev: 0,
  })),
}));

const WORKSPACE_PATH = "/home/andy/Proyectos/architecture-ide";

const ENDPOINT = "http://127.0.0.1:37019";
const TOKEN = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

interface FakeEngine {
  readonly client: EngineClient;
  readonly calls: readonly string[];
  readonly cancel: ReturnType<typeof vi.fn>;
  emit(event: IndexingEvent): void;
  fail(error: EngineClientError): void;
  readonly subscriptions: () => number;
}

function fakeEngine(): FakeEngine {
  const calls: string[] = [];
  const cancel = vi.fn();
  let observer: EngineStreamObserver<IndexingEvent> | undefined;

  const client: EngineClient = {
    openWorkspace: (rootPath) => {
      calls.push(`openWorkspace:${rootPath}`);
      return Promise.resolve({
        ok: true,
        value: {
          workspace: {
            id: "workspace-1",
            rootPath,
            name: "architecture-ide",
            isActive: true,
            projects: [],
            ignoreConfig: undefined,
            createdAt: undefined,
            lastIndexedAt: undefined,
          },
        },
      });
    },
    startIndexing: (workspaceId) => {
      calls.push(`startIndexing:${workspaceId}`);
      return Promise.resolve({
        ok: true,
        value: {
          session: {
            id: "session-1",
            workspaceId,
            config: undefined,
            progress: undefined,
            warnings: [],
            startedAt: undefined,
            completedAt: undefined,
            snapshotId: undefined,
          },
        },
      });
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
    subscriptions: () => calls.filter((call) => call.startsWith("watchIndexingSession")).length,
  };
}

function depsOf(client: EngineClient): IndexingFlowDeps {
  return {
    readBootstrap: () => ({
      status: "available",
      bootstrap: Object.freeze({ schemaVersion: 1, endpoint: ENDPOINT, token: TOKEN }),
    }),
    createEngineClient: () => ({ status: "available", client }),
  };
}

/** One progress event as the server emits it: a delta carrying the progress after it. */
function deltaEvent(sequence: number, status: IndexingStatus): IndexingEvent {
  return IndexingEventMessage.fromPartial({
    sequence,
    delta: {
      sequence,
      status,
      progress: {
        status,
        totalFiles: 12,
        processedFiles: sequence,
        warningCount: 0,
        errorCount: 0,
      },
    },
  });
}

/** An event that carries no status at all: a batch of warnings, and nothing else. */
function warningBatchEvent(sequence: number): IndexingEvent {
  return IndexingEventMessage.fromPartial({
    sequence,
    warnings: { sequence, added: [], removed: [] },
  });
}

/** Types the workspace path and presses the one button that starts the flow. */
async function startFlow(): Promise<void> {
  const user = userEvent.setup();
  await user.type(screen.getByLabelText(/ruta del workspace/i), WORKSPACE_PATH);
  await user.click(screen.getByRole("button", { name: /abrir e indexar/i }));
}

describe("App", () => {
  it("mounts the unavailable state and builds no client when the bootstrap is absent", () => {
    const createEngineClient = vi.fn(() => {
      throw new Error("no client may be built without a bootstrap");
    });

    render(<App deps={{ readBootstrap: () => ({ status: "absent" }), createEngineClient }} />);

    expect(screen.getByText(/el motor no está disponible/i)).toBeInTheDocument();
    expect(createEngineClient).not.toHaveBeenCalled();
    // Nothing to open a workspace with, so the flow offers no way to open one.
    expect(screen.queryByRole("button", { name: /abrir e indexar/i })).not.toBeInTheDocument();
  });

  it("opens a workspace, starts indexing and subscribes to the progress stream, in that order", async () => {
    const engine = fakeEngine();

    render(<App deps={depsOf(engine.client)} />);
    await startFlow();

    await waitFor(() => {
      expect(engine.subscriptions()).toBe(1);
    });

    expect(engine.calls).toEqual([
      `openWorkspace:${WORKSPACE_PATH}`,
      "startIndexing:workspace-1",
      "watchIndexingSession:session-1:0",
    ]);
  });

  it("renders the progress arriving from the stream in the order it arrived", async () => {
    const engine = fakeEngine();

    render(<App deps={depsOf(engine.client)} />);
    await startFlow();
    await waitFor(() => {
      expect(engine.subscriptions()).toBe(1);
    });

    await act(async () => {
      engine.emit(deltaEvent(1, IndexingStatus.INDEXING_STATUS_DISCOVERING));
    });
    expect(screen.getAllByRole("listitem").map((item) => item.textContent)).toEqual(["#1 DISCOVERING"]);

    await act(async () => {
      engine.emit(deltaEvent(2, IndexingStatus.INDEXING_STATUS_HASHING));
      engine.emit(deltaEvent(3, IndexingStatus.INDEXING_STATUS_VERIFYING));
    });

    expect(screen.getAllByRole("listitem").map((item) => item.textContent)).toEqual([
      "#1 DISCOVERING",
      "#2 HASHING",
      "#3 VERIFYING",
    ]);
    expect(screen.getByText(/3 \/ 12/)).toBeInTheDocument();

    // An event that carries no status — a batch of warnings — does not change the status
    // the timeline shows: the last status the server stated is still the current one.
    await act(async () => {
      engine.emit(warningBatchEvent(4));
    });

    expect(screen.getAllByRole("listitem").map((item) => item.textContent)).toEqual([
      "#1 DISCOVERING",
      "#2 HASHING",
      "#3 VERIFYING",
      "#4 VERIFYING",
    ]);
  });

  it("cancels the subscription when the surface is unmounted mid-stream", async () => {
    const engine = fakeEngine();
    const { unmount } = render(<App deps={depsOf(engine.client)} />);

    await startFlow();
    await waitFor(() => {
      expect(engine.subscriptions()).toBe(1);
    });
    await act(async () => {
      engine.emit(deltaEvent(1, IndexingStatus.INDEXING_STATUS_DISCOVERING));
    });

    unmount();

    expect(engine.cancel).toHaveBeenCalledTimes(1);
  });

  it("renders a gone endpoint differently from a rejection by the server", async () => {
    const goneEngine = fakeEngine();
    const gone = render(<App deps={depsOf(goneEngine.client)} />);
    await startFlow();
    await waitFor(() => {
      expect(goneEngine.subscriptions()).toBe(1);
    });

    await act(async () => {
      goneEngine.fail({ kind: "endpoint-gone", cause: "unavailable", message: ENDPOINT_GONE_MESSAGE });
    });

    const goneAlert = screen.getByRole("alert");
    expect(goneAlert).toHaveTextContent(/ya no responde/i);
    expect(goneAlert).not.toHaveTextContent(/rechazó/i);

    gone.unmount();

    const rejectedEngine = fakeEngine();
    render(<App deps={depsOf(rejectedEngine.client)} />);
    await startFlow();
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

    const rejectedAlert = screen.getByRole("alert");
    expect(rejectedAlert).toHaveTextContent(/rechazó la operación/i);
    expect(rejectedAlert).toHaveTextContent("FAILED_PRECONDITION");
    expect(rejectedAlert).toHaveTextContent("a session is already running for this workspace");
    expect(rejectedAlert).not.toHaveTextContent(/ya no responde/i);
  });
});

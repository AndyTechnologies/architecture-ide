/**
 * The hook that owns the progress subscription.
 *
 * # One flow, in the contract's own order
 *
 * `openWorkspace` → `startIndexing` → `watchIndexingSession`. The order is not a
 * preference: the session identifier only exists once the workspace is open, and the
 * stream is keyed by that identifier, so the subscription is opened from the response of
 * the second call and never before it.
 *
 * # What it takes
 *
 * The bootstrap and the client, both from outside: `readBootstrap` is T1's one reader and
 * `createEngineClient` is T2's one dialler, and neither is duplicated here. Production
 * passes the shipped pair; a test passes the same shapes over a fake client. When the
 * bootstrap is absent the factory is never called at all — absence means "no server in
 * this process", so there is nothing to build and nothing to dial (S2).
 *
 * # The path is resolved before it travels
 *
 * Nothing here sends what was typed: `~` and a relative path are expanded against the
 * platform's home directory by `../lib/workspacePath`, an absolute path travels
 * unchanged, and an input that cannot be resolved is refused with a message instead of
 * being sent. The home directory arrives through `readHomeDirectory`, a dependency like
 * the other two, so the adapter (`../lib/homeDirectory`) is the only thing that knows
 * about Tauri and no test needs a webview. The resolved path is published in the state
 * before the `openWorkspace` call, so the window shows what is about to be sent.
 *
 * # Progress is the stream's
 *
 * Every event the client delivered is kept in arrival order, and the current progress is
 * the last one the stream described. The reduction is the contract's own: a snapshot
 * always wins over local state, and a delta carries the progress after the change. No
 * timer, no polling of `getIndexingSession` and no Tauri `listen`: what the UI shows is
 * what the server sent (S3).
 *
 * # Two failures, not one banner
 *
 * The client's `endpoint-gone` and `server-rejected` arrive here unchanged, and the UI
 * renders them apart: a gone endpoint means the process's server stopped answering and
 * the recovery is an app restart, while a rejection is an answer with a status of its own
 * — a path that is not a directory, a session already running — that the user can act
 * on. Only a response the contract does not allow gets a third arm, because inventing a
 * status for it would put words in the server's mouth.
 *
 * # Cancellation
 *
 * The subscription is released when the component goes away, mid-stream included: the
 * abort reaches the transport (see `src/lib/grpc/stream.ts`) rather than only stopping
 * this hook from reading. A run is also guarded by a generation, so a callback already
 * queued for a superseded or unmounted run is dropped instead of applied to state nobody
 * will read.
 */

import { useCallback, useEffect, useRef, useState } from "react";
import { readBootstrap, type BootstrapReadResult } from "../lib/grpc/bootstrap";
import {
  createEngineClient,
  type EngineClientResult,
} from "../lib/grpc/client";
import type { EngineClientError } from "../lib/grpc/errors";
import type {
  IndexingEvent,
  IndexingProgress,
  SessionTerminal,
} from "../lib/grpc/generated/architecture/v1/indexing";
import type { Workspace } from "../lib/grpc/generated/architecture/v1/workspace";
import type { EngineStreamSubscription } from "../lib/grpc/stream";
import { readHomeDirectory } from "../lib/homeDirectory";
import {
  expandWorkspacePath,
  type WorkspacePathRefusal,
} from "../lib/workspacePath";

/** Where the bootstrap and the client come from; production passes the shipped pair. */
export interface IndexingFlowDeps {
  /** T1's reader. The only source of configuration; nothing here re-reads it. */
  readonly readBootstrap: () => BootstrapReadResult;
  /** T2's client factory. It is not called at all for an absent bootstrap. */
  readonly createEngineClient: (bootstrap: BootstrapReadResult) => EngineClientResult;
  /**
   * The platform's home directory, for `~` and relative paths only.
   *
   * Optional so that a caller which never types a relative path — every existing test of
   * the shell included — keeps the shipped adapter and never touches Tauri; the flow
   * reads it lazily, and only for an input that actually needs it.
   */
  readonly readHomeDirectory?: () => Promise<string>;
}

/**
 * What the flow can fail with: the client's two arms unchanged, plus the two responses
 * that are not the server's at all.
 *
 * `malformed-response` is a response missing the workspace or the session it must carry,
 * which is not a status anybody sent. `path-refused` is the field's own refusal: the
 * input could not be turned into a path, so nothing was asked of the engine. Its
 * `home-unavailable` reason is the platform's answer failing, which is neither the
 * server's verdict nor a malformed input.
 */
export type IndexingFlowError =
  | EngineClientError
  | { readonly kind: "malformed-response"; readonly message: string }
  | {
      readonly kind: "path-refused";
      readonly reason: WorkspacePathRefusal | "home-unavailable";
      readonly message: string;
    };

/** The stages of the flow, so the UI renders one fact instead of inferring it. */
export type IndexingFlowPhase =
  | "idle"
  | "opening-workspace"
  | "starting-indexing"
  | "streaming"
  | "finished"
  | "refused"
  | "failed";

/** Everything one indexing run has produced so far. Replaced, never mutated. */
export interface IndexingFlowState {
  readonly phase: IndexingFlowPhase;
  /** The absolute path that was sent to the engine; `null` until one was resolved. */
  readonly resolvedPath: string | null;
  readonly workspace: Workspace | null;
  readonly sessionId: string | null;
  /** The progress the last event described; a snapshot replaces it, a delta updates it. */
  readonly progress: IndexingProgress | null;
  /** Every event the stream delivered, in the order it delivered it. */
  readonly events: readonly IndexingEvent[];
  readonly terminal: SessionTerminal | null;
  readonly error: IndexingFlowError | null;
}

/** What the UI gets: the engine, the run, and the one action that starts it. */
export interface IndexingFlow {
  /** `available` when there is a client, `absent` when the host published no server. */
  readonly engine: EngineClientResult;
  readonly state: IndexingFlowState;
  /**
   * Resolves `rawPath` — `~`, a relative path or an absolute one — and opens the
   * workspace at the resolved path, starts indexing it and subscribes.
   *
   * An input that cannot be resolved never reaches the client: the state says `refused`
   * and carries the reason as a message.
   */
  start(rawPath: string): void;
}

/** The shipped dependencies: T1's reader, T2's client and the platform's home. */
export const DEFAULT_INDEXING_FLOW_DEPS: IndexingFlowDeps = {
  readBootstrap,
  createEngineClient,
  readHomeDirectory,
};

const ABSENT_ENGINE: EngineClientResult = { status: "absent" };

const EMPTY_STATE: IndexingFlowState = {
  phase: "idle",
  resolvedPath: null,
  workspace: null,
  sessionId: null,
  progress: null,
  events: [],
  terminal: null,
  error: null,
};

/**
 * Runs the open-and-index flow and keeps the progress the engine streams back.
 *
 * The hook is inert until `start` is called: it creates no request, and for an absent
 * bootstrap it creates no client either.
 */
export function useIndexingFlow(
  deps: IndexingFlowDeps = DEFAULT_INDEXING_FLOW_DEPS,
): IndexingFlow {
  const [engine] = useState<EngineClientResult>(() => {
    const bootstrap = deps.readBootstrap();
    // Absence never reaches the factory: no endpoint, nothing to dial (S2).
    return bootstrap.status === "available" ? deps.createEngineClient(bootstrap) : ABSENT_ENGINE;
  });

  const [state, setState] = useState<IndexingFlowState>(EMPTY_STATE);

  const subscription = useRef<EngineStreamSubscription | null>(null);
  const generation = useRef(0);

  // Going away mid-stream leaves nothing subscribed.
  useEffect(() => {
    return () => {
      generation.current += 1;
      subscription.current?.cancel();
      subscription.current = null;
    };
  }, []);

  const start = useCallback(
    (rawPath: string) => {
      if (engine.status !== "available") {
        return;
      }

      const client = engine.client;
      const home = deps.readHomeDirectory ?? readHomeDirectory;
      generation.current += 1;
      const run = generation.current;
      subscription.current?.cancel();
      subscription.current = null;
      setState(EMPTY_STATE);

      const finish = (error: IndexingFlowError): void => {
        if (run !== generation.current) {
          return;
        }
        setState((previous) => ({ ...previous, phase: "failed", error }));
      };

      void (async () => {
        const resolution = await resolveWorkspacePath(rawPath, home);
        if (run !== generation.current) {
          return;
        }
        if (resolution.status === "refused") {
          // Nothing was resolved, so nothing is sent: the field says why instead.
          setState({
            ...EMPTY_STATE,
            phase: "refused",
            error: {
              kind: "path-refused",
              reason: resolution.reason,
              message: resolution.message,
            },
          });
          return;
        }

        const rootPath = resolution.path;
        // Published before the call: the window shows the path that travels.
        setState({ ...EMPTY_STATE, phase: "opening-workspace", resolvedPath: rootPath });

        const opened = await client.openWorkspace(rootPath);
        if (run !== generation.current) {
          return;
        }
        if (!opened.ok) {
          finish(opened.error);
          return;
        }

        const workspace = opened.value.workspace;
        if (workspace === undefined) {
          finish({
            kind: "malformed-response",
            message: "La respuesta de OpenWorkspace no trae el workspace abierto.",
          });
          return;
        }
        setState((previous) => ({ ...previous, workspace, phase: "starting-indexing" }));

        const started = await client.startIndexing(workspace.id);
        if (run !== generation.current) {
          return;
        }
        if (!started.ok) {
          finish(started.error);
          return;
        }

        const session = started.value.session;
        if (session === undefined) {
          finish({
            kind: "malformed-response",
            message: "La respuesta de StartIndexing no trae la sesión creada.",
          });
          return;
        }
        setState((previous) => ({ ...previous, sessionId: session.id, phase: "streaming" }));

        subscription.current = client.watchIndexingSession(session.id, 0, {
          onEvent: (event) => {
            if (run !== generation.current) {
              return;
            }
            setState((previous) => applyEvent(previous, event));
          },
          onEnd: () => {
            if (run !== generation.current) {
              return;
            }
            setState((previous) => ({ ...previous, phase: "finished" }));
          },
          onError: (error) => {
            finish(error);
          },
        });
      })();
    },
    [engine, deps.readHomeDirectory],
  );

  return { engine, state, start };
}

/**
 * One answer of the field: the absolute path, or the reason it was not sent.
 *
 * `home-unavailable` is the flow's own — the platform's answer failed — and it is kept
 * apart from the pure function's two refusals because it is not a fact about the input.
 */
type WorkspacePathAttempt =
  | { readonly status: "resolved"; readonly path: string }
  | {
      readonly status: "refused";
      readonly reason: WorkspacePathRefusal | "home-unavailable";
      readonly message: string;
    };

const HOME_UNAVAILABLE_MESSAGE =
  "No se pudo leer el directorio home del sistema, así que la ruta no se ha enviado: " +
  "vuelve a intentarlo o escribe una ruta absoluta.";

/**
 * Resolves what was typed, reading the home directory only when the input needs it.
 *
 * The first pass decides everything that does not depend on the platform — empty input,
 * `~someoneelse`, an absolute path — so an absolute path is never coupled to a Tauri
 * call, and the second pass is the one that has a home directory to expand against.
 */
async function resolveWorkspacePath(
  rawPath: string,
  readHome: () => Promise<string>,
): Promise<WorkspacePathAttempt> {
  const first = expandWorkspacePath(rawPath, null);
  if (first.status !== "needs-home") {
    return first;
  }

  let homeDirectory: string;
  try {
    homeDirectory = await readHome();
  } catch {
    return { status: "refused", reason: "home-unavailable", message: HOME_UNAVAILABLE_MESSAGE };
  }

  const resolved = expandWorkspacePath(rawPath, homeDirectory);
  // With a home directory in hand the second pass can only resolve or refuse; the extra
  // arm is refused rather than asserted away, so a home reader that answers nothing
  // sends nothing.
  return resolved.status === "needs-home"
    ? { status: "refused", reason: "home-unavailable", message: HOME_UNAVAILABLE_MESSAGE }
    : resolved;
}

/**
 * Folds one stream message into the state.
 *
 * The contract fixes the precedence: a snapshot is the server's whole truth and always
 * wins; a delta carries the progress after its change; the terminal event ends the run.
 */
function applyEvent(state: IndexingFlowState, event: IndexingEvent): IndexingFlowState {
  const terminal = event.terminal ?? state.terminal;

  return {
    ...state,
    events: [...state.events, event],
    progress: event.snapshot?.progress ?? event.delta?.progress ?? state.progress,
    terminal,
    phase: terminal === null ? "streaming" : "finished",
  };
}

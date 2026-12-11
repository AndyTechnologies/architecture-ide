/**
 * The indexing flow as the window shows it.
 *
 * The surface is the flow, not a copy of it: the hook owns the client, the session and
 * the subscription, and this component renders the state it was handed and calls the one
 * action that starts a run. It knows nothing about gRPC, so nothing here can dial, poll
 * or re-read anything.
 *
 * What is shown is exactly what the server sent: the phase the flow is in, the workspace
 * it opened, the progress of the last event, and the events themselves in arrival order —
 * the stream made visible instead of paraphrased into a percentage. The two failures the
 * client distinguishes are rendered apart on purpose: a gone endpoint is a process whose
 * server stopped answering (recovery is a restart), a rejection is an answer with a
 * status of its own the user can act on.
 *
 * The field hands its text on untouched — trimming and expansion belong to the flow, so
 * there is one place that decides what a path means — and shows the absolute path the
 * flow resolved before that path is sent, so nobody sends something different from what
 * they typed without seeing it.
 */

import { useState } from "react";
import type {
  IndexingFlow,
  IndexingFlowError,
  IndexingFlowPhase,
} from "../../hooks/useIndexingFlow";
import type {
  IndexingEvent,
  IndexingProgress,
} from "../../lib/grpc/generated/architecture/v1/indexing";
import { IndexingStatus } from "../../lib/grpc/generated/architecture/v1/indexing";
import "./IndexingFlow.css";

/** The phase in the words the window uses. */
const PHASE_LABELS: Record<IndexingFlowPhase, string> = {
  idle: "Sin sesión de indexado",
  "opening-workspace": "Abriendo el workspace…",
  "starting-indexing": "Arrancando el indexado…",
  streaming: "Indexando: el progreso llega por streaming",
  finished: "Indexado terminado",
  refused: "La ruta no se ha enviado",
  failed: "Indexado detenido",
};

const BUSY_PHASES: readonly IndexingFlowPhase[] = [
  "opening-workspace",
  "starting-indexing",
  "streaming",
];

export interface IndexingFlowProps {
  readonly flow: IndexingFlow;
}

export function IndexingFlow({ flow }: IndexingFlowProps): React.ReactElement {
  const [rootPath, setRootPath] = useState("");
  const { state } = flow;
  const busy = BUSY_PHASES.includes(state.phase);
  const timeline = timelineOf(state.events);

  return (
    <section className="indexing-flow">
      <header className="indexing-header">
        <h2>Indexado del workspace</h2>
        <p>
          Abre una carpeta, arranca el indexado y observa el progreso que el motor envía
          por streaming.
        </p>
      </header>

      <form
        className="indexing-form"
        onSubmit={(event) => {
          event.preventDefault();
          // Exactly what was typed: the flow trims and expands it once, and shows the result.
          flow.start(rootPath);
        }}
      >
        <label htmlFor="workspace-root">Ruta del workspace</label>
        <input
          id="workspace-root"
          name="workspace-root"
          type="text"
          value={rootPath}
          placeholder="/ruta/al/workspace o ~/Proyectos/mi-proyecto"
          disabled={busy}
          onChange={(event) => {
            setRootPath(event.target.value);
          }}
        />
        <button type="submit" disabled={busy || rootPath.trim() === ""}>
          {busy ? "Indexando…" : "Abrir e indexar"}
        </button>
      </form>

      {state.resolvedPath !== null && (
        <p className="indexing-resolved">
          Se enviará <code>{state.resolvedPath}</code>
        </p>
      )}

      <p className="indexing-phase" data-phase={state.phase}>
        {PHASE_LABELS[state.phase]}
      </p>

      {state.workspace && (
        <p className="indexing-workspace">
          {state.workspace.name} · <code>{state.workspace.rootPath}</code>
        </p>
      )}

      {state.progress && <ProgressSummary progress={state.progress} />}

      {timeline.length > 0 && (
        <ol className="indexing-events" aria-label="Eventos del stream">
          {timeline.map((entry) => (
            <li key={entry.sequence}>
              #{entry.sequence} {indexingStatusLabel(entry.status)}
            </li>
          ))}
        </ol>
      )}

      {state.terminal && (
        <p className="indexing-terminal">
          Sesión terminada: <strong>{indexingStatusLabel(state.terminal.status)}</strong>
          {state.terminal.snapshotId ? ` · snapshot ${state.terminal.snapshotId}` : ""}
        </p>
      )}

      {state.error && <FlowFailure error={state.error} />}
    </section>
  );
}

function ProgressSummary({ progress }: { readonly progress: IndexingProgress }): React.ReactElement {
  return (
    <section className="indexing-progress" aria-live="polite">
      <p className="indexing-counts">
        {indexingStatusLabel(progress.status)} · {progress.processedFiles} / {progress.totalFiles}
      </p>
      {progress.currentFile && (
        <p className="indexing-current-file">
          <code>{progress.currentFile}</code>
        </p>
      )}
      {progress.message && <p className="indexing-message">{progress.message}</p>}
    </section>
  );
}

/**
 * One failure, rendered as what it is.
 *
 * `endpoint-gone` and `server-rejected` never share a paragraph: the first says the
 * engine stopped answering and that nothing is retried (S2), the second quotes the
 * server's own status and message.
 */
function FlowFailure({ error }: { readonly error: IndexingFlowError }): React.ReactElement {
  if (error.kind === "endpoint-gone") {
    return (
      <section className="indexing-error" role="alert">
        <h3>El motor ya no responde</h3>
        <p>
          El endpoint que publicó el host dejó de aceptar peticiones (<code>{error.cause}</code>).
          No se ha reintentado: reinicia la aplicación para que el host vuelva a iniciar el
          motor.
        </p>
      </section>
    );
  }

  if (error.kind === "server-rejected") {
    return (
      <section className="indexing-error" role="alert">
        <h3>El motor rechazó la operación</h3>
        <p>
          <code>{error.code}</code> · {error.message}
        </p>
      </section>
    );
  }

  if (error.kind === "path-refused") {
    return (
      <section className="indexing-error" role="alert">
        <h3>La ruta no se puede usar</h3>
        <p>{error.message}</p>
      </section>
    );
  }

  return (
    <section className="indexing-error" role="alert">
      <h3>Respuesta fuera del contrato</h3>
      <p>{error.message}</p>
    </section>
  );
}

/** One line of the timeline: the position the server assigned and the status it states. */
interface TimelineEntry {
  readonly sequence: number;
  readonly status: IndexingStatus;
}

/**
 * Folds the delivered events into the timeline the window shows.
 *
 * The status is carried forward: an event that states none — a batch of warnings — does
 * not reset the session's status to `UNSPECIFIED`, it leaves the last stated one standing.
 * Ordering is arrival order, which is the server's `sequence` order.
 */
function timelineOf(events: readonly IndexingEvent[]): readonly TimelineEntry[] {
  let status = IndexingStatus.INDEXING_STATUS_UNSPECIFIED;

  return events.map((event) => {
    status =
      event.snapshot?.status ??
      event.delta?.status ??
      event.delta?.progress?.status ??
      event.terminal?.status ??
      status;

    return { sequence: event.sequence, status };
  });
}

/** `INDEXING_STATUS_HASHING` reads as `HASHING`; the wire token is the enum's own name. */
function indexingStatusLabel(status: IndexingStatus): string {
  const name: unknown = IndexingStatus[status];

  return typeof name === "string" ? name.replace("INDEXING_STATUS_", "") : "UNKNOWN";
}

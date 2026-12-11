/**
 * Tests for the workspace field's surface.
 *
 * The component renders the state it is handed and calls the one action, so these tests
 * hand it a state and read the screen: what is about to be sent is shown as the resolved
 * absolute path, what was typed is passed on untouched (trimming is the pure function's
 * job, not the field's), and a refusal is a message with no run behind it.
 */

import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type {
  IndexingFlow,
  IndexingFlowState,
} from "../../hooks/useIndexingFlow";
import { IndexingFlow as IndexingFlowSurface } from "./IndexingFlow";

const IDLE_STATE: IndexingFlowState = {
  phase: "idle",
  workspace: null,
  sessionId: null,
  progress: null,
  events: [],
  terminal: null,
  error: null,
  resolvedPath: null,
};

function flowOf(
  state: Partial<IndexingFlowState>,
  start: (rootPath: string) => void = vi.fn(),
): IndexingFlow {
  return {
    // The surface renders what it is given; nothing here reads the engine handle.
    engine: { status: "absent" },
    state: { ...IDLE_STATE, ...state },
    start,
  };
}

describe("IndexingFlow", () => {
  it("shows the resolved absolute path it is about to send", () => {
    render(
      <IndexingFlowSurface
        flow={flowOf({
          phase: "opening-workspace",
          resolvedPath: "/home/andy/Proyectos/architecture-ide",
        })}
      />,
    );

    expect(screen.getByText(/se enviará/i)).toBeInTheDocument();
    expect(screen.getByText("/home/andy/Proyectos/architecture-ide")).toBeInTheDocument();
  });

  it("shows no resolved path while nothing has been resolved", () => {
    render(<IndexingFlowSurface flow={flowOf({})} />);

    expect(screen.queryByText(/se enviará/i)).not.toBeInTheDocument();
  });

  it("hands the field's own text to the flow, so the expansion is the only place that trims", async () => {
    const start = vi.fn();
    render(<IndexingFlowSurface flow={flowOf({}, start)} />);

    const user = userEvent.setup();
    await user.type(screen.getByLabelText(/ruta del workspace/i), "  ~/Proyectos/architecture-ide  ");
    await user.click(screen.getByRole("button", { name: /abrir e indexar/i }));

    expect(start).toHaveBeenCalledWith("  ~/Proyectos/architecture-ide  ");
  });

  it("renders a refused path as a message, never as a run", () => {
    const start = vi.fn();
    render(
      <IndexingFlowSurface
        flow={flowOf(
          {
            phase: "refused",
            error: {
              kind: "path-refused",
              reason: "unsupported-home",
              message: 'No se puede expandir "~someoneelse": solo ~ o una ruta absoluta.',
            },
          },
          start,
        )}
      />,
    );

    expect(screen.getByRole("alert")).toHaveTextContent(/la ruta no se puede usar/i);
    expect(screen.getByRole("alert")).toHaveTextContent(/~someoneelse/);
    expect(screen.queryByText(/se enviará/i)).not.toBeInTheDocument();
    expect(start).not.toHaveBeenCalled();
  });
});

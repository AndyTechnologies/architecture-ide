/**
 * Tests for the state the UI renders instead of connecting.
 *
 * The component is rendered with no server and no bootstrap present, which is exactly
 * the situation the contract describes: absence means "no server in this process". The
 * transport assertions do not read prose — `nice-grpc-web` is the library T2 builds the
 * transport with (`createChannel` over `FetchTransport`, then `createClient`), so any
 * call to it would be the connection attempt S2 forbids, and a `fetch` would be the
 * request it makes.
 */

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import { createChannel, createClient, FetchTransport } from "nice-grpc-web";
import { EngineUnavailable } from "./EngineUnavailable";

vi.mock("nice-grpc-web", () => ({
  createChannel: vi.fn(),
  createClient: vi.fn(),
  FetchTransport: vi.fn(),
}));

let fetchSpy: ReturnType<typeof vi.fn>;

beforeEach(() => {
  vi.clearAllMocks();
  fetchSpy = vi.fn();
  vi.stubGlobal("fetch", fetchSpy);
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("EngineUnavailable", () => {
  it("says the engine is not available", () => {
    render(<EngineUnavailable />);

    expect(screen.getByText(/el motor no está disponible/i)).toBeInTheDocument();
  });

  it("creates no transport, no channel, no client and no request", () => {
    render(<EngineUnavailable />);

    expect(FetchTransport).not.toHaveBeenCalled();
    expect(createChannel).not.toHaveBeenCalled();
    expect(createClient).not.toHaveBeenCalled();
    expect(fetchSpy).not.toHaveBeenCalled();
  });
});

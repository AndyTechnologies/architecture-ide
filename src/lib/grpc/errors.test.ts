/**
 * Tests for the typed error mapping.
 *
 * `mapClientError` turns whatever a call threw into one of two values, and the test
 * feeds it the library's own error type: `ClientError` is what `nice-grpc-web` raises
 * for every failed call, so building one here is not an assumption about the mapping,
 * it is the input the mapping actually receives.
 *
 * The distinction the tests pin is the one the bootstrap contract needs: a call that
 * cannot reach the process's server — no answer at all, `UNAVAILABLE`, or a credential
 * the dead server no longer accepts — reads as "the endpoint is gone", and a call the
 * server answered keeps its own status, because that answer is information rather than
 * a gone endpoint.
 */

import { describe, expect, it } from "vitest";
import { ClientError, Status } from "nice-grpc-web";
import { isEndpointGone, mapClientError } from "./errors";

const PATH = "/architecture.v1.WorkspaceService/OpenWorkspace";

const ENDPOINT_GONE = "The engine endpoint is gone.";

function clientError(code: Status, details: string): ClientError {
  return new ClientError(PATH, code, details);
}

describe("mapClientError", () => {
  it("maps UNAUTHENTICATED to endpoint-gone, because the endpoint outlived its credential", () => {
    const error = mapClientError(clientError(Status.UNAUTHENTICATED, "the credential was invalidated"));

    expect(error).toEqual({ kind: "endpoint-gone", cause: "unauthenticated", message: ENDPOINT_GONE });
  });

  it("maps UNAVAILABLE to endpoint-gone", () => {
    const error = mapClientError(clientError(Status.UNAVAILABLE, "the server stopped"));

    expect(error).toEqual({ kind: "endpoint-gone", cause: "unavailable", message: ENDPOINT_GONE });
  });

  it("maps the library's transport failure to endpoint-gone, because nothing answered", () => {
    // `nice-grpc-web` wraps a transport failure as UNKNOWN with this exact prefix; it is
    // the only signal that separates "no answer" from a server that answered UNKNOWN.
    const error = mapClientError(clientError(Status.UNKNOWN, "Transport error: Failed to fetch"));

    expect(error).toEqual({ kind: "endpoint-gone", cause: "transport", message: ENDPOINT_GONE });
  });

  it("maps an UNKNOWN the server answered to server-rejected, not to endpoint-gone", () => {
    const error = mapClientError(clientError(Status.UNKNOWN, "the engine could not classify this"));

    expect(error).toEqual({
      kind: "server-rejected",
      status: 2,
      code: "UNKNOWN",
      message: "the engine could not classify this",
    });
  });

  it("keeps a status the server answered as server-rejected, with its code name", () => {
    const error = mapClientError(clientError(Status.NOT_FOUND, "session not found"));

    expect(error).toEqual({ kind: "server-rejected", status: 5, code: "NOT_FOUND", message: "session not found" });
  });

  it("maps a throw that never became a gRPC status to endpoint-gone/transport", () => {
    const error = mapClientError(new TypeError("Failed to fetch"));

    expect(error).toEqual({ kind: "endpoint-gone", cause: "transport", message: ENDPOINT_GONE });
  });
});

describe("isEndpointGone", () => {
  it("separates the two kinds", () => {
    const gone = mapClientError(clientError(Status.UNAVAILABLE, "the server stopped"));
    const rejected = mapClientError(clientError(Status.INVALID_ARGUMENT, "rootPath is not a directory"));

    expect(isEndpointGone(gone)).toBe(true);
    expect(isEndpointGone(rejected)).toBe(false);
  });
});

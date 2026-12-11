/**
 * The typed error model of the gRPC-Web client.
 *
 * # Why a value and not a message
 *
 * `nice-grpc-web` reports every failed call by throwing a `ClientError` carrying a
 * numeric gRPC status. A numeric status is not something a caller can act on and a
 * thrown `string` is not an error model at all, so every call is mapped to one of two
 * values, and callers switch on `kind` instead of pattern-matching text.
 *
 * # The two kinds
 *
 * - `endpoint-gone` is the bootstrap contract's own reading of a failed call: the
 *   process's server is no longer there to answer. It covers the three ways that
 *   happens — nothing answered at all (`transport`), the listener is gone
 *   (`UNAVAILABLE`), and the credential the host published no longer authenticates
 *   anything because the server that issued it stopped (`UNAUTHENTICATED`).
 *   `docs/rfc/f0.2/HOST-BOOTSTRAP-CONTRACT.md` §2 records the third case as that:
 *   «The published object stays but no longer authenticates: calls fail as
 *   `UNAVAILABLE`/`UNAUTHENTICATED`», and recovery is an app restart, not a republished
 *   payload. So the three are one state with three recorded causes, and none of them
 *   is a reason to retry, poll or re-read the bootstrap (S1, S2).
 * - `server-rejected` is a failure the server *answered*: a status and a message of its
 *   own. It carries information a caller may act on — `INVALID_ARGUMENT` for a path
 *   that is not a directory, `FAILED_PRECONDITION` for a second session — so it must
 *   never be flattened into "the endpoint is gone".
 *
 * # One library detail this mapping depends on
 *
 * `nice-grpc-web` turns a transport failure (a rejected `fetch`, a CORS-refused
 * response, a closed socket) into `UNKNOWN` with the exact prefix `Transport error: `,
 * because it can only report the transport's own failure as a status. That prefix is
 * the only signal separating "nothing answered" from "the server answered `UNKNOWN`",
 * so it is matched here, once, and not: the alternative — treating every `UNKNOWN` as
 * a gone endpoint — would misreport a status the server really sent.
 */

import { ClientError, Status } from "nice-grpc-web";

/**
 * The sentence a gone endpoint reads as. It is the contract's own wording, kept in one
 * place so the three causes cannot drift into three different stories.
 */
export const ENDPOINT_GONE_MESSAGE = "The engine endpoint is gone." as const;

/** How the process's server stopped being reachable. */
export type EndpointGoneCause = "transport" | "unavailable" | "unauthenticated";

/**
 * The endpoint is gone: no server in this process can answer this call.
 *
 * Not retryable and not a configuration problem — recovery is an app restart, which is
 * what republishes a live endpoint (`docs/rfc/f0.2/HOST-BOOTSTRAP-CONTRACT.md` §2).
 */
export interface EndpointGone {
  readonly kind: "endpoint-gone";
  readonly cause: EndpointGoneCause;
  readonly message: typeof ENDPOINT_GONE_MESSAGE;
}

/** The server answered, and its answer was a status other than `OK`. */
export interface ServerRejected {
  readonly kind: "server-rejected";
  /** The numeric gRPC status, kept for logging and for comparisons. */
  readonly status: number;
  /** The status' gRPC name (`INVALID_ARGUMENT`, `NOT_FOUND`, …), which is what a caller reads. */
  readonly code: string;
  /** The server's own status message, verbatim. */
  readonly message: string;
}

/** Everything a call can fail with. There is no third arm and no thrown string. */
export type EngineClientError = EndpointGone | ServerRejected;

/** Narrows a mapped error to the gone-endpoint arm, so callers do not switch on strings. */
export function isEndpointGone(error: EngineClientError): error is EndpointGone {
  return error.kind === "endpoint-gone";
}

/**
 * The prefix `nice-grpc-web`'s `makeCall` puts on a transport failure it had to report
 * as a status; see the module note above.
 */
const TRANSPORT_ERROR_PREFIX = "Transport error: ";

/**
 * Maps whatever a call threw to the value model above.
 *
 * Total on purpose: anything that is not a `ClientError` never became a gRPC status, so
 * it is a call that got no answer — the same state as a dead listener, different cause.
 */
export function mapClientError(error: unknown): EngineClientError {
  if (!(error instanceof ClientError)) {
    return gone("transport");
  }

  switch (error.code) {
    case Status.UNAVAILABLE:
      return gone("unavailable");
    case Status.UNAUTHENTICATED:
      return gone("unauthenticated");
    case Status.UNKNOWN:
      return error.details.startsWith(TRANSPORT_ERROR_PREFIX)
        ? gone("transport")
        : rejected(error);
    default:
      return rejected(error);
  }
}

function gone(cause: EndpointGoneCause): EndpointGone {
  return { kind: "endpoint-gone", cause, message: ENDPOINT_GONE_MESSAGE };
}

function rejected(error: ClientError): ServerRejected {
  return {
    kind: "server-rejected",
    status: error.code,
    code: Status[error.code],
    message: error.details,
  };
}

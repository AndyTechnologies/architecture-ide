/**
 * The convention for consuming one server stream.
 *
 * # Why this is a module and not a loop in a component
 *
 * The contract has exactly one server-streaming method today (`watchIndexingSession`),
 * and it will not be the last. Before this module there was no streaming consumer
 * anywhere in `src/` — `src/lib/tauri/events.ts` only sketched one that was never
 * implemented — so this file is the single place that decides *how* a stream is
 * consumed, and the next stream has somewhere to go instead of inventing its own loop,
 * its own cancellation and its own error vocabulary.
 *
 * The rule a new stream follows is short: a client method takes the observer, builds the
 * call inside `open`, and hands both to {@link consumeServerStream}. No component and no
 * hook ever runs `for await` over a client stream.
 *
 * # What a consumer is promised
 *
 * - Every event the server emits, in the order it emitted it, through `onEvent`. Ordering
 *   is the server's (`sequence` is strictly increasing and gap-free per session), so this
 *   layer preserves it and never reorders, batches or drops.
 * - Exactly one outcome after the events: `onEnd` when the server closed the stream, or
 *   `onError` with the mapped value from `./errors`. A failure is a value, never a throw,
 *   which is the same model the unary calls use — one error vocabulary for both.
 * - Nothing at all after `cancel()`. A cancelled stream is not an end and not a failure:
 *   the transport reports an abort, and an abort caused by the caller is not news.
 *
 * # Where cancellation lives
 *
 * In the transport, not in a flag ours. `open` receives the `AbortSignal` and passes it
 * to the gRPC call, so cancelling aborts the `fetch` that is holding the connection open;
 * a flag would only stop us reading and would leave the request alive. The loop also
 * releases the iterator (`for await` does it on return), so a server that never answers
 * does not keep the consumer.
 */

import { mapClientError, type EngineClientError } from "./errors";

/** A live subscription. The caller owns it and is the one who cancels it. */
export interface EngineStreamSubscription {
  /**
   * Stops the stream and releases the transport. Idempotent, and nothing reaches the
   * observer afterwards.
   */
  cancel(): void;
}

/** What a consumer supplies to receive one stream. */
export interface EngineStreamObserver<T> {
  /** One message, in the order the server emitted it. */
  onEvent(event: T): void;
  /** The server closed the stream. Absent means "the end is not worth reporting". */
  onEnd?(): void;
  /** The stream failed. The value is always the mapped error from `./errors`. */
  onError(error: EngineClientError): void;
}

/**
 * Consumes one server stream and reports it to `observer`.
 *
 * Returns as soon as the stream is opened; the events arrive as the server sends them.
 */
export function consumeServerStream<T>(
  open: (signal: AbortSignal) => AsyncIterable<T>,
  observer: EngineStreamObserver<T>,
): EngineStreamSubscription {
  const abort = new AbortController();
  let stopped = false;

  const stop = (): void => {
    if (stopped) {
      return;
    }
    stopped = true;
    abort.abort();
  };

  void (async () => {
    try {
      for await (const event of open(abort.signal)) {
        if (stopped) {
          return;
        }
        observer.onEvent(event);
      }
      if (!stopped) {
        observer.onEnd?.();
      }
    } catch (error) {
      // The abort above makes the transport throw; that is this subscription's own
      // cancellation and it is not a failure the observer should hear about.
      if (stopped) {
        return;
      }
      observer.onError(mapClientError(error));
    }
  })();

  return { cancel: stop };
}

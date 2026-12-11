/**
 * Tests for the stream-consumption convention.
 *
 * `watchIndexingSession` is the only server-streaming method in the contract, so the
 * convention this module establishes is tested at its own seam — an `AsyncIterable`
 * the test drives by hand — and not through React, a transport or a timer. What is
 * asserted is what a consumer gets: every event in the order the source emitted it, one
 * callback per outcome, and nothing at all after the subscription is cancelled.
 *
 * The failures are produced the way the library produces them — a `ClientError` in the
 * stream is the server's own status, a `TypeError` is a transport that never answered —
 * so the mapped value is the library's real output rather than a fabricated object.
 */

import { describe, expect, it } from "vitest";
import { ClientError, Status } from "nice-grpc-web";
import type { EngineClientError } from "./errors";
import { ENDPOINT_GONE_MESSAGE } from "./errors";
import type { EngineStreamObserver } from "./stream";
import { consumeServerStream } from "./stream";

/** The method path the library reports in its errors; the real one, spelled out. */
const WATCH_PATH = "/architecture.v1.IndexingService/WatchIndexingSession";

/**
 * A source the test controls: values are pushed, the end is closed, a failure is thrown,
 * and nothing depends on a clock.
 */
interface ControlledStream<T> {
  readonly open: (signal: AbortSignal) => AsyncIterable<T>;
  push(value: T): void;
  end(): void;
  fail(error: unknown): void;
  /** True once the consumer released the source, which is what `for await` does on break. */
  readonly released: () => boolean;
}

function controlledStream<T>(): ControlledStream<T> {
  const buffered: T[] = [];
  let resume: (() => void) | null = null;
  let ended = false;
  let failure: unknown;
  let failed = false;
  let released = false;

  function notify(): void {
    const pending = resume;
    resume = null;
    pending?.();
  }

  async function* iterate(signal: AbortSignal): AsyncGenerator<T> {
    const onAbort = (): void => notify();
    signal.addEventListener("abort", onAbort);
    try {
      for (;;) {
        if (signal.aborted) {
          return;
        }
        if (failed) {
          throw failure;
        }
        if (buffered.length > 0) {
          yield buffered.shift() as T;
          continue;
        }
        if (ended) {
          return;
        }
        await new Promise<void>((resolve) => {
          resume = resolve;
        });
      }
    } finally {
      released = true;
      signal.removeEventListener("abort", onAbort);
    }
  }

  return {
    open: (signal) => iterate(signal),
    push: (value) => {
      buffered.push(value);
      notify();
    },
    end: () => {
      ended = true;
      notify();
    },
    fail: (error) => {
      failed = true;
      failure = error;
      notify();
    },
    released: () => released,
  };
}

/** Records every callback the convention makes, so "nothing happened" is observable. */
function recordingObserver<T>() {
  const events: T[] = [];
  const errors: EngineClientError[] = [];
  let ended = false;

  const observer: EngineStreamObserver<T> = {
    onEvent: (event) => {
      events.push(event);
    },
    onEnd: () => {
      ended = true;
    },
    onError: (error) => {
      errors.push(error);
    },
  };

  return { observer, events, errors, ended: () => ended };
}

/** Lets the consumption loop reach its next `await`; the source is driven by hand. */
function flush(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

describe("consumeServerStream", () => {
  it("delivers every event in the order the source emits them, then reports the end", async () => {
    const source = controlledStream<number>();
    const record = recordingObserver<number>();

    consumeServerStream(source.open, record.observer);
    source.push(1);
    source.push(2);
    source.push(3);
    source.end();
    await flush();

    expect(record.events).toEqual([1, 2, 3]);
    expect(record.ended()).toBe(true);
    expect(record.errors).toEqual([]);
  });

  it("releases the source and delivers nothing more once the subscription is cancelled", async () => {
    const source = controlledStream<number>();
    const record = recordingObserver<number>();

    const subscription = consumeServerStream(source.open, record.observer);
    source.push(1);
    await flush();
    expect(record.events).toEqual([1]);

    subscription.cancel();
    await flush();
    source.push(2);
    await flush();

    expect(record.events).toEqual([1]);
    expect(source.released()).toBe(true);
    // A cancelled stream is not a failure and not an end: neither callback fires.
    expect(record.errors).toEqual([]);
    expect(record.ended()).toBe(false);
  });

  it("is cancellable more than once without delivering anything", async () => {
    const source = controlledStream<number>();
    const record = recordingObserver<number>();

    const subscription = consumeServerStream(source.open, record.observer);
    subscription.cancel();
    subscription.cancel();
    await flush();

    expect(record.events).toEqual([]);
    expect(record.errors).toEqual([]);
    expect(record.ended()).toBe(false);
  });

  it("reports a status the server sent as its own answer, not as a gone endpoint", async () => {
    const source = controlledStream<number>();
    const record = recordingObserver<number>();

    consumeServerStream(source.open, record.observer);
    source.fail(new ClientError(WATCH_PATH, Status.NOT_FOUND, "no such session"));
    await flush();

    expect(record.errors).toEqual([
      { kind: "server-rejected", status: Status.NOT_FOUND, code: "NOT_FOUND", message: "no such session" },
    ]);
    expect(record.ended()).toBe(false);
  });

  it("reports a transport that never answered as the endpoint being gone", async () => {
    const source = controlledStream<number>();
    const record = recordingObserver<number>();

    consumeServerStream(source.open, record.observer);
    source.fail(new TypeError("Failed to fetch"));
    await flush();

    expect(record.errors).toEqual([
      { kind: "endpoint-gone", cause: "transport", message: ENDPOINT_GONE_MESSAGE },
    ]);
    expect(record.ended()).toBe(false);
  });
});

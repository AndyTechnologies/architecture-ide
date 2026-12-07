import { describe, expect, it } from "vitest";
import {
  IndexingEvent,
  IndexingProgress,
  IndexingServiceDefinition,
  IndexingStatus,
  SessionSnapshot,
} from "./generated/architecture/v1/indexing";

// These tests prove the wiring, not the transport: the files under `generated/` are
// produced by `bun run proto:gen` from `proto/architecture/v1/*.proto` and are never
// edited by hand. If the contract changes, these assertions change with the `.proto`,
// not with the generated source.

describe("generated protobuf messages", () => {
  it("round-trips a nested snapshot with presence a plain JSON object would lose", () => {
    const event = IndexingEvent.fromPartial({
      sequence: 42,
      emittedAt: new Date("2026-12-07T10:00:00.123Z"),
      snapshot: SessionSnapshot.fromPartial({
        sessionId: "session-1",
        sequence: 42,
        status: IndexingStatus.INDEXING_STATUS_HASHING,
        progress: IndexingProgress.fromPartial({
          status: IndexingStatus.INDEXING_STATUS_HASHING,
          totalFiles: 7,
          processedFiles: 3,
          // Explicitly present zero: `undefined` means "unknown", not "0 ms".
          etaMillis: 0,
          // Explicitly present empty string: absence and "" are different facts.
          currentFile: "",
        }),
        terminal: false,
      }),
    });

    const decoded = IndexingEvent.decode(IndexingEvent.encode(event).finish());

    expect(decoded.sequence).toBe(42);
    // A Date survives as an instant, not as a JSON string.
    expect(decoded.emittedAt).toBeInstanceOf(Date);
    expect(decoded.emittedAt?.getTime()).toBe(event.emittedAt?.getTime());
    expect(decoded.snapshot?.sessionId).toBe("session-1");
    expect(decoded.snapshot?.status).toBe(IndexingStatus.INDEXING_STATUS_HASHING);
    expect(decoded.snapshot?.sequence).toBe(42);
    expect(decoded.snapshot?.progress?.totalFiles).toBe(7);
    expect(decoded.snapshot?.progress?.processedFiles).toBe(3);
    expect(decoded.snapshot?.progress?.etaMillis).toBe(0);
    expect(decoded.snapshot?.progress?.currentFile).toBe("");
    // Absent stays absent.
    expect(decoded.snapshot?.progress?.message).toBeUndefined();
  });
});

describe("generated service definitions", () => {
  it("exposes WatchIndexingSession as the server-streaming method of IndexingService", () => {
    const watch = IndexingServiceDefinition.methods.watchIndexingSession;

    expect(IndexingServiceDefinition.fullName).toBe("architecture.v1.IndexingService");
    expect(watch.name).toBe("WatchIndexingSession");
    expect(watch.requestStream).toBe(false);
    expect(watch.responseStream).toBe(true);
    expect(watch.responseType).toBe(IndexingEvent);
    // The unary siblings stay unary, so the streaming flag is not set on everything.
    expect(IndexingServiceDefinition.methods.startIndexing.responseStream).toBe(false);
  });
});

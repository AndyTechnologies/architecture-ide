/**
 * The bootstrap bridge: the one place in `src/` that reads what the host publishes.
 *
 * # What the host publishes
 *
 * `window.__ARCHITECTURE_IDE_BOOTSTRAP__` is a frozen object with exactly three fields —
 * `schemaVersion: 1`, `endpoint`, `token` — defined before any page script runs, and
 * never withdrawn. Its values are fixed for the process lifetime: a navigation
 * republishes the same payload and never rotates it
 * (`docs/rfc/f0.2/HOST-BOOTSTRAP-CONTRACT.md` §2).
 *
 * # Why the read happens once
 *
 * Because the object cannot change, a second read would be the re-read the contract
 * forbids, and it would also let a caller wait for a value that will never arrive. So
 * the property is read once and the result — payload or absence — is kept for the rest
 * of the process. Nothing here writes, re-derives or polls, and there is no event, no
 * promise and no retry: the contract's own sentence is «absence means "no server in this
 * process"».
 *
 * # Absence
 *
 * Every way of not receiving the contract's shape collapses into the same absent result:
 * the property is missing, it is `null`, `schemaVersion` is anything but `1`, the object
 * is empty, or a field is not the non-empty string the contract names. The UI renders
 * `EngineUnavailable` for that result and attempts no connection. The business IPC in
 * `src/lib/tauri/` is deliberately not a fallback; F6 retires it.
 */

/** The global property the host defines, spelled as the contract spells it. */
export const BOOTSTRAP_PROPERTY = "__ARCHITECTURE_IDE_BOOTSTRAP__" as const;

/** The only shape version this client understands; any other is treated as absent. */
export const BOOTSTRAP_SCHEMA_VERSION = 1 as const;

/**
 * The payload the host publishes. The host freezes the object, so every field is
 * `readonly` here: nothing in `src/` may replace or mutate it.
 */
export interface ArchitectureIdeBootstrap {
  readonly schemaVersion: typeof BOOTSTRAP_SCHEMA_VERSION;
  readonly endpoint: string;
  readonly token: string;
}

/** The bootstrap is there and has the contract's shape. */
export interface BootstrapAvailable {
  readonly status: "available";
  readonly bootstrap: ArchitectureIdeBootstrap;
}

/** There is no server in this process. Not a failure to retry, not a `null` payload. */
export interface BootstrapAbsent {
  readonly status: "absent";
}

/**
 * What a read yields. Every caller must handle both arms: absence is the state the UI
 * renders instead of connecting, never an exception and never a default endpoint.
 */
export type BootstrapReadResult = BootstrapAvailable | BootstrapAbsent;

declare global {
  interface Window {
    /**
     * Written by the host's initialization script, outside TypeScript's reach, so it is
     * `unknown` here: {@link readBootstrap} is the only code allowed to narrow it.
     */
    readonly __ARCHITECTURE_IDE_BOOTSTRAP__?: unknown;
  }
}

const ABSENT: BootstrapAbsent = { status: "absent" };

let cached: BootstrapReadResult | undefined;

/**
 * Reads `window.__ARCHITECTURE_IDE_BOOTSTRAP__` once and returns either the payload or
 * the explicit absent result. Later calls return the same result without touching the
 * global again.
 */
export function readBootstrap(): BootstrapReadResult {
  cached ??= readOnce();
  return cached;
}

function readOnce(): BootstrapReadResult {
  // One access to the global: the value is held in a local, so neither the guard nor
  // the caller can trigger a second read.
  const value = window[BOOTSTRAP_PROPERTY];

  return isBootstrapPayload(value)
    ? { status: "available", bootstrap: value }
    : ABSENT;
}

function isBootstrapPayload(value: unknown): value is ArchitectureIdeBootstrap {
  if (typeof value !== "object" || value === null) {
    return false;
  }

  const candidate = value as Record<string, unknown>;

  return (
    candidate.schemaVersion === BOOTSTRAP_SCHEMA_VERSION &&
    // An empty endpoint or token is not a shape the host can publish, and neither can
    // be dialled, so it is absence rather than a payload to connect with.
    isNonEmptyString(candidate.endpoint) &&
    isNonEmptyString(candidate.token)
  );
}

function isNonEmptyString(value: unknown): value is string {
  return typeof value === "string" && value.length > 0;
}

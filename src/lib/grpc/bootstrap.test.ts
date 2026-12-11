/**
 * Tests for the bootstrap bridge.
 *
 * `src/lib/grpc/bootstrap.ts` is the one reader of
 * `window.__ARCHITECTURE_IDE_BOOTSTRAP__`. Every case resets the module graph because
 * the reader keeps its result: the host fixes the object for the process lifetime
 * (`docs/rfc/f0.2/HOST-BOOTSTRAP-CONTRACT.md` §2), so a second read must not happen and
 * the module's own state is what proves it.
 *
 * Absence is exercised through every shape the contract calls absent, and the only
 * assertion about it is that all of them resolve to the same result: no retry, no
 * fallback and no second reading.
 */

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ArchitectureIdeBootstrap, BootstrapReadResult } from "./bootstrap";

type BootstrapModule = typeof import("./bootstrap");

/** The contract's property name, spelled out: the test must not borrow its own truth. */
const PROPERTY = "__ARCHITECTURE_IDE_BOOTSTRAP__";

const ENDPOINT = "http://127.0.0.1:37019";
const TOKEN = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

let bootstrap: BootstrapModule;

beforeEach(async () => {
  vi.resetModules();
  bootstrap = await import("./bootstrap");
});

afterEach(() => {
  Reflect.deleteProperty(window, PROPERTY);
});

function publish(value: unknown): void {
  Object.defineProperty(window, PROPERTY, {
    value,
    writable: false,
    enumerable: false,
    configurable: true,
  });
}

function published(): ArchitectureIdeBootstrap {
  return Object.freeze({ schemaVersion: 1, endpoint: ENDPOINT, token: TOKEN }) as ArchitectureIdeBootstrap;
}

/** Narrows the union once, so a wrong status fails with a readable message. */
function payloadOf(result: BootstrapReadResult): ArchitectureIdeBootstrap {
  if (result.status !== "available") {
    throw new Error(`expected an available bootstrap, got ${result.status}`);
  }
  return result.bootstrap;
}

describe("readBootstrap", () => {
  it("reads the same property name the host defines", () => {
    expect(bootstrap.BOOTSTRAP_PROPERTY).toBe(PROPERTY);
    expect(bootstrap.BOOTSTRAP_SCHEMA_VERSION).toBe(1);
  });

  it("reads a frozen object and returns its three fields", () => {
    publish(published());

    const payload = payloadOf(bootstrap.readBootstrap());

    expect(payload.schemaVersion).toBe(1);
    expect(payload.endpoint).toBe(ENDPOINT);
    expect(payload.token).toBe(TOKEN);
  });

  it("reads the property once and returns the same result afterwards", () => {
    const getter = vi.fn(() => published());
    const setter = vi.fn();
    Object.defineProperty(window, PROPERTY, {
      get: getter,
      set: setter,
      enumerable: false,
      configurable: true,
    });

    const first = bootstrap.readBootstrap();
    const second = bootstrap.readBootstrap();

    expect(getter).toHaveBeenCalledTimes(1);
    expect(setter).not.toHaveBeenCalled();
    expect(payloadOf(second)).toEqual(payloadOf(first));
  });

  it("treats a missing property as absent", () => {
    expect(bootstrap.readBootstrap()).toEqual({ status: "absent" });
  });

  it("treats a deleted property as absent", () => {
    publish(published());
    Reflect.deleteProperty(window, PROPERTY);

    expect(bootstrap.readBootstrap()).toEqual({ status: "absent" });
  });

  it("treats a null property as absent", () => {
    publish(null);

    expect(bootstrap.readBootstrap()).toEqual({ status: "absent" });
  });

  it("treats an unknown schemaVersion as absent", () => {
    publish(Object.freeze({ schemaVersion: 2, endpoint: ENDPOINT, token: TOKEN }));

    expect(bootstrap.readBootstrap()).toEqual({ status: "absent" });
  });

  it("treats an empty object as absent", () => {
    publish(Object.freeze({}));

    expect(bootstrap.readBootstrap()).toEqual({ status: "absent" });
  });

  it("treats a payload that is not an object as absent", () => {
    publish("http://127.0.0.1:37019");

    expect(bootstrap.readBootstrap()).toEqual({ status: "absent" });
  });

  it("treats a null field as absent", () => {
    publish(Object.freeze({ schemaVersion: 1, endpoint: ENDPOINT, token: null }));

    expect(bootstrap.readBootstrap()).toEqual({ status: "absent" });
  });

  it("treats an empty endpoint as absent", () => {
    publish(Object.freeze({ schemaVersion: 1, endpoint: "", token: TOKEN }));

    expect(bootstrap.readBootstrap()).toEqual({ status: "absent" });
  });

  it("does not retry an absent read when a payload appears later", () => {
    expect(bootstrap.readBootstrap()).toEqual({ status: "absent" });

    publish(published());

    expect(bootstrap.readBootstrap()).toEqual({ status: "absent" });
  });
});

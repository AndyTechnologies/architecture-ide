/**
 * Tests for the path a workspace field actually means.
 *
 * The expansion is a pure function of two things — what was typed and the home
 * directory — so the rules are asserted here without a webview, a platform call or a
 * client: `~` and a relative path resolve under the home directory, an absolute path is
 * untouched, surrounding whitespace is trimmed, and anything that cannot be resolved is
 * refused with a message instead of a guess.
 *
 * The home directory is a plain argument, so "not read yet" is the `null` case: a path
 * that needs it says so, a path that does not never asks for it.
 */

import { describe, expect, it } from "vitest";
import { expandWorkspacePath, type WorkspacePathResolution } from "./workspacePath";

const HOME = "/home/andy";

function resolvedOf(rawInput: string, homeDirectory: string | null = HOME): string {
  const resolution = expandWorkspacePath(rawInput, homeDirectory);
  if (resolution.status !== "resolved") {
    throw new Error(`expected a resolved path, got ${JSON.stringify(resolution)}`);
  }
  return resolution.path;
}

function refusedOf(rawInput: string, homeDirectory: string | null = HOME): WorkspacePathResolution {
  const resolution = expandWorkspacePath(rawInput, homeDirectory);
  if (resolution.status !== "refused") {
    throw new Error(`expected a refusal, got ${JSON.stringify(resolution)}`);
  }
  return resolution;
}

describe("expandWorkspacePath", () => {
  it("resolves a bare ~ to the home directory", () => {
    expect(resolvedOf("~")).toBe(HOME);
    expect(resolvedOf("~/")).toBe(HOME);
  });

  it("resolves ~/x under the home directory", () => {
    expect(resolvedOf("~/x")).toBe(`${HOME}/x`);
    expect(resolvedOf("~/Proyectos/architecture-ide")).toBe(`${HOME}/Proyectos/architecture-ide`);
  });

  it("resolves a relative path under the home directory", () => {
    expect(resolvedOf("a/b")).toBe(`${HOME}/a/b`);
    expect(resolvedOf("Proyectos/arquitectura con espacios/ñandú")).toBe(
      `${HOME}/Proyectos/arquitectura con espacios/ñandú`,
    );
  });

  it("sends an absolute path unchanged", () => {
    expect(resolvedOf("/srv/workspaces/architecture-ide")).toBe("/srv/workspaces/architecture-ide");
    // Unchanged means unchanged: no trailing separator is added or removed.
    expect(resolvedOf("/srv/workspaces/architecture-ide/")).toBe("/srv/workspaces/architecture-ide/");
  });

  it("trims the surrounding whitespace before resolving", () => {
    expect(resolvedOf("  ~/x  ")).toBe(`${HOME}/x`);
    expect(resolvedOf("\t /srv/ws \n")).toBe("/srv/ws");
    expect(resolvedOf("   a/b   ")).toBe(`${HOME}/a/b`);
  });

  it("refuses ~someoneelse instead of guessing another user's home", () => {
    const refusal = refusedOf("~someoneelse");

    expect(refusal).toMatchObject({ status: "refused", reason: "unsupported-home" });
    if (refusal.status !== "refused") {
      throw new Error("unreachable");
    }
    expect(refusal.message).toContain("~someoneelse");
  });

  it("refuses an empty or whitespace-only input", () => {
    expect(refusedOf("")).toMatchObject({ status: "refused", reason: "empty" });
    expect(refusedOf("   \t \n")).toMatchObject({ status: "refused", reason: "empty" });
  });

  it("asks for the home directory only when the path needs one", () => {
    // Not read yet: a path that needs home says so, and nothing is guessed.
    expect(expandWorkspacePath("~", null)).toEqual({ status: "needs-home" });
    expect(expandWorkspacePath("~/x", null)).toEqual({ status: "needs-home" });
    expect(expandWorkspacePath("a/b", null)).toEqual({ status: "needs-home" });

    // These are decidable without it, and the refusals do not wait for a lookup either.
    expect(expandWorkspacePath("/srv/ws", null)).toEqual({ status: "resolved", path: "/srv/ws" });
    expect(expandWorkspacePath("   ", null)).toMatchObject({ status: "refused", reason: "empty" });
    expect(expandWorkspacePath("~someoneelse", null)).toMatchObject({
      status: "refused",
      reason: "unsupported-home",
    });
  });
});

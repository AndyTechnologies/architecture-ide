/**
 * The home directory, from the platform and from nowhere else.
 *
 * This is the one place in `src/` that asks for it, and it asks `@tauri-apps/api/path`:
 * `homeDir()` is the host's own answer about the account it runs as, available because
 * the capability set enables `core:path:default`. It is deliberately not the business
 * IPC in `./tauri/commands.ts`, which F6 retires and which would make a resolver depend
 * on a channel that is going away.
 *
 * The adapter is this thin so that everything above it stays a pure function: the flow
 * takes the reader as a dependency, and a test passes a value instead of a webview.
 */

import { homeDir } from "@tauri-apps/api/path";

/** The home directory the platform reports, as an absolute path. */
export function readHomeDirectory(): Promise<string> {
  return homeDir();
}

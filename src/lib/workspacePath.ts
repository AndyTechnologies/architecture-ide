/**
 * What the workspace field actually means.
 *
 * A webview has no working directory, so a path typed there has no meaning until
 * something turns it into one. That something is this function, and it is pure on
 * purpose: the raw text and the home directory go in, the absolute path or a refusal
 * comes out, and no platform call, no client and no reducer is involved. `homeDir()`
 * lives in `./homeDirectory`, which the flow passes in — so the four rules below are
 * asserted without a Tauri host.
 *
 * # The four rules
 *
 * - `~` is the home directory; `~/x` is `x` under it.
 * - A relative path resolves under that same home directory, because there is no
 *   working directory to resolve it against and guessing one is worse than naming one.
 * - An absolute path is returned unchanged.
 * - An input that cannot be resolved — empty, only whitespace, or `~someoneelse`, whose
 *   home only the platform could know and would be someone else's — is refused with a
 *   message. Surrounding whitespace is trimmed first; nothing else about the input is
 *   rewritten.
 *
 * `null` for the home directory is "not read yet", not "no home": a path that does not
 * need it never asks for it, and a path that needs it says so instead of guessing.
 */

/** Why a path could not be turned into one the engine can be asked about. */
export type WorkspacePathRefusal = "empty" | "unsupported-home";

/** The one answer of {@link expandWorkspacePath}. */
export type WorkspacePathResolution =
  | { readonly status: "resolved"; readonly path: string }
  | {
      readonly status: "refused";
      readonly reason: WorkspacePathRefusal;
      readonly message: string;
    }
  /** The input needs the home directory, which has not been read yet. */
  | { readonly status: "needs-home" };

/**
 * Turns what was typed into the absolute path a workspace can be opened at.
 *
 * @param rawInput The field's own text, exactly as typed.
 * @param homeDirectory The platform's home directory, or `null` while it is unknown.
 */
export function expandWorkspacePath(
  rawInput: string,
  homeDirectory: string | null,
): WorkspacePathResolution {
  const trimmed = rawInput.trim();

  if (trimmed === "") {
    return {
      status: "refused",
      reason: "empty",
      message: "Escribe la ruta de un workspace: no se ha enviado nada.",
    };
  }

  // `~user` is another person's home, which only the platform could name; the rule is
  // to refuse it, not to read it as a relative path called `~user`.
  if (trimmed.startsWith("~") && trimmed !== "~" && !trimmed.startsWith("~/")) {
    return {
      status: "refused",
      reason: "unsupported-home",
      message:
        `No se puede expandir "${trimmed}": solo ~ es tu directorio home y el de otra ` +
        "persona no se adivina. Escribe una ruta absoluta.",
    };
  }

  if (trimmed.startsWith("/")) {
    return { status: "resolved", path: trimmed };
  }

  // `~`, `~/` and `~/x` are one reading: the home directory, plus what follows it. A
  // relative path is the same reading with what was typed as what follows.
  const rest =
    trimmed === "~" ? "" : trimmed.startsWith("~/") ? trimmed.slice(2) : trimmed;

  if (homeDirectory === null) {
    return { status: "needs-home" };
  }

  return { status: "resolved", path: under(homeDirectory, rest) };
}

/** `directory` plus `rest`, with exactly one separator between them. */
function under(directory: string, rest: string): string {
  if (rest === "") {
    return directory;
  }

  const base = directory.endsWith("/") ? directory.slice(0, -1) : directory;

  return `${base}/${rest}`;
}

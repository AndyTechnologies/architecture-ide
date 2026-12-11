#!/usr/bin/env python3
"""IPC gate: does the host declare a command of ours, or the frontend bind its channel?

Run:
    python3 scripts/check_ipc.py                # both rules, on this tree
    python3 scripts/check_ipc.py --root DIR     # evaluate a different tree (used by the tests)

Exit codes: 0 = no violation, 1 = at least one violation.

Why this gate exists (issue #28, F9)

The retirement of the thirteen business commands and of the one business `invoke` is
a deletion, and a deletion holds only until the next commit that needs "just one"
command. So the invariants the retirement established are stated here as two
predicates, and the build fails when either of them comes back:

  R1  Zero occurrences of the attribute `#[tauri::command]` under
      `apps/desktop/src-tauri/src/`. Nothing in the host is non-business, so every
      future command has to argue with this rule.

  R2  Zero import statements under `src/` whose module specifier is exactly
      `@tauri-apps/api/core`. That module is the one that hands out `invoke`, so the
      rule is the channel and not the call: `@tauri-apps/api/path` (`homeDir()`) is
      the platform's core API and passes, as it must.

Why not a deny-list of the thirteen retired names

Because a name list rots. It would keep forbidding `open_workspace` long after
`open_workspace` had a legitimate non-business reason to exist, and it would pass a
fourteenth command nobody had remembered to add to it — both for the wrong reason,
neither about the invariant. The two rules above state the invariant itself: no
command of ours, and no IPC channel of it.

Why the rules match statements and not strings

This tree contains both false positives a text scan finds first, and both are
correct code: `src/lib/grpc/client.ts` declares a generic helper whose parameter is
named `invoke` and calls it, and `src/lib/tauri/events.ts` names
`@tauri-apps/api/core` in a comment. A gate that greps for `invoke(` or for the
specifier as a string goes red on a correct tree, and the cheapest way to make it
green is to rename a parameter and reword a comment — which is how a gate stops
meaning anything. So each rule is written against the statement:

  R1 tokenizes Rust and matches the attribute path `# [ tauri :: command ]`,
     skipping comments and string, char and raw-string literals, so prose about the
     attribute is not an attribute.

  R2 tokenizes TypeScript/JavaScript and matches the statement that binds a module
     specifier, skipping comments, regex literals and strings used as values. A
     `vi.mock("@tauri-apps/api/core", …)` is a string argument, not an import, and it
     is the one shape the base tree actually contained.

R2 and what binds the module

R2 reports `import … from "…"`, the side-effect `import "…"`, the dynamic
`import("…")` and `export … from "…"`, because all four bind the same module and all
four hand out `invoke`. That is one predicate with four forms, not four rules: the
module specifier is the subject in every one of them.

What it does not check (deliberately)

  A command reached from outside the rule's stated scope: a `#[tauri::command]`
  re-exported from a file outside `apps/desktop/src-tauri/src/`. S3 scopes R1 to that
  directory, and widening it would be a different rule.

  A specifier assembled at runtime (`import("@tauri-apps/api/" + "core")`) or reached
  through another module's re-export. Neither is a static specifier this gate can
  resolve, and a gate that guessed at flow would be guessing.

  A value, a type name or a comment naming `invoke` or the specifier. Those are the
  false positives above, and they are correct code.

Output

One finding per violation, as `path:line: <what was found>`, and then a summary line
with the number of files read. The count is printed in the passing case too, because
a parser that silently reads nothing reports zero findings and would otherwise look
exactly like a clean tree.
"""

import argparse
import os
import re
import sys

HOST_SOURCE = os.path.join("apps", "desktop", "src-tauri", "src")
FRONTEND_SOURCE = "src"
FRONTEND_SUFFIXES = (".ts", ".tsx", ".js", ".jsx", ".mts", ".cts", ".mjs", ".cjs")
IGNORED_DIRECTORIES = {"node_modules", "__pycache__", ".git"}

# R1: the attribute path the host must never carry again.
COMMAND_ATTRIBUTE = ("#", "[", "tauri", "::", "command")

# R2: the module that hands out `invoke`.
INVOKE_MODULE = "@tauri-apps/api/core"
MODULE_KEYWORDS = ("import", "export")

EXIT_OK, EXIT_VIOLATION = 0, 1

RAW_STRING = re.compile(r'r(#*)"')
CHAR_LITERAL = re.compile(r"'(?:\\.|[^\\'])'")

# A `/` starts a regex literal — rather than a division — when it follows one of
# these, which is every position where an expression may begin.
REGEX_PRECEDING_PUNCTUATION = set("=(,:[!&|?{};+-*%~^<>")
REGEX_PRECEDING_KEYWORDS = {
    "return",
    "typeof",
    "instanceof",
    "in",
    "of",
    "new",
    "delete",
    "void",
    "yield",
    "await",
    "case",
    "do",
    "else",
}

# The tokens an import/export clause may carry before its module specifier. Anything
# else ends the statement: `import.meta.env` stops at the dot, and a string that is
# merely the next value of the file is never mistaken for a specifier.
CLAUSE_PUNCTUATION = {"{", "}", ",", "*", "("}
CLAUSE_TOKEN_LIMIT = 200


class Token:
    """One lexical token of a source file, with the line it starts on."""

    __slots__ = ("kind", "text", "line")

    def __init__(self, kind, text, line):
        self.kind = kind
        self.text = text
        self.line = line

    def __repr__(self):  # pragma: no cover - debugging aid
        return f"Token({self.kind}, {self.text!r}, {self.line})"


class Finding:
    """One violation, renderable as the single line the run prints."""

    def __init__(self, path, line, message):
        self.path = path
        self.line = line
        self.message = message

    def render(self):
        return f"{self.path}:{self.line}: {self.message}"


def read_text(path):
    with open(path, encoding="utf-8", errors="replace") as handle:
        return handle.read()


# ------------------------------------------------------------------------- Rust


def rust_tokens(text):
    """Every code token of a Rust file: comments and literals are skipped."""
    tokens = []
    index, line, length = 0, 1, len(text)
    while index < length:
        character = text[index]
        if character == "\n":
            line += 1
            index += 1
        elif character in " \t\r\f\v\ufeff":
            index += 1
        elif text.startswith("//", index):
            while index < length and text[index] != "\n":
                index += 1
        elif text.startswith("/*", index):
            depth = 1
            index += 2
            while index < length and depth:
                if text.startswith("/*", index):
                    depth += 1
                    index += 2
                elif text.startswith("*/", index):
                    depth -= 1
                    index += 2
                else:
                    if text[index] == "\n":
                        line += 1
                    index += 1
        elif character == "r" and RAW_STRING.match(text, index):
            hashes = len(RAW_STRING.match(text, index).group(1))
            close = '"' + "#" * hashes
            index = RAW_STRING.match(text, index).end()
            end = text.find(close, index)
            end = length if end < 0 else end + len(close)
            line += text.count("\n", index, end)
            index = end
        elif character == '"':
            index += 1
            while index < length:
                current = text[index]
                if current == "\\":
                    index += 2
                    continue
                if current == "\n":
                    line += 1
                index += 1
                if current == '"':
                    break
        elif character == "'":
            literal = CHAR_LITERAL.match(text, index)
            if literal:  # a char literal, which may spell a quote
                line += literal.group(0).count("\n")
                index = literal.end()
            else:  # a lifetime: `'a` is punctuation plus an identifier
                tokens.append(Token("punct", "'", line))
                index += 1
        elif character.isalpha() or character == "_":
            start = index
            while index < length and (text[index].isalnum() or text[index] == "_"):
                index += 1
            tokens.append(Token("ident", text[start:index], line))
        elif character.isdigit():
            start = index
            while index < length and (text[index].isalnum() or text[index] in "._"):
                index += 1
            tokens.append(Token("number", text[start:index], line))
        elif text.startswith("::", index):  # a path separator, never two colons
            tokens.append(Token("punct", "::", line))
            index += 2
        else:
            tokens.append(Token("punct", character, line))
            index += 1
    return tokens


def command_attribute_lines(tokens):
    """The line of every `#[tauri::command]` attribute, `#[tauri::command(...)]` included."""
    lines = []
    width = len(COMMAND_ATTRIBUTE)
    for index in range(len(tokens) - width):
        if tuple(token.text for token in tokens[index : index + width]) != COMMAND_ATTRIBUTE:
            continue
        after = tokens[index + width].text if index + width < len(tokens) else None
        if after in ("]", "("):
            lines.append(tokens[index].line)
    return lines


# ------------------------------------------------------- TypeScript / JavaScript


def regex_position(previous):
    """Whether a `/` here opens a regex literal instead of dividing."""
    if previous is None:
        return True
    if previous.kind == "punct":
        return previous.text in REGEX_PRECEDING_PUNCTUATION
    if previous.kind == "ident":
        return previous.text in REGEX_PRECEDING_KEYWORDS
    return False


def frontend_tokens(text):
    """Every code token of a TS/JS file: comments and regex literals are skipped."""
    tokens = []
    index, line, length = 0, 1, len(text)
    while index < length:
        character = text[index]
        token = None
        if character == "\n":
            line += 1
            index += 1
        elif character in " \t\r\f\v\ufeff":
            index += 1
        elif text.startswith("//", index):
            while index < length and text[index] != "\n":
                index += 1
        elif text.startswith("/*", index):
            end = text.find("*/", index + 2)
            end = length if end < 0 else end + 2
            line += text.count("\n", index, end)
            index = end
        elif character in "\"'`":
            quote = character
            start_line = line
            index += 1
            pieces = []
            while index < length:
                current = text[index]
                if current == "\\":
                    pieces.append(text[index : index + 2])
                    index += 2
                    continue
                if current == "\n":
                    if quote == "`":
                        line += 1
                    else:  # an unterminated string: stop at the newline, like a parser
                        break
                if current == quote:
                    index += 1
                    break
                pieces.append(current)
                index += 1
            token = Token("string", "".join(pieces), start_line)
        elif character == "/" and regex_position(tokens[-1] if tokens else None):
            start_line = line
            index += 1
            in_class = False
            while index < length:
                current = text[index]
                if current == "\\":
                    index += 2
                    continue
                if current == "\n":
                    break
                if current == "[":
                    in_class = True
                elif current == "]":
                    in_class = False
                elif current == "/" and not in_class:
                    index += 1
                    break
                index += 1
            token = Token("regex", "", start_line)
        elif character.isalpha() or character in "_$":
            start = index
            while index < length and (text[index].isalnum() or text[index] in "_$"):
                index += 1
            token = Token("ident", text[start:index], line)
        elif character.isdigit():
            start = index
            while index < length and (text[index].isalnum() or text[index] in "._"):
                index += 1
            token = Token("number", text[start:index], line)
        else:
            token = Token("punct", character, line)
            index += 1
        if token is not None:
            tokens.append(token)
    return tokens


def in_clause(token):
    """Whether a token may appear between an import/export keyword and its specifier."""
    if token.kind == "ident":
        return True
    return token.kind == "punct" and token.text in CLAUSE_PUNCTUATION


def module_specifier(tokens, index):
    """The specifier token when the statement at `index` binds a module, else None."""
    keyword = tokens[index].text
    dynamic = (
        index + 1 < len(tokens)
        and tokens[index + 1].kind == "punct"
        and tokens[index + 1].text == "("
    )
    saw_from = False
    cursor = index + 1
    limit = min(len(tokens), index + 1 + CLAUSE_TOKEN_LIMIT)
    while cursor < limit:
        token = tokens[cursor]
        if token.kind == "punct" and token.text == ";":
            return None
        if token.kind == "string":
            binds = saw_from or (keyword == "import" and (dynamic or cursor == index + 1))
            return token if binds else None
        if token.kind == "ident" and token.text == "from":
            saw_from = True
        elif not in_clause(token):
            return None
        cursor += 1
    return None


def module_binding_lines(tokens):
    """The line and specifier of every statement that binds a module."""
    bindings = []
    for index, token in enumerate(tokens):
        if token.kind != "ident" or token.text not in MODULE_KEYWORDS:
            continue
        previous = tokens[index - 1] if index else None
        if previous is not None and previous.kind == "punct" and previous.text == ".":
            continue  # a member access such as `import.meta` or `theme.export`
        specifier = module_specifier(tokens, index)
        if specifier is not None:
            bindings.append((token.line, specifier.text))
    return bindings


# ------------------------------------------------------------------------ gate


def files_under(root, relative, suffixes):
    """Every file under `root/relative` with one of `suffixes`, in a stable order."""
    base = os.path.join(root, relative)
    found = []
    for directory, subdirectories, names in os.walk(base):
        subdirectories[:] = sorted(
            name for name in subdirectories if name not in IGNORED_DIRECTORIES
        )
        for name in sorted(names):
            if name.endswith(suffixes):
                found.append(os.path.join(directory, name))
    return found


def evaluate(root):
    """Return (findings, host_files_read, frontend_files_read)."""
    host_files = files_under(root, HOST_SOURCE, (".rs",))
    frontend_files = files_under(root, FRONTEND_SOURCE, FRONTEND_SUFFIXES)

    findings = []
    for path in host_files:
        relative = os.path.relpath(path, root).replace(os.sep, "/")
        for line in command_attribute_lines(rust_tokens(read_text(path))):
            findings.append(
                Finding(
                    relative,
                    line,
                    "`#[tauri::command]` declares a host IPC command, and R1 is zero "
                    "of them under apps/desktop/src-tauri/src/; a command that is "
                    "genuinely not business amends R1 in that PR, by name",
                )
            )
    for path in frontend_files:
        relative = os.path.relpath(path, root).replace(os.sep, "/")
        for line, specifier in module_binding_lines(frontend_tokens(read_text(path))):
            if specifier != INVOKE_MODULE:
                continue
            findings.append(
                Finding(
                    relative,
                    line,
                    f"the module `{INVOKE_MODULE}` is bound here, and R2 is zero "
                    f"imports of it under src/: that module is the one that hands "
                    f"out `invoke`",
                )
            )

    findings.sort(key=lambda finding: (finding.path, finding.line, finding.message))
    return findings, len(host_files), len(frontend_files)


def main(argv=None):
    parser = argparse.ArgumentParser(
        description="Fail when the host declares an IPC command or the frontend binds "
        "the channel that hands out `invoke`."
    )
    parser.add_argument(
        "--root",
        default=os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
        help="tree to evaluate (default: this repository)",
    )
    arguments = parser.parse_args(argv)

    findings, host_files, frontend_files = evaluate(arguments.root)
    scanned = (
        f"{host_files} Rust file(s) under {HOST_SOURCE.replace(os.sep, '/')} and "
        f"{frontend_files} TypeScript/JavaScript file(s) under {FRONTEND_SOURCE}"
    )

    for finding in findings:
        print(finding.render())

    if findings:
        print(f"check-ipc: {len(findings)} finding(s) in {scanned}")
        return EXIT_VIOLATION

    print(f"check-ipc: OK — {scanned}, 0 findings")
    return EXIT_OK


if __name__ == "__main__":
    sys.exit(main())

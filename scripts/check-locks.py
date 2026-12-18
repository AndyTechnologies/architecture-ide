#!/usr/bin/env python3
"""Lock-poisoning gate: is there still a lock acquisition that turns a poison into a panic?

Run:
    python3 scripts/check-locks.py                # L1, L2 and L3 enforced
    python3 scripts/check-locks.py --quiet        # no summary; findings only
    python3 scripts/check-locks.py --root DIR     # evaluate a different tree (used by the tests)

Exit codes: 0 = no enforced violation, 1 = at least one violation, 2 = the gate
could not evaluate the tree (no Rust sources under `crates/*/src`).

Why this gate exists (issue #30, H4)

The acceptance criterion was `grep -c 'lock().unwrap()' = 0`, and it undercounts
twice on the tree it was written for: `subscriber_count` split `.lock()` from
`.unwrap()` across two lines, and the `Condvar` reacquisition in the pull loop
(`Condvar::wait(state).unwrap()`) reacquires the same mutex and is invisible to a
line-shaped grep. A criterion that reports zero while two poisoning paths remain is
worse than no criterion, because it certifies what it did not look at. So this gate
works over tokens, not lines, and it names the two acquisition shapes the grep could
not see.

What it checks

  L1  A `Mutex::lock()` whose result is turned into a panic by `unwrap`, `expect`
      or `expect_err` — on the same line, or on a later line of the same chain
      (`.lock()` on one line and `.unwrap()` on the next is the first case the grep
      missed).

  L2  A silent recovery from the same acquisition: `unwrap_or`, `unwrap_or_else`,
      `unwrap_or_default`. This is a separate finding because it is a separate
      defect: `unwrap_or_else(|error| error.into_inner())` does not panic, and that
      is the problem — it continues on state a panicking thread may have left
      half-written (`docs/rfc/f0.2/ERROR-BOUNDARIES.md` §5). Both shapes must fail
      the gate.

  L3  A `Condvar` wait whose result is unwrapped: `wait`, `wait_while`,
      `wait_timeout`. `wait` reacquires the mutex it was given and reports the same
      poison, so a `lock()` that handles poisoning and a `wait()` that does not still
      leaves a panic path. A `.wait(...)` is only considered in a file that names
      `Condvar`, because that is what makes the receiver a condvar rather than a
      channel, a timer or a queue.

Scope

  Every `*.rs` under `crates/*/src`, minus the test scaffolding: a file named
  `testing.rs` or ending in `_tests.rs`, and any item carrying `#[cfg(test)]`. Test
  code may unwrap anything; the criterion is about production paths.

  `apps/` is not scanned. This gate keeps the surface the criterion was written over
  instead of widening it in silence, and that is a limit to state rather than a claim
  that the host has no lock of its own: it does have one, and it is named below.

What it does not check (deliberately)

  A lock in the Tauri host. `HostServer::served`, in
  `apps/desktop/src-tauri/src/bootstrap.rs`, is an acquisition this gate never sees,
  because `apps/` is outside the scanned surface above. It matches the poison and
  takes the value instead of unwrapping it today, so a finding is not being missed —
  but a later `unwrap` on that lock would be, and naming it here is what keeps the
  gap visible to whoever reads a green run as coverage.

  A `RwLock` `read()`/`write()` acquisition. The same defect class, a different
  mechanism, and a different edit: those guards are the coordinator's own maps, and
  they are not what issue #30 measured. Extending this gate to them is a decision
  with its own fix, not a silent widening of this one. They are not handled in the
  tree today, so a green run here is not a claim that every lock is: it is a claim
  about the shapes named above, over the surface named above.

  An acquisition bound to a variable and unwrapped later
  (`let guard = map.lock(); let guard = guard.unwrap();`). The gate follows the
  acquisition's own expression chain; nothing in this tree binds a lock result
  before unwrapping it, and a gate that guessed at flow would be guessing.
"""

import argparse
import glob
import os
import re
import sys

SOURCE_GLOB = os.path.join("crates", "*", "src", "**", "*.rs")
TEST_SCAFFOLDING = {"testing.rs"}
TEST_FILE_SUFFIX = "_tests.rs"

# The methods that turn a `Result` into a panic, and the ones that quietly pick a
# value instead. Two findings, because they are two different defects.
PANICS = {"unwrap", "expect", "expect_err"}
SILENT = {"unwrap_or", "unwrap_or_else", "unwrap_or_default"}
CONDVAR_WAITS = {"wait", "wait_while", "wait_timeout"}

IDENTIFIER = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
NUMBER = re.compile(r"[0-9][0-9A-Za-z_.]*")

EXIT_OK, EXIT_VIOLATION, EXIT_STRUCTURAL = 0, 1, 2


class Token:
    """One lexical token, with the line it starts on."""

    __slots__ = ("text", "line")

    def __init__(self, text, line):
        self.text = text
        self.line = line

    def __repr__(self):  # pragma: no cover - debugging aid
        return f"Token({self.text!r}, {self.line})"


class Finding:
    """One enforced violation, renderable as the single line the run prints."""

    def __init__(self, check, path, line, message):
        self.check = check
        self.path = path
        self.line = line
        self.message = message

    def render(self):
        return f"finding {self.check}: {self.path}:{self.line}: {self.message}"


class GateError(Exception):
    """The tree does not have the shape this gate knows how to evaluate."""


def read_text(path):
    with open(path, encoding="utf-8", errors="replace") as handle:
        return handle.read()


def _skip_plain_string(text, index, line):
    """Return (index, line) after the string literal whose opening quote is at index."""
    index += 1
    while index < len(text):
        char = text[index]
        if char == "\\":
            index += 2
            continue
        if char == '"':
            return index + 1, line
        if char == "\n":
            line += 1
        index += 1
    return index, line


def _skip_raw_string(text, index, line):
    """Return (index, line) after a raw string, or None when there is none here."""
    cursor = index + 1
    hashes = 0
    while cursor < len(text) and text[cursor] == "#":
        hashes += 1
        cursor += 1
    if cursor >= len(text) or text[cursor] != '"':
        return None
    cursor += 1
    closer = '"' + "#" * hashes
    while cursor < len(text):
        if text[cursor] == "\n":
            line += 1
            cursor += 1
            continue
        if text.startswith(closer, cursor):
            return cursor + len(closer), line
        cursor += 1
    return cursor, line


def tokenize(text):
    """Split Rust source into the identifiers and punctuation this gate reads.

    Comments are dropped, and string and character literals are skipped whole, so a
    `.lock().unwrap()` inside a doc comment or a message is not a finding. Newlines
    are not tokens: that is exactly what lets a finding span two lines.
    """
    tokens = []
    index, line, length = 0, 1, len(text)
    while index < length:
        char = text[index]

        if char == "\n":
            line += 1
            index += 1
            continue
        if char in " \t\r":
            index += 1
            continue

        if text.startswith("//", index):
            newline = text.find("\n", index)
            index = length if newline < 0 else newline
            continue
        if text.startswith("/*", index):
            depth, index = 1, index + 2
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
            continue

        # Raw strings, with their optional `b` prefix, before the identifier rule
        # can swallow the `r`.
        raw_start = index + 1 if char == "b" and text.startswith("r", index + 1) else index
        if text.startswith("r", raw_start) and not IDENTIFIER.match(text, raw_start + 1):
            skipped = _skip_raw_string(text, raw_start, line)
            if skipped is not None:
                index, line = skipped
                continue

        if char == '"' or (char == "b" and text.startswith('"', index + 1)):
            index, line = _skip_plain_string(text, index if char == '"' else index + 1, line)
            continue

        if char == "'":
            # A character literal is skipped; an apostrophe that starts a lifetime is
            # punctuation, which no rule here reads.
            if index + 1 < length and text[index + 1] == "\\":
                cursor = index + 2
                while cursor < length and text[cursor] != "'":
                    if text[cursor] == "\n":
                        line += 1
                    cursor += 1
                index = cursor + 1
                continue
            if index + 2 < length and text[index + 2] == "'":
                index += 3
                continue
            tokens.append(Token("'", line))
            index += 1
            continue

        match = IDENTIFIER.match(text, index)
        if match:
            tokens.append(Token(match.group(), line))
            index = match.end()
            continue
        if char.isdigit():
            match = NUMBER.match(text, index)
            tokens.append(Token(match.group(), line))
            index = match.end()
            continue
        if text.startswith("::", index):
            tokens.append(Token("::", line))
            index += 2
            continue

        tokens.append(Token(char, line))
        index += 1
    return tokens


def _item_end(tokens, index):
    """The index just past the item whose attribute ended at `index`."""
    cursor = index
    while cursor < len(tokens):
        text = tokens[cursor].text
        if text == "{":
            depth = 0
            while cursor < len(tokens):
                if tokens[cursor].text == "{":
                    depth += 1
                elif tokens[cursor].text == "}":
                    depth -= 1
                    if depth == 0:
                        return cursor + 1
                cursor += 1
            return len(tokens)
        if text == ";":
            return cursor + 1
        cursor += 1
    return len(tokens)


def strip_cfg_test(tokens):
    """Drop every item carrying `#[cfg(test)]`: test code is allowed to unwrap."""
    kept = []
    index = 0
    while index < len(tokens):
        attribute = [
            tokens[index + offset].text if index + offset < len(tokens) else None
            for offset in range(7)
        ]
        if attribute == ["#", "[", "cfg", "(", "test", ")", "]"]:
            index = _item_end(tokens, index + 7)
            continue
        kept.append(tokens[index])
        index += 1
    return kept


def _close_paren(tokens, open_index):
    """The index of the `)` matching the `(` at `open_index`, or None."""
    depth = 0
    for cursor in range(open_index, len(tokens)):
        if tokens[cursor].text == "(":
            depth += 1
        elif tokens[cursor].text == ")":
            depth -= 1
            if depth == 0:
                return cursor
    return None


def _unwrap_after(tokens, index):
    """The method token when `index` starts a `.method(` chain, else None."""
    if index + 1 >= len(tokens) or tokens[index].text != ".":
        return None
    candidate = tokens[index + 1]
    if candidate.text in PANICS or candidate.text in SILENT or candidate.text == "into_inner":
        return candidate
    return None


def scan(path, text):
    """Return (findings, acquisitions, waits) for one file."""
    tokens = strip_cfg_test(tokenize(text))
    findings = []
    acquisitions, waits = 0, 0
    has_condvar = any(token.text == "Condvar" for token in tokens)

    for index, token in enumerate(tokens):
        previous = tokens[index - 1].text if index else None

        if (
            token.text == "lock"
            and previous in {".", "::"}
            and index + 2 < len(tokens)
            and tokens[index + 1].text == "("
            and tokens[index + 2].text == ")"
        ):
            acquisitions += 1
            after = index + 3
            offender = _unwrap_after(tokens, after)
            if offender is None:
                continue
            if offender.text in PANICS:
                findings.append(
                    Finding(
                        "L1",
                        path,
                        token.line,
                        f"`lock()` result becomes a panic through `{offender.text}` "
                        f"at line {offender.line}",
                    )
                )
            elif offender.text in SILENT:
                findings.append(
                    Finding(
                        "L2",
                        path,
                        token.line,
                        f"`lock()` result is silently recovered with `{offender.text}` "
                        f"at line {offender.line}: a poisoned guard is state a panicking "
                        "thread may have left half-written",
                    )
                )
            continue

        if token.text in CONDVAR_WAITS and previous == "." and has_condvar:
            if index + 1 >= len(tokens) or tokens[index + 1].text != "(":
                continue
            close = _close_paren(tokens, index + 1)
            if close is None:
                continue
            waits += 1
            offender = _unwrap_after(tokens, close + 1)
            if offender is not None and offender.text in PANICS:
                findings.append(
                    Finding(
                        "L3",
                        path,
                        token.line,
                        f"`Condvar::{token.text}` reacquires the mutex and its result is "
                        f"unwrapped with `{offender.text}` at line {offender.line}",
                    )
                )

    return findings, acquisitions, waits


def is_test_scaffolding(path):
    name = os.path.basename(path)
    return name in TEST_SCAFFOLDING or name.endswith(TEST_FILE_SUFFIX)


def evaluate(root):
    """Return (findings, files_scanned, acquisitions, waits)."""
    files = sorted(glob.glob(os.path.join(root, SOURCE_GLOB), recursive=True))
    files = [path for path in files if not is_test_scaffolding(path)]
    if not files:
        raise GateError(f"no Rust sources under {os.path.join(root, 'crates', '*', 'src')}")

    findings, acquisitions, waits = [], 0, 0
    for path in files:
        relative = os.path.relpath(path, root).replace(os.sep, "/")
        found, locks, condvars = scan(relative, read_text(path))
        findings.extend(found)
        acquisitions += locks
        waits += condvars
    return findings, len(files), acquisitions, waits


def main(argv=None):
    parser = argparse.ArgumentParser(
        description="Fail when a lock acquisition still turns a poison into a panic."
    )
    parser.add_argument("--root", default=".", help="tree to evaluate (default: this one)")
    parser.add_argument("--quiet", action="store_true", help="findings only, no summary")
    arguments = parser.parse_args(argv)

    try:
        findings, files, acquisitions, waits = evaluate(arguments.root)
    except GateError as error:
        print(f"check-locks: {error}", file=sys.stderr)
        return EXIT_STRUCTURAL

    for finding in findings:
        print(finding.render())

    if not arguments.quiet:
        if findings:
            print(
                f"check-locks: {len(findings)} finding(s) in {files} file(s) scanned "
                f"({acquisitions} lock acquisition(s), {waits} condvar wait(s) inspected)"
            )
        else:
            print(
                f"check-locks: OK — {files} file(s) scanned, {acquisitions} lock "
                f"acquisition(s) and {waits} condvar wait(s) inspected, 0 findings"
            )

    return EXIT_VIOLATION if findings else EXIT_OK


if __name__ == "__main__":
    sys.exit(main())

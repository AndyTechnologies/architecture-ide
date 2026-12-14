#!/usr/bin/env python3
"""Vocabulary gate: no production code constructs the four wire-absent statuses.

Run:
    python3 scripts/check-status-vocabulary.py                # rule enforced
    python3 scripts/check-status-vocabulary.py --quiet        # findings only
    python3 scripts/check-status-vocabulary.py --root DIR     # evaluate a different tree

Exit codes: 0 = no violation, 1 = at least one violation, 2 = the gate could not
evaluate the tree (no Rust sources under the scanned surface).

Why this gate exists (issue #30, G-07, S3)

The domain enum `IndexingStatus` declares `Parsing`, `Extracting`, `Resolving` and
`BuildingGraph`. The proto wire contract `IndexingStatus` deliberately omits them
(`proto/architecture/v1/indexing.proto`, line 62), `status_to_proto` maps all four
to `INDEXING_STATUS_UNSPECIFIED`, and the test `the_reachable_statuses_map_one_to_one`
pins the seven reachable statuses one-to-one and the four onto UNSPECIFIED. If a
production path begins to construct any of the four, every test stays green, the
conversion keeps answering UNSPECIFIED, and the wire tells the client "the client
did not read a status" about a status that exists. This gate makes the proto's
comment enforceable.

What it checks

  V1  A construction of `IndexingStatus::Parsing` in release-compiled Rust.

  V2  A construction of `IndexingStatus::Extracting` in release-compiled Rust.

  V3  A construction of `IndexingStatus::Resolving` in release-compiled Rust.

  V4  A construction of `IndexingStatus::BuildingGraph` in release-compiled Rust.

Scope

  Every `*.rs` under `crates/*/src` and `apps/desktop/src-tauri/src`, minus the
  test scaffolding: a file named `testing.rs` or ending in `_tests.rs`, and any
  item carrying `#[cfg(test)]`. Test code may construct any status; the rule is
  about production paths.

What it does not check (deliberately)

  A construction inside a `#[cfg(test)]` module or under `tests/`. That is a
  fixture exercising the mapping, which is a different fact from the pipeline
  emitting the status.

  The presence of the four variants in the domain enum, in the proto comment, or
  in the mapping — those are correct documentation of the decision. Deleting the
  proto sentence would delete the reason.
"""

import argparse
import glob
import os
import re
import sys

SOURCE_GLOBS = [
    os.path.join("crates", "*", "src", "**", "*.rs"),
    os.path.join("apps", "desktop", "src-tauri", "src", "**", "*.rs"),
]
TEST_SCAFFOLDING = {"testing.rs"}
TEST_FILE_SUFFIX = "_tests.rs"

FORBIDDEN_VARIANTS = {
    "Parsing",
    "Extracting",
    "Resolving",
    "BuildingGraph",
}

IDENTIFIER = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
NUMBER = re.compile(r"[0-9][0-9A-Za-z_.]*")

EXIT_OK, EXIT_VIOLATION, EXIT_STRUCTURAL = 0, 1, 2


class Token:
    __slots__ = ("text", "line")

    def __init__(self, text, line):
        self.text = text
        self.line = line

    def __repr__(self):
        return f"Token({self.text!r}, {self.line})"


class Finding:
    def __init__(self, check, path, line, message):
        self.check = check
        self.path = path
        self.line = line
        self.message = message

    def render(self):
        return f"{self.path}:{self.line}: {self.message}"


class GateError(Exception):
    pass


def read_text(path):
    with open(path, encoding="utf-8", errors="replace") as handle:
        return handle.read()


def _skip_plain_string(text, index, line):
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
    """Split Rust source into tokens, dropping comments and skipping literals."""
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


def is_test_scaffolding(path):
    name = os.path.basename(path)
    return name in TEST_SCAFFOLDING or name.endswith(TEST_FILE_SUFFIX)


def scan(path, text):
    """Return (findings, constructions_inspected) for one file."""
    tokens = strip_cfg_test(tokenize(text))
    findings = []
    constructions = 0

    for index, token in enumerate(tokens):
        if token.text != "IndexingStatus":
            continue
        if index + 1 >= len(tokens) or tokens[index + 1].text != "::":
            continue
        if index + 2 >= len(tokens):
            continue
        variant = tokens[index + 2].text
        if variant not in FORBIDDEN_VARIANTS:
            continue

        # Check if this is a match arm pattern (followed by `=>` or `|`)
        # In a match arm, the pattern is followed by `=>` (single pattern)
        # or `|` (multiple patterns). In an expression, it's followed by
        # expression continuators like `,`, `;`, `)`, `}`, `.`, `::`, etc.
        # Note: `=>` is tokenized as `=` then `>`, so check both.
        if index + 3 < len(tokens):
            next_token = tokens[index + 3].text
            if next_token == "|":
                # Multiple patterns in match arm
                continue
            if next_token == "=" and index + 4 < len(tokens) and tokens[index + 4].text == ">":
                # Single pattern in match arm (`=>` tokenized as `=` `>`)
                continue

        # Found a forbidden construction in expression context
        constructions += 1
        findings.append(
            Finding(
                "V1",
                path,
                token.line,
                f"constructs `{variant}`, which has no wire member and maps to UNSPECIFIED",
            )
        )

    return findings, constructions


def evaluate(root):
    """Return (findings, files_scanned, constructions_inspected)."""
    files = []
    for glob_pattern in SOURCE_GLOBS:
        files.extend(glob.glob(os.path.join(root, glob_pattern), recursive=True))
    files = sorted(set(files))
    files = [path for path in files if not is_test_scaffolding(path)]
    if not files:
        raise GateError("no Rust sources under the scanned surface")

    findings, constructions = [], 0
    for path in files:
        relative = os.path.relpath(path, root).replace(os.sep, "/")
        found, cons = scan(relative, read_text(path))
        findings.extend(found)
        constructions += cons
    return findings, len(files), constructions


def main(argv=None):
    parser = argparse.ArgumentParser(
        description="Fail when production code constructs a wire-absent IndexingStatus."
    )
    parser.add_argument("--root", default=".", help="tree to evaluate (default: this one)")
    parser.add_argument("--quiet", action="store_true", help="findings only, no summary")
    arguments = parser.parse_args(argv)

    try:
        findings, files, constructions = evaluate(arguments.root)
    except GateError as error:
        print(f"check-status-vocabulary: {error}", file=sys.stderr)
        return EXIT_STRUCTURAL

    for finding in findings:
        print(finding.render())

    if not arguments.quiet:
        if findings:
            print(
                f"check-status-vocabulary: {len(findings)} finding(s) in {files} file(s) scanned "
                f"({constructions} construction(s) inspected)"
            )
        else:
            print(
                f"check-status-vocabulary: OK — {files} file(s) scanned, "
                f"{constructions} construction(s) inspected, 0 findings"
            )

    return EXIT_VIOLATION if findings else EXIT_OK


if __name__ == "__main__":
    sys.exit(main())

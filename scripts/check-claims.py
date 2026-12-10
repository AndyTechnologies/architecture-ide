#!/usr/bin/env python3
"""Resolved-claim gate: did a fact a document asserts change under the document?

Run:
    python3 scripts/check-claims.py                 # every claim's digest verified
    python3 scripts/check-claims.py --quiet         # no summary; findings are still printed
    python3 scripts/check-claims.py --root DIR      # evaluate a different tree (used by the tests)
    python3 scripts/check-claims.py --manifest FILE # read a different manifest (a temporary copy)

Exit codes: 0 = every claim still resolves to its recorded digest, 1 = at least one
claim went stale (or its `expects` no longer describes the fact), 2 = the manifest
cannot be parsed (including a `stated` entry that names a line) or a resolution cannot
run (a missing target file, an unknown resolution kind, a bounded command that fails).

This gate exists because twelve statements in this repository became false without
anybody editing the document that contained them (issue #77): `check-docs.py` verifies
`path:line` citations, not meaning, and it exited 0 on all twelve. A claim therefore
records the computable fact it resolves to, and the digest of that fact. The gate
recomputes the fact. If the fact moved, the claim is stale even when the document is
byte-identical to yesterday's.

What is verifiable (`resolves.kind`, and only these four)

  cargo-edge     Whether a crate's Cargo.toml declares a path dependency on another
                 crate. The manifest is parsed, never grepped, and all three
                 dependency tables count: a dev-dependency is still an edge.
  enum-members   The variants of a Rust enum, normalised and sorted.
  symbol-exists  Whether a fn/struct/enum/trait of that name is declared in a file.
  count          The stdout of a bounded command, normalised, with the exact command
                 recorded in the manifest so a reader can re-run it.

There is deliberately no `text-match` kind: a regex over prose resolves a resemblance,
not a fact, and that is the gate this one is meant to complement, not repeat.

What a claim records

  expects  the fact's canonical value, exactly as the resolution produces it
           (`absent`, `present: dependencies`, `6`, `2 variant(s): Alpha, Beta`, ...).
  digest   `sha256:` followed by the SHA-256 of `expects` as UTF-8. SHA-256 rather
           than BLAKE3 because this gate is stdlib-only: the algorithm is spelled out
           in every digest so a later switch is visible, not silent.

The digest is the record; `expects` is the same record made readable. A stale run
prints both digests, what the fact resolves to now, and where the claim is stated, and
then says plainly that the gate does not know which of the two moved: the fact may be
right and the document stale, or the code may have changed legitimately and the claim
should be re-pinned knowingly (S6). It marks; it never edits and never decides.

What it does not do (deliberately)

  It does not cover prose that resolves to no computable fact. It does not replace
  `check-docs.py`; the two are orthogonal (S5). It does not touch a document and it
  does not wire itself into CI (that is a separate task).
"""

import argparse
import hashlib
import re
import shlex
import subprocess
import sys
import tomllib
from pathlib import Path

EXIT_OK, EXIT_STALE, EXIT_STRUCTURAL = 0, 1, 2

DIGEST_PREFIX = "sha256:"
# `stated` names a document, never a line: a colon followed by a digit is a line, a
# range or a list of lines, and none of them can be a document path here.
STATED_LINE_SUFFIX = re.compile(r":\d")
DEPENDENCY_TABLES = {"dependencies", "dev-dependencies", "build-dependencies"}
KINDS = ("cargo-edge", "enum-members", "symbol-exists", "count")
CLAIM_KEYS = {"id", "stated", "asserts", "resolves", "expects", "digest"}
RESOLUTION_KEYS = {
    "cargo-edge": {"kind", "from", "to"},
    "enum-members": {"kind", "file", "name"},
    "symbol-exists": {"kind", "file", "name"},
    "count": {"kind", "command"},
}
COMMAND_TIMEOUT_SECONDS = 60


class GateError(Exception):
    """The manifest or a resolution cannot be evaluated."""


class Claim:
    def __init__(self, entry):
        self.id = entry["id"]
        self.stated = entry["stated"]
        self.asserts = entry["asserts"]
        self.resolves = entry["resolves"]
        self.expects = entry["expects"]
        self.digest = entry["digest"]

    @property
    def kind(self):
        return self.resolves["kind"]


class StaleClaim:
    def __init__(self, claim, current, current_digest, expects_moved):
        self.claim = claim
        self.current = current
        self.current_digest = current_digest
        self.expects_moved = expects_moved

    def render(self):
        claim = self.claim
        lines = []
        if self.expects_moved:
            lines.append(
                f"finding claim {claim.id}: inconsistent: the recorded digest matches "
                f"but `expects` does not describe the fact"
            )
        else:
            lines.append(
                f"finding claim {claim.id}: stale: the fact this claim resolves to "
                f"has changed"
            )
        lines.append(f"  stated: {', '.join(claim.stated)}")
        lines.append(f"  asserts: {claim.asserts}")
        lines.append(f"  recorded digest: {claim.digest}")
        lines.append(f"  current digest:  {self.current_digest}")
        lines.append(f"  recorded expects: {claim.expects!r}")
        lines.append(f"  now resolves to:  {self.current!r}")
        lines.append(
            "  the gate does not decide which moved: if the fact is right, re-pin the "
            "digest knowingly; if the document is right, fix the fact (S6)"
        )
        return "\n".join(lines)


def read_text(path):
    return path.read_text(encoding="utf-8", errors="replace")


def digest_of(value):
    return DIGEST_PREFIX + hashlib.sha256(value.encode("utf-8")).hexdigest()


def normalize_stdout(text):
    """Trailing whitespace per line, CRLF and leading/trailing blank lines dropped."""
    lines = text.replace("\r\n", "\n").replace("\r", "\n").split("\n")
    lines = [line.rstrip() for line in lines]
    while lines and not lines[0]:
        lines.pop(0)
    while lines and not lines[-1]:
        lines.pop()
    return "\n".join(lines)


def relative(root, path):
    try:
        return path.relative_to(root).as_posix()
    except ValueError:
        return str(path)


# -- resolution ---------------------------------------------------------------


def resolve_cargo_edge(root, claim, source, target):
    manifest = root / "crates" / source / "Cargo.toml"
    if not manifest.is_file():
        raise GateError(
            f"claim {claim.id!r}: {relative(root, manifest)}: file not found; "
            f"cannot resolve a cargo-edge from {source}"
        )
    try:
        parsed = tomllib.loads(read_text(manifest))
    except tomllib.TOMLDecodeError as error:
        raise GateError(
            f"claim {claim.id!r}: {relative(root, manifest)}: cannot parse Cargo.toml: "
            f"{error}"
        )
    found = sorted(
        section
        for section, table in dependency_tables(parsed)
        if is_path_edge(table.get(target))
    )
    if not found:
        return "absent"
    return "present: " + ", ".join(found)


def is_path_edge(entry):
    """A path dependency, or the workspace-inherited spelling of the same edge."""
    return isinstance(entry, dict) and (
        "path" in entry or entry.get("workspace") is True
    )


def dependency_tables(table, prefix=()):
    """Yield (label, table) for every dependency table, including target-specific ones."""
    for key, value in table.items():
        if not isinstance(value, dict):
            continue
        label = prefix + (key,)
        if key in DEPENDENCY_TABLES:
            yield ".".join(label), value
        else:
            yield from dependency_tables(value, label)


def find_enum_body(text, name):
    match = re.search(rf"\benum\s+{re.escape(name)}\b[^{{;]*\{{", text)
    if not match:
        return None
    opening = text.index("{", match.start())
    return braced_body(text, opening)


def braced_body(text, opening):
    depth = 0
    index = opening
    while index < len(text):
        index = skip_literal_or_comment(text, index)
        if index >= len(text):
            break
        character = text[index]
        if character == "{":
            depth += 1
        elif character == "}":
            depth -= 1
            if depth == 0:
                return text[opening + 1 : index]
        index += 1
    return None


def skip_literal_or_comment(text, index):
    """If a literal or comment starts at index, return the index after it."""
    if text.startswith("//", index):
        newline = text.find("\n", index)
        return len(text) if newline < 0 else newline
    if text.startswith("/*", index):
        end = text.find("*/", index + 2)
        return len(text) if end < 0 else end + 2
    if text[index] == '"':
        index += 1
        while index < len(text):
            if text[index] == "\\":
                index += 2
                continue
            if text[index] == '"':
                return index + 1
            index += 1
        return len(text)
    if text[index] == "'" and text[index + 2 : index + 3] == "'":
        return index + 3
    return index


def split_top_level(body, separator):
    parts, current, depth, index = [], [], 0, 0
    while index < len(body):
        skipped = skip_literal_or_comment(body, index)
        if skipped != index:
            current.append(body[index:skipped])
            index = skipped
            continue
        character = body[index]
        if character in "([{":
            depth += 1
        elif character in ")]}":
            depth -= 1
        elif character == separator and depth == 0:
            parts.append("".join(current))
            current = []
            index += 1
            continue
        current.append(character)
        index += 1
    parts.append("".join(current))
    return parts


def variant_name(segment):
    text = re.sub(r"/\*.*?\*/", " ", segment, flags=re.DOTALL)
    lines = [
        line
        for line in text.splitlines()
        if not line.strip().startswith(("//", "#"))
    ]
    text = " ".join(lines)
    text = re.sub(r"#!?\[[^\]]*\]", " ", text)
    match = re.match(r"\s*([A-Za-z_][A-Za-z0-9_]*)", text)
    return match.group(1) if match else None


def resolve_enum_members(root, claim, file, name):
    path = root / file
    if not path.is_file():
        raise GateError(
            f"claim {claim.id!r}: {file}: file not found; cannot read the variants of "
            f"enum {name}"
        )
    body = find_enum_body(read_text(path), name)
    if body is None:
        raise GateError(
            f"claim {claim.id!r}: {file}: no `enum {name}` declaration; cannot resolve "
            f"its variants"
        )
    names = sorted(
        variant for variant in (variant_name(part) for part in split_top_level(body, ","))
        if variant
    )
    return f"{len(names)} variant(s): " + ", ".join(names)


def resolve_symbol_exists(root, claim, file, name):
    path = root / file
    if not path.is_file():
        raise GateError(
            f"claim {claim.id!r}: {file}: file not found; cannot resolve symbol {name}"
        )
    pattern = re.compile(
        rf"^[ \t]*(?:pub(?:\([^)]*\))?[ \t]+)?"
        rf"(?:async[ \t]+)?(?:unsafe[ \t]+)?(?:const[ \t]+)?"
        rf"(?:fn|struct|enum|trait)[ \t]+{re.escape(name)}\b",
        re.MULTILINE,
    )
    return "present" if pattern.search(read_text(path)) else "absent"


def resolve_count(root, claim, command):
    if isinstance(command, str):
        argv = shlex.split(command)
    elif isinstance(command, list) and all(isinstance(part, str) for part in command):
        argv = list(command)
    else:
        raise GateError(
            f"claim {claim.id!r}: resolves.command must be a string or a list of strings"
        )
    if not argv:
        raise GateError(f"claim {claim.id!r}: resolves.command is empty")
    try:
        result = subprocess.run(
            argv,
            cwd=root,
            capture_output=True,
            text=True,
            timeout=COMMAND_TIMEOUT_SECONDS,
        )
    except FileNotFoundError:
        raise GateError(f"claim {claim.id!r}: command not found: {argv[0]}")
    except subprocess.TimeoutExpired:
        raise GateError(
            f"claim {claim.id!r}: command timed out after {COMMAND_TIMEOUT_SECONDS}s: "
            f"{command!r}"
        )
    if result.returncode != 0:
        stderr = normalize_stdout(result.stderr)
        raise GateError(
            f"claim {claim.id!r}: command exited {result.returncode}: {command!r}"
            + (f"; stderr: {stderr}" if stderr else "")
        )
    output = normalize_stdout(result.stdout)
    if not output:
        raise GateError(
            f"claim {claim.id!r}: command produced no stdout, so there is no fact to "
            f"digest: {command!r}"
        )
    return output


def resolve(root, claim):
    resolves = claim.resolves
    if claim.kind == "cargo-edge":
        return resolve_cargo_edge(root, claim, resolves["from"], resolves["to"])
    if claim.kind == "enum-members":
        return resolve_enum_members(root, claim, resolves["file"], resolves["name"])
    if claim.kind == "symbol-exists":
        return resolve_symbol_exists(root, claim, resolves["file"], resolves["name"])
    return resolve_count(root, claim, resolves["command"])


# -- manifest -----------------------------------------------------------------


def load_manifest(path):
    if not path.is_file():
        raise GateError(f"{path}: manifest not found")
    try:
        parsed = tomllib.loads(read_text(path))
    except tomllib.TOMLDecodeError as error:
        raise GateError(f"{path}: cannot parse TOML: {error}")
    entries = parsed.get("claim")
    if not isinstance(entries, list) or not entries:
        raise GateError(f"{path}: expected at least one [[claim]] entry")
    claims = []
    seen = set()
    for index, entry in enumerate(entries, 1):
        claim = validate_claim(entry, index)
        if claim.id in seen:
            raise GateError(f"{path}: claim {claim.id!r} is declared more than once")
        seen.add(claim.id)
        claims.append(claim)
    return claims


def validate_claim(entry, index):
    label = f"{index}"
    if not isinstance(entry, dict):
        raise GateError(f"claim #{label}: expected a table, found {type(entry).__name__}")
    missing = CLAIM_KEYS - entry.keys()
    if missing:
        raise GateError(f"claim #{label}: missing key(s): {', '.join(sorted(missing))}")
    unknown = entry.keys() - CLAIM_KEYS
    if unknown:
        raise GateError(f"claim #{label}: unknown key(s): {', '.join(sorted(unknown))}")
    claim_id = entry["id"]
    if not isinstance(claim_id, str) or not claim_id.strip():
        raise GateError(f"claim #{label}: `id` must be a non-empty string")
    label = f"{claim_id!r}"
    stated = entry["stated"]
    if (
        not isinstance(stated, list)
        or not stated
        or not all(isinstance(item, str) and item.strip() for item in stated)
    ):
        raise GateError(
            f"claim {label}: `stated` must be a non-empty list of paths; `stated` names "
            f"the document that asserts the claim, never a line"
        )
    for item in stated:
        if STATED_LINE_SUFFIX.search(item):
            raise GateError(
                f"claim {label}: `stated` entry {item!r} names a line, and `stated` "
                f"names a document and never a line: the digest already verifies the "
                f"content, and a line number rots every time the document above it "
                f"grows a paragraph"
            )
    if not isinstance(entry["asserts"], str) or not entry["asserts"].strip():
        raise GateError(f"claim {label}: `asserts` must be a non-empty string")
    if not isinstance(entry["expects"], str):
        raise GateError(f"claim {label}: `expects` must be a string")
    if not isinstance(entry["digest"], str):
        raise GateError(f"claim {label}: `digest` must be a string")
    validate_digest(entry["digest"], label)
    validate_resolution(entry["resolves"], label)
    return Claim(entry)


def validate_digest(digest, label):
    if not digest.startswith(DIGEST_PREFIX):
        raise GateError(f"claim {label}: `digest` must start with {DIGEST_PREFIX!r}")
    hex_part = digest[len(DIGEST_PREFIX) :]
    if len(hex_part) != 64 or not re.fullmatch(r"[0-9a-f]{64}", hex_part):
        raise GateError(
            f"claim {label}: `digest` must be {DIGEST_PREFIX} followed by 64 lowercase "
            f"hex characters"
        )


def validate_resolution(resolves, label):
    if not isinstance(resolves, dict):
        raise GateError(f"claim {label}: `resolves` must be a table")
    kind = resolves.get("kind")
    if kind not in KINDS:
        if kind == "text-match":
            raise GateError(
                f"claim {label}: resolves.kind \"text-match\" is not supported: a regex "
                f"over prose resolves a resemblance, not a fact (S2)"
            )
        raise GateError(
            f"claim {label}: resolves.kind {kind!r} is not one of the four supported "
            f"kinds: {', '.join(KINDS)}"
        )
    expected = RESOLUTION_KEYS[kind]
    missing = expected - resolves.keys()
    if missing:
        raise GateError(
            f"claim {label}: resolves is missing key(s) for {kind}: "
            f"{', '.join(sorted(missing))}"
        )
    unknown = resolves.keys() - expected
    if unknown:
        raise GateError(
            f"claim {label}: resolves has key(s) {', '.join(sorted(unknown))} that "
            f"{kind} does not accept"
        )
    for key in expected - {"kind"}:
        value = resolves[key]
        if kind == "count" and key == "command":
            if isinstance(value, str):
                valid = bool(value.strip())
            else:
                valid = (
                    isinstance(value, list)
                    and bool(value)
                    and all(isinstance(part, str) and part for part in value)
                )
            if not valid:
                raise GateError(
                    f"claim {label}: resolves.command must be a non-empty string or "
                    f"a non-empty list of non-empty strings"
                )
            continue
        if not isinstance(value, str) or not value.strip():
            raise GateError(
                f"claim {label}: resolves.{key} must be a non-empty string"
            )


def evaluate(root, claims):
    stale = []
    for claim in claims:
        current = resolve(root, claim)
        current_digest = digest_of(current)
        digest_matches = current_digest == claim.digest
        expects_matches = current == claim.expects
        if digest_matches and expects_matches:
            continue
        stale.append(
            StaleClaim(
                claim,
                current,
                current_digest,
                expects_moved=digest_matches and not expects_matches,
            )
        )
    return stale


def main(argv):
    parser = argparse.ArgumentParser(
        description="Fail when a computable claim a document records has gone stale "
        "(issue #77).",
    )
    parser.add_argument(
        "--root",
        default=str(Path(__file__).resolve().parent.parent),
        help="repository root the resolutions read from (default: the parent of scripts/)",
    )
    parser.add_argument(
        "--manifest",
        default=None,
        help="manifest to read (default: <root>/scripts/claims.toml)",
    )
    parser.add_argument(
        "--quiet",
        action="store_true",
        help="print no summary; findings are still printed",
    )
    args = parser.parse_args(argv)

    root = Path(args.root).resolve()
    manifest = Path(args.manifest).resolve() if args.manifest else root / "scripts" / "claims.toml"
    try:
        claims = load_manifest(manifest)
        stale = evaluate(root, claims)
    except GateError as error:
        print(f"check-claims: cannot evaluate the tree: {error}", file=sys.stderr)
        return EXIT_STRUCTURAL

    for finding in stale:
        print(finding.render())

    if stale:
        print(f"check-claims: {len(stale)} claim(s) stale; see the findings above")
        return EXIT_STALE

    if not args.quiet:
        print(
            f"check-claims: {len(claims)} claim(s) checked, {len(claims)} digest(s) "
            f"verified, 0 stale"
        )
        print("check-claims: OK")
    return EXIT_OK


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

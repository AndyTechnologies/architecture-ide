#!/usr/bin/env python3
"""Backfill the content hash of every citation that can carry one (issue #82, T2).

Run:
    python3 scripts/backfill-citation-hashes.py             # apply the backfill
    python3 scripts/backfill-citation-hashes.py --dry-run   # report, write nothing
    python3 scripts/backfill-citation-hashes.py --check     # exit 1 while work remains
    python3 scripts/backfill-citation-hashes.py --root DIR  # evaluate a different tree

Exit codes: 0 = nothing left to backfill (or applied and verified), 1 = `--check` found
citations still carrying no hash, 2 = the plan and the gate disagree, the tree changed
while the backfill was running, or the re-pin did not converge. 2 is never a finding
about the tree: it is a defect in this script, and it writes nothing further.

This is the one-shot migration of issue #82, T2: it appends `@sha256:<16 hex>` to
every citation that resolves, names at most 8 lines and carries no hash yet. After it
ran, `python3 scripts/check-docs.py --emit-citation-hashes` prints nothing and the gate
verifies 267 hashes instead of counting them as missing — the count on `95b7bb6`, where
the backfill landed; it is however many citations the gate can pin, so read it off the
run rather than from this sentence. Enforcement (a missing hash is a finding) is T3,
landed as `4cb6a9d`, and it is deliberately not this script's business: the gate is
what reports a citation carrying no hash, and this script is what writes it.

Why it imports the gate instead of hashing on its own

  The expectation a citation pins down and the expectation the gate checks have to be
  the same bytes. Two implementations of "the content a citation expects" drift
  silently, and the failure is invisible in the worst direction: the backfill writes a
  hash, the gate reports a finding, and the finding is the backfill's fault while
  looking like the document's. So this script imports `content_digest` — plus the
  document walk, the historical banner test, the fence tracking, the citation pattern,
  the line expansion and the pin threshold — from `scripts/check-docs.py`, and it
  fails closed if the two ever disagree: before writing, it compares its own plan
  token by token against the gate's own `unhashed` list — the list
  `--emit-citation-hashes` prints, obtained by calling `check_citations` instead of
  running the flag — and after writing it calls `check_citations` again and refuses to
  report success unless nothing is left carrying no hash, the verified count grew by
  exactly the number of hashes it wrote, and the number of findings did not grow.

  The cost of importing a hyphenated filename is importlib and a module name; the cost
  of the alternative (editing the gate to expose a "backfill for me" mode) is a gate
  that writes to the tree, which is worse.

Why it runs to a fixed point instead of once

  A citation's content is the line it points at, and the lines this script rewrites
  are lines of documents — which other documents cite. Writing a hash into
  `docs/bible/DECISIONS.md:36` changes that line, so a citation pointing at
  `DECISIONS.md:36` has to be pinned again to the new content, and so on. A single
  pass therefore invalidates its own hashes wherever the documentation cites a table
  row that quotes code (this tree does, at the register). The script repeats until the
  gate reports nothing stale, and refuses to guess when that does not converge.

  The re-pin is narrow by construction: it only revisits citations THIS RUN wrote. A
  hash that was already in the tree when the run started is never rewritten, however
  wrong it is — a pre-existing mismatch is a statement somebody has to read and
  decide about, and it is reported by the gate, not repaired here.

What it touches, and what it does not

  It appends a hash inside a citation token and changes nothing else: not a sentence,
  not a line break, not a citation of more than MAX_PINNED_LINES lines, not one that
  already carries a hash, not one inside a fenced block, not one in a historical
  document. A document is rewritten from a byte-exact split of its own text, so the
  content it did not touch is written back identical; a document is refused (and
  reported) when the rewrite could not be byte-exact — a line terminator Python's
  `splitlines()` breaks on and `split("\\n")` does not would renumber the gate without
  preserving the file.
"""

import argparse
import importlib.util
import re
import sys
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
GATE_PATH = SCRIPT_DIR / "check-docs.py"
GATE_MODULE_NAME = "check_docs_gate"

# The line breaks `str.splitlines()` treats as line boundaries and `str.split("\n")`
# does not. The gate numbers lines with splitlines(); this script rewrites with a
# byte-exact split-and-join on "\n", so a document containing one of these cannot be
# both numbered and preserved by this script, and it is refused instead of rewritten.
EXOTIC_LINE_BREAK = re.compile("[\r\x0b\x0c\x1c\x1d\x1e\x85\u2028\u2029]")

# How many times the re-pin may run before the script declares that it cannot settle.
# Every round only rewrites hashes this run wrote, so a real chain is short (this tree
# needs two); a chain that does not end means a cycle of documents citing each other's
# rewritten lines, and a cycle has no fixed point to write.
MAX_REPIN_ROUNDS = 10

EXIT_OK, EXIT_PENDING, EXIT_INCONSISTENT = 0, 1, 2

# The citation classes this script skips, in the order the report prints them. The
# label is the count column; the reason is what the reader needs to know to decide
# whether the class is a defect or the design (a region is the design).
SKIP_REASONS = (
    ("ambiguous", "the path does not start at a top-level entry of the tree, so the "
                  "gate cannot resolve it"),
    ("fenced", "inside a fenced code block, a transcript of a past measurement "
               "rather than a pointer"),
    ("dead-file", "the cited file does not exist"),
    ("dead-line", "the cited line does not exist"),
    ("region", "names more lines than the gate pins, so it is a region and not a "
               "content anchor"),
    ("hashed", "already carries a content hash"),
)


class BackfillError(Exception):
    """The tree or the plan cannot be applied as planned."""


def load_gate():
    """The gate module itself, so hashing and document walking are not re-implemented."""
    if not GATE_PATH.is_file():
        raise SystemExit(f"backfill: cannot find the gate at {GATE_PATH}")
    spec = importlib.util.spec_from_file_location(GATE_MODULE_NAME, GATE_PATH)
    if spec is None or spec.loader is None:
        raise SystemExit(f"backfill: cannot load the gate at {GATE_PATH}")
    module = importlib.util.module_from_spec(spec)
    # Importing a file writes bytecode next to it. This script must leave the tree
    # exactly as the plan says it will, and scripts/__pycache__/ is not part of it.
    previous = sys.dont_write_bytecode
    sys.dont_write_bytecode = True
    try:
        spec.loader.exec_module(module)
    finally:
        sys.dont_write_bytecode = previous
    return module


def read_strict(path):
    """The document's text, or None when it is not valid UTF-8.

    The gate reads with `errors="replace"` because a broken byte must not stop it from
    reporting; this script writes the file back, and a lossy decode followed by a
    write would replace the byte with U+FFFD. Refusing is the only safe answer.
    """
    try:
        return path.read_text(encoding="utf-8")
    except UnicodeDecodeError:
        return None


def split_for_rewrite(raw):
    """(lines, has_final_newline): the gate's line numbering with a byte-exact join.

    `join_for_rewrite(*split_for_rewrite(text)) == text` for every string, which is
    what lets this script promise it changes nothing outside the citation tokens.
    """
    has_final_newline = raw.endswith("\n")
    lines = raw.split("\n")
    if has_final_newline:
        lines.pop()
    return lines, has_final_newline


def join_for_rewrite(lines, has_final_newline):
    return "\n".join(lines) + ("\n" if has_final_newline else "")


def rewrite_line(line, replacements):
    """`line` with each (start, end) span in `replacements` replaced by its token."""
    pieces, cursor = [], 0
    for (start, end), token in replacements:
        pieces.append(line[cursor:start])
        pieces.append(token)
        cursor = end
    pieces.append(line[cursor:])
    return "".join(pieces)


def write_document(path, raw, new_lines):
    """Rewrite `path` with `new_lines` ({line number: text}) and nothing else changed."""
    lines, has_final_newline = split_for_rewrite(raw)
    for index, text in new_lines.items():
        lines[index - 1] = text
    path.write_text(join_for_rewrite(lines, has_final_newline), encoding="utf-8", newline="")


class Backfill:
    """The plan: which citation tokens to rewrite, and every class it left alone."""

    def __init__(self, gate):
        self.gate = gate
        self.edits = []  # (document, line number, the token to write) in gate order
        self.targets = []  # (document, the cited file, the lines it names) per edit
        self.rewritten = set()  # (document, line number) this plan rewrites
        self.writes = {}  # document -> (planned line count, {line number: new text})
        self.skipped = {label: 0 for label, _reason in SKIP_REASONS}
        self.historical = []  # documents the gate skips as historical
        self.refused = []  # (document, why a byte-exact rewrite is not possible)
        self.documents = 0  # documents walked
        # (document, line, occurrence of the citation on that line) -> (citation, hash
        # this run wrote). `occurrence` indexes every citation on the line, so a
        # later round finds the same one without re-deriving the plan.
        self.written = {}
        self.repinned = 0

    def skip(self, label):
        self.skipped[label] += 1

    def plan(self, root):
        """Round 0: the citations that carry no hash yet, in gate order."""
        gate = self.gate
        top_level = {entry.name for entry in root.iterdir()}
        for path, relative in gate.iter_documents(root):
            raw = read_strict(path)
            if raw is None:
                self.refused.append((relative, "not valid UTF-8, so a rewrite cannot be lossless"))
                continue
            if EXOTIC_LINE_BREAK.search(raw):
                self.refused.append((
                    relative,
                    "contains a line terminator the gate splits on and a byte-exact "
                    "rewrite would not preserve",
                ))
                continue
            lines, _has_final_newline = split_for_rewrite(raw)
            if gate.is_historical(lines):
                self.historical.append(relative)
                continue
            self.documents += 1
            pending = {}  # line number -> [(span, token)] on that line
            in_fence = False
            for index, line in enumerate(lines, 1):
                stripped = line.lstrip()
                if stripped.startswith("```") or stripped.startswith("~~~"):
                    in_fence = not in_fence
                    continue
                if in_fence:
                    if gate.CITATION.search(line):
                        self.skip("fenced")
                    continue
                replacements = []
                for occurrence, match in enumerate(gate.CITATION.finditer(line)):
                    planned = self.classify(root, top_level, match)
                    if planned is None:
                        continue
                    digest, referenced = planned
                    token = f"{match.group(0)}{gate.HASH_PREFIX}{digest}"
                    replacements.append((match.span(), token))
                    self.edits.append((relative, index, token))
                    self.targets.append((relative, match.group(1), referenced))
                    self.written[(relative, index, occurrence)] = (match.group(0), digest)
                if replacements:
                    pending[index] = replacements
            if pending:
                self.rewritten.update((relative, index) for index in pending)
                self.writes[relative] = (
                    len(lines),
                    {
                        index: rewrite_line(lines[index - 1], replacements)
                        for index, replacements in pending.items()
                    },
                )

    def classify(self, root, top_level, match):
        """(the digest to write, the lines the citation names), or None after counting why not."""
        gate = self.gate
        target_path, numbers, declared = match.group(1), match.group(2), match.group(3)
        if target_path.split("/")[0] not in top_level:
            self.skip("ambiguous")
            return None
        target = root / target_path
        if not target.is_file():
            self.skip("dead-file")
            return None
        target_lines = gate.read_text(target).splitlines()
        total = len(target_lines)
        referenced = gate.parse_line_tokens(numbers)
        if any(not 1 <= number <= total for number in referenced):
            self.skip("dead-line")
            return None
        if len(referenced) > gate.MAX_PINNED_LINES:
            self.skip("region")
            return None
        if declared is not None:
            # A hash the gate cannot compare is a finding for a human, not something
            # this script overwrites: the citation already claims an expectation.
            self.skip("hashed")
            return None
        digest = gate.content_digest(target_lines, referenced)
        return digest, referenced

    def apply_plan(self, root):
        """Write round 0's plan. `--dry-run` and `--check` never get here."""
        for relative, (planned_count, new_lines) in self.writes.items():
            path = root / relative
            raw = read_strict(path)
            if raw is None:
                raise BackfillError(f"{relative}: became unreadable while applying")
            lines, _has_final_newline = split_for_rewrite(raw)
            if len(lines) != planned_count:
                raise BackfillError(
                    f"{relative}: has {len(lines)} line(s) now, {planned_count} when "
                    f"planned; the tree changed while the backfill was running"
                )
            write_document(path, raw, new_lines)

    def repin(self, root):
        """Re-pin every hash this run wrote whose cited content it then changed.

        Returns how many hashes this round rewrote. A citation is revisited only when
        `self.written` says this run put the hash there, so a hash that predates the
        run is never repaired here.
        """
        pending = {}  # document -> {line number: [(span of the hash, new hash)]}
        for (relative, lineno, occurrence) in sorted(self.written):
            citation, declared = self.written[(relative, lineno, occurrence)]
            path = root / relative
            raw = read_strict(path)
            if raw is None:
                raise BackfillError(f"{relative}: became unreadable while re-pinning")
            lines, _has_final_newline = split_for_rewrite(raw)
            matches = list(self.gate.CITATION.finditer(lines[lineno - 1]))
            if occurrence >= len(matches):
                raise BackfillError(
                    f"{relative}:{lineno}: the citation this run pinned is gone from "
                    f"that line; the tree changed while the backfill was running"
                )
            match = matches[occurrence]
            written = f"{citation}{self.gate.HASH_PREFIX}{declared}"
            if match.group(0) != written:
                raise BackfillError(
                    f"{relative}:{lineno}: expected the citation this run wrote "
                    f"(`{written}`), found `{match.group(0)}`; the tree changed while "
                    f"the backfill was running"
                )
            target = root / match.group(1)
            target_lines = self.gate.read_text(target).splitlines()
            referenced = self.gate.parse_line_tokens(match.group(2))
            digest = self.gate.content_digest(target_lines, referenced)
            if digest == declared:
                continue
            pending.setdefault(relative, {}).setdefault(lineno, []).append(
                (match.span(3), digest)
            )
            self.written[(relative, lineno, occurrence)] = (citation, digest)
            self.repinned += 1
        for relative, lines in pending.items():
            path = root / relative
            raw = read_strict(path)
            if raw is None:
                raise BackfillError(f"{relative}: became unreadable while re-pinning")
            current, _has_final_newline = split_for_rewrite(raw)
            write_document(
                path, raw, {lineno: rewrite_line(current[lineno - 1], spans)
                            for lineno, spans in lines.items()}
            )
        return sum(len(spans) for lines in pending.values() for spans in lines.values())

    def report(self, applied, repin_rounds):
        if applied:
            print(f"backfill: wrote {len(self.edits)} citation hash(es) into "
                  f"{len(self.writes)} document(s)")
            if self.repinned:
                print(f"backfill:   re-pinned {self.repinned} of them, in {repin_rounds} "
                      f"extra round(s): a citation whose cited line is a line this "
                      f"backfill itself rewrites cannot be pinned in one pass")
        else:
            print(f"backfill: would write {len(self.edits)} citation hash(es) into "
                  f"{len(self.writes) if self.edits else 0} document(s)")
        print(f"backfill: walked {self.documents} current document(s)")
        counts = ", ".join(f"{count} {label}" for label, count in self.skipped.items())
        print(f"backfill:   skipped: {sum(self.skipped.values())} citation(s): {counts}")
        for label, reason in SKIP_REASONS:
            if self.skipped[label]:
                print(f"backfill:     {label}: {reason}")
        print(f"backfill:   not walked: {len(self.historical)} historical document(s) "
              f"(their citations are dead on purpose)")
        for document in self.historical:
            print(f"backfill:     historical: {document}")
        for document, reason in self.refused:
            print(f"backfill: refused: {document}: {reason}")

    def will_need_repinning(self, root):
        """The edits whose cited line this plan rewrites, so a second pass follows."""
        count = 0
        for _document, target_path, referenced in self.targets:
            if any((target_path, number) in self.rewritten for number in referenced):
                count += 1
        return count


def compare_with_gate(backfill, emitted):
    """Why the plan is not the gate's own emit list, or None when they agree.

    The plan is derived by walking the tree the way the gate walks it, but "the way the
    gate walks it" is a claim about this script, not about the gate.
    `--emit-citation-hashes` builds the same strings from the gate's own state, so
    comparing the two turns that claim into a check, over the whole tree, in order.
    """
    planned = [token for _document, _line, token in backfill.edits]
    if planned == emitted:
        return None
    for index, (mine, theirs) in enumerate(zip(planned, emitted), 1):
        if mine != theirs:
            return (
                f"at token {index} of {len(emitted)} the backfill plans "
                f"{mine!r} and the gate emits {theirs!r}"
            )
    extra = (planned[len(emitted):] or emitted[len(planned):])[0]
    return (
        f"the backfill plans {len(planned)} token(s) and the gate emits "
        f"{len(emitted)}; the extra one is {extra!r}"
    )


def main(argv):
    parser = argparse.ArgumentParser(
        description=(
            "Append the content hash (@sha256:<16 hex>) to every citation that "
            "resolves, names at most 8 lines and carries none yet (issue #82, T2)."
        ),
    )
    parser.add_argument(
        "--root",
        default=str(SCRIPT_DIR.parent),
        help="repository root to backfill (default: the parent of scripts/)",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="report what would be written and write nothing",
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help=(
            "report, write nothing, and exit 1 while any citation that could carry a "
            "hash still carries none; the post-backfill guard"
        ),
    )
    args = parser.parse_args(argv)

    root = Path(args.root).resolve()
    if not root.is_dir():
        print(f"backfill: cannot evaluate the tree: {root} is not a directory", file=sys.stderr)
        return EXIT_INCONSISTENT

    gate = load_gate()
    backfill = Backfill(gate)
    try:
        backfill.plan(root)
        before = gate.check_citations(root)
    except (gate.GateError, ValueError) as error:
        print(f"backfill: cannot evaluate the tree: {error}", file=sys.stderr)
        return EXIT_INCONSISTENT

    mismatch = compare_with_gate(backfill, list(before.unhashed))
    if mismatch is not None:
        print(
            "backfill: refusing to write: this script and the gate disagree about "
            f"what a citation expects ({mismatch}). That is a defect in the backfill, "
            "not in the tree: it would otherwise write a hash the gate then reports "
            "as wrong.",
            file=sys.stderr,
        )
        return EXIT_INCONSISTENT

    if args.dry_run or args.check or not backfill.edits:
        backfill.report(applied=False, repin_rounds=0)
        if not backfill.edits:
            print("backfill: nothing left to backfill")
            return EXIT_OK
        deferred = backfill.will_need_repinning(root)
        if deferred:
            print(f"backfill: {deferred} of them point at a line this plan rewrites, so "
                  f"they are pinned again after the write; a dry run cannot show the "
                  f"final hash of those")
        if args.check:
            print(f"backfill: {len(backfill.edits)} citation(s) still carry no hash")
            return EXIT_PENDING
        return EXIT_OK

    try:
        backfill.apply_plan(root)
        rounds = 0
        while backfill.repin(root):
            rounds += 1
            if rounds > MAX_REPIN_ROUNDS:
                raise BackfillError(
                    f"the re-pin still finds stale hashes after {MAX_REPIN_ROUNDS} "
                    f"round(s); a chain of documents citing each other's rewritten "
                    f"lines has no fixed point, so the backfill will not guess one"
                )
    except (BackfillError, OSError) as error:
        print(f"backfill: cannot apply the plan: {error}", file=sys.stderr)
        return EXIT_INCONSISTENT

    backfill.report(applied=True, repin_rounds=rounds)
    after = gate.check_citations(root)
    expected_pinned = before.pinned + len(backfill.edits)
    problems = []
    if after.unhashed:
        problems.append(
            f"{len(after.unhashed)} citation(s) still carry no hash after the backfill; "
            f"the first is {after.unhashed[0]!r}"
        )
    if after.pinned != expected_pinned:
        problems.append(
            f"the gate verifies {after.pinned} hash(es) and the backfill wrote "
            f"{len(backfill.edits)} on top of {before.pinned}: {expected_pinned} expected"
        )
    if len(after.violations) > len(before.violations):
        problems.append(
            f"the gate reports {len(after.violations)} finding(s) after the backfill "
            f"and {len(before.violations)} before it; the first is "
            f"{after.violations[0].render()!r}"
        )
    if problems:
        for problem in problems:
            print(f"backfill: {problem}", file=sys.stderr)
        print(
            "backfill: the written hashes are not what the gate verifies; revert this "
            "run and fix the backfill before applying it again",
            file=sys.stderr,
        )
        return EXIT_INCONSISTENT
    print(
        f"backfill: verified: the gate now checks {after.pinned} content hash(es) "
        f"({len(after.unhashed)} carrying none) with {len(after.violations)} finding(s)"
    )
    return EXIT_OK


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

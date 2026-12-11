#!/usr/bin/env python3
"""Document-consistency gate: does the documentation contradict itself?

Run:
    python3 scripts/check-docs.py                # C1, C2 and C3 enforced
    python3 scripts/check-docs.py --report-c3    # C1 + C2 enforced, C3 reported only (opt-out)
    python3 scripts/check-docs.py --quiet        # no summary; findings and marked citations only
    python3 scripts/check-docs.py --root DIR     # evaluate a different tree (used by the tests)
    python3 scripts/check-docs.py --emit-citation-hashes   # print the content hash of
                                                 # every citation that carries none
                                                 # yet; diagnostics go to stderr

Exit codes: 0 = no enforced violation, 1 = at least one violation, 2 = the gate could
not evaluate the tree (a document changed shape; fix the parser, do not relax it).

This runs in CI — the `docs` job of .github/workflows/ci.yml — and by hand before a
PR that touches documentation (docs/WAY-OF-WORKING.md, section 8). CI is the
enforcement; the hand run is the backstop, and its pasted output tells the reviewer
what the branch said at that moment, not what CI will say when it finishes.

What it checks

  C1  Status parity between docs/bible/DECISIONS.md and docs/bible/decisions/*.md.
      Only in the one-to-one id range: the register itself declares that from ADR-030
      onward a tracked ADR file and its register row share the identifier one to one,
      and that the older file-backed ADRs 001..007 cover several register rows each.
      Below that boundary the numbering differs, so the gate skips those rows and
      files and reports how many it skipped and why instead of inventing a mapping.
      The parenthesised date is not part of the status; text after an em dash is prose.

  C2  Register integrity: no duplicated identifier in the register's id column, and
      inside the one-to-one range every ADR file has a row and every row has a file.

  C3  `path:line` citations in current (non-historical) documents name an existing
      file and an existing line.  A document is historical when a blockquote banner in
      its first 40 lines has a bold lead-in starting with "Historical" or "Partially
      historical"; those documents cite dead paths on purpose and are skipped, with a
      count in the output.  Only repository-root-relative citations are checkable: a
      citation whose first path segment is not a top-level entry of the tree is
      counted as ambiguous and not checked, and citations inside fenced code blocks
      are transcripts of past measurements, not pointers.
      C3 is ENFORCED by default.  A document may quote a path that is deliberately not
      in this tree (a repository it describes but never vendored, a generated file) by
      ending the citing line with the marker
          <!-- check-docs: intentional-dead-citation -->
      The marker is visible, not silent: every marked citation is printed on its own
      line on every run, and a marker is only meaningful on a line that would otherwise
      be a finding, so a marker covering nothing is itself a finding.  A marker is
      refused when the cited file still exists: a wrong line number in a live file is a
      rotted pointer to fix, not a quotation to keep (see check_citations).
      `--report-c3` is the explicit opt-out, for a tree in the middle of a migration; it
      prints the same findings and exits 0.  `--enforce-c3` is gone on purpose: enforced
      is now the default, and a flag that only restated the default would be a second
      way to say the same thing.

      A citation may pin down what it expects to find, in the citation itself:
          path:line@sha256:<16 hex>
      The gate hashes the live line and compares.  The hash lives inside the citation
      and not in a sidecar, so the reader of the sentence sees what the citation
      expects (issue #82, S3).  Algorithm sha256 from hashlib, 16 hex characters,
      matching scripts/claims.toml (S4).  Normalisation strips trailing whitespace
      from the line and NOTHING else, so a reformat counts as a change: that is a
      decision someone has to make.

      The two failures are separate, and the reader needs to tell them apart (S2):
        - the line does not exist: a dead citation, what C3 has always reported;
        - the line exists with different content: the finding prints the expected
          hash, the hash the line has now, and the line as it reads now, because the
          reader has to decide whether the sentence or the citation is wrong.
      A citation that names several lines (`path:12-14,36`) names 12, 13, 14 and 36.
      Up to 8 lines it is pinned as one block: the hash covers those lines, each
      normalised, joined by a newline in citation order, and a single-line citation is
      the one-line case of the same function.  Above 8 lines it is NOT pinned and NOT
      emitted: a range that large is a region, not a content anchor, and a hash over it
      would fire on every edit anywhere inside it — and the answer to a tripwire that
      always fires is to re-pin it mechanically without reading it, which is the
      appearance of verification and none of it.  A range citation is therefore a
      weaker claim than a line citation, and the gate says so instead of pretending:
      the run counts those citations as their own class, with the files they live in,
      so the number is visible and cannot be mistaken for coverage.  A declared hash on
      a citation above the threshold is a finding, because the gate cannot verify it and
      will not appear to.  The citations naming 51 lines or more are candidates to be
      rewritten into precise citations: a documentation task, not this gate's, and the
      summary is how they are found.
      A citation without `@sha256:` is a finding (issue #82, S7 and T3): the citation
      names a file that exists and lines that exist, so the gate can pin it, and a
      citation it can pin and does not verify is the hole the hash exists to close.
      The finding prints the exact token to write in its place, which is the token
      `--emit-citation-hashes` emits.  A citation the gate cannot pin is NOT this
      finding, and keeps the class it already had: a dead file or a dead line (its own
      finding), an ambiguous path, a fenced transcript, a historical document, and a
      citation above the threshold below.  Those are counted instead, and the summary
      still prints how many citations carry no hash, so a tree part-way through the
      migration shows its remaining work and the same number as this finding.
      `--report-c3` opts this finding out along with the rest of C3; nothing else does.

      `--emit-citation-hashes` prints, one per line on stdout, every citation that
      resolves and carries no hash, with the hash of what it finds now appended: that
      is how the backfill is applied, and it is the same function that verifies, so an
      emitted hash and a checked hash cannot disagree.  It is not a mode that relaxes
      anything: findings still print (on stderr, so stdout stays a clean patch to
      apply), the summary is suppressed, and the exit code still reports every finding
      — including the one each emitted citation now raises, so a tree still to be
      backfilled exits 1 while printing the patch that fixes it.  A flag that printed
      and exited 0 would be `--report-c3`, which already exists.

What it does not check (deliberately; extending this gate needs owner approval, issue #44)

  Prose claims; a document that declares itself a proposal while other documents cite
  it as binding; a document that asserts something about the repository state (a file
  "not on main", a branch, a merge); dates written from an author date instead of the
  merge; open issues that describe an older tree.  A gate over documents cannot decide
  those from the tree: it would need a way to mark prose claims, and the marker this
  gate has covers dead citations only.
"""

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path

REGISTER = "docs/bible/DECISIONS.md"
DECISIONS_DIR = "docs/bible/decisions"

TABLE_HEADER = "| ID | Decision | Status | Consequence |"
CONVENTION = re.compile(
    r"From (ADR-\d+) onward a tracked ADR file and its register row share the same "
    r"identifier one to one"
)
ADR_FILE = re.compile(r"^(ADR-(\d+))-[^/]+\.md$")
ADR_ID = re.compile(r"^ADR-(\d+)$")
STATUS_LINE = re.compile(r"^- \*\*Status:\*\* (\S.*)$")
DATE_PAREN = re.compile(r"\([^)]*\d{4}-\d{2}-\d{2}[^)]*\)")
HISTORICAL_BANNER = re.compile(r"^>\s*\*\*(?:partially historical|historical)\b", re.IGNORECASE)
CITATION = re.compile(
    r"([A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.-]+)+):(\d+(?:\s*[,-]\s*\d+)*)"
    r"(?:@sha256:([0-9A-Za-z]*))?"
)
MARKER_LINE = re.compile(r"<!--\s*check-docs:\s*intentional-dead-citation\s*-->\s*$")

HASH_PREFIX = "@sha256:"
HASH_LENGTH = 16
HASH_SHAPE = re.compile(r"[0-9a-f]{%d}" % HASH_LENGTH)
# A citation naming more lines than this is a region, not a content anchor, and is not
# pinned: see the threshold paragraph of the module docstring.
MAX_PINNED_LINES = 8

BANNER_SCAN_LINES = 40
SKIP_DIRS = {
    ".git", ".atl", ".codegraph", ".github", "node_modules", "target", "dist", "build",
}

EXIT_OK, EXIT_VIOLATION, EXIT_STRUCTURAL = 0, 1, 2


class GateError(Exception):
    """The tree does not have the shape this gate knows how to evaluate."""


class Violation:
    def __init__(self, check, location, expected=None, found=None, message=None):
        self.check = check
        self.location = location
        self.expected = expected
        self.found = found
        self.message = message

    def render(self):
        if self.message is not None:
            return f"{self.check}: {self.location}: {self.message}"
        return f'{self.check}: {self.location}: expected {self.expected}, found {self.found}'


def normalize_status(text):
    """Compare status text only: drop prose after an em dash and the date in parentheses."""
    status = text.split(" \u2014 ")[0]
    status = DATE_PAREN.sub("", status)
    return " ".join(status.split())


def read_text(path):
    return path.read_text(encoding="utf-8", errors="replace")


def parse_register(root):
    """Return (rows, boundary): rows are (id, status, lineno), boundary is the ADR number."""
    path = root / REGISTER
    if not path.is_file():
        raise GateError(f"{REGISTER}: not found")
    lines = read_text(path).splitlines()

    header = None
    for index, line in enumerate(lines):
        if line.strip() == TABLE_HEADER:
            header = index
            break
    if header is None:
        raise GateError(
            f"{REGISTER}: no decisions table whose header is exactly "
            f"'{TABLE_HEADER}'; the gate cannot find the id and status columns"
        )

    separator = lines[header + 1].strip() if header + 1 < len(lines) else ""
    if not re.fullmatch(r"\|(\s*-+\s*\|)+", separator):
        raise GateError(f"{REGISTER}:{header + 2}: the table separator row is missing")

    rows = []
    for index in range(header + 2, len(lines)):
        line = lines[index]
        if not line.strip().startswith("|"):
            break
        cells = [cell.strip() for cell in line.strip().strip("|").split("|")]
        if len(cells) != 4:
            raise GateError(
                f"{REGISTER}:{index + 1}: expected 4 table cells like the header, "
                f"found {len(cells)}"
            )
        rows.append((cells[0], cells[2], index + 1))
    if not rows:
        raise GateError(f"{REGISTER}:{header + 1}: the decisions table has no rows")

    boundary = None
    for line in lines:
        match = CONVENTION.search(line)
        if match:
            boundary = match.group(1)
            break
    if boundary is None:
        raise GateError(
            f"{REGISTER}: no 'Register convention:' sentence declaring the one-to-one "
            f"boundary; the gate cannot tell which rows map one to one to ADR files"
        )
    return rows, boundary, int(boundary.split("-")[1])


def parse_adr_files(root):
    """Return {id: (relative path, lineno, status, number)} for tracked ADR records."""
    directory = root / DECISIONS_DIR
    if not directory.is_dir():
        raise GateError(f"{DECISIONS_DIR}/: not found")
    files = {}
    for path in sorted(directory.glob("*.md")):
        match = ADR_FILE.match(path.name)
        if not match:
            continue  # ADR-TEMPLATE.md and other non-record files carry no id
        relative = f"{DECISIONS_DIR}/{path.name}"
        lines = read_text(path).splitlines()
        for index, line in enumerate(lines[:BANNER_SCAN_LINES], 1):
            status = STATUS_LINE.match(line)
            if status:
                files[match.group(1)] = (relative, index, status.group(1), int(match.group(2)))
                break
        else:
            raise GateError(
                f"{relative}: no '- **Status:** <status>' line in the first "
                f"{BANNER_SCAN_LINES} lines"
            )
    return files


def check_parity(rows, files, boundary, boundary_number):
    violations, skipped_rows, skipped_files = [], 0, 0
    for adr_id, (path, lineno, status, number) in files.items():
        if number < boundary_number:
            skipped_files += 1
            continue
        row = next((row for row in rows if row[0] == adr_id), None)
        if row is None:
            continue  # C2 reports the missing row
        row_status, row_lineno = normalize_status(row[1]), row[2]
        file_status = normalize_status(status)
        if row_status != file_status:
            violations.append(
                Violation(
                    "C1",
                    f"{REGISTER}:{row_lineno} and {path}:{lineno}",
                    f'status "{file_status}" (the ADR file)',
                    f'status "{row_status}" (the register row)',
                )
            )
    for row in rows:
        match = ADR_ID.match(row[0])
        if match and int(match.group(1)) < boundary_number:
            skipped_rows += 1
    skip_note = (
        f"{skipped_rows} register row(s) and {skipped_files} ADR file(s) below "
        f"{boundary} are not compared: the register numbers those rows differently "
        f"from their files, so status parity is not defined for them (AGENTS.md "
        f"section 2.3)"
    )
    return violations, skip_note


def check_integrity(rows, files, boundary_number):
    violations = []
    seen = {}
    for adr_id, _status, lineno in rows:
        if adr_id in seen:
            violations.append(
                Violation(
                    "C2",
                    f"{REGISTER}:{seen[adr_id]} and {REGISTER}:{lineno}",
                    "one unique identifier",
                    f'duplicate id "{adr_id}"',
                )
            )
        else:
            seen[adr_id] = lineno

    for adr_id, (path, lineno, _status, number) in files.items():
        if number < boundary_number:
            continue
        if adr_id not in seen:
            violations.append(
                Violation(
                    "C2",
                    f"{path}:{lineno}",
                    f"a row for {adr_id} in {REGISTER}",
                    "no register row",
                )
            )
    for adr_id, _status, lineno in rows:
        match = ADR_ID.match(adr_id)
        if not match or int(match.group(1)) < boundary_number:
            continue
        if adr_id not in files:
            violations.append(
                Violation(
                    "C2",
                    f"{REGISTER}:{lineno}",
                    f"an ADR file for {adr_id} in {DECISIONS_DIR}/",
                    "no ADR file",
                )
            )
    return violations


def iter_documents(root):
    for path in sorted(root.rglob("*.md")):
        relative = path.relative_to(root)
        if any(part in SKIP_DIRS or part.startswith(".") for part in relative.parts[:-1]):
            continue
        yield path, relative.as_posix()


def is_historical(lines):
    return any(HISTORICAL_BANNER.match(line) for line in lines[:BANNER_SCAN_LINES])


def content_digest(lines, numbers):
    """The 16-hex sha256 of the content a citation expects to find.

    The content is the cited lines, each with trailing whitespace stripped and nothing
    else, joined by a newline in the order the citation names them.  A single-line
    citation is therefore the plain case: the hash of that one line.  `numbers` is the
    expanded citation (see parse_line_tokens), never its range endpoints: hashing the
    endpoints of `1-27` would verify two lines and claim to have verified 27.
    """
    content = "\n".join(lines[number - 1].rstrip() for number in numbers)
    return hashlib.sha256(content.encode("utf-8")).hexdigest()[:HASH_LENGTH]


def hash_shape_error(value):
    """Return why `value` cannot be a content hash, or None when it is one.

    A hash that does not parse must be reported, never dropped: a citation whose hash
    is silently ignored is a citation that verifies nothing while looking pinned.
    """
    if HASH_SHAPE.fullmatch(value):
        return None
    return (
        f"the citation's content hash is not {HASH_LENGTH} lowercase hex characters "
        f"(sha256), so the gate cannot compare it; found {json.dumps(value, ensure_ascii=False)}"
    )


def describe_contents(contents):
    """The live content of the cited lines, quoted so spacing and emptiness are visible."""
    shown = " / ".join(json.dumps(text, ensure_ascii=False) for text in contents)
    if len(contents) == 1:
        return f"the line now reads {shown}"
    return f"the lines now read {shown}"


def parse_line_tokens(text):
    """'3' / '6,431' / '1-27' / '22-29,36' -> the lines themselves.

    A range is expanded, not reduced to its endpoints: the number of lines a citation
    names is what decides whether it is a content anchor or a region, and what the
    content hash covers.  A descending range ('27-1') keeps its two endpoints, so the
    out-of-range check still reports a pointer that cannot be followed.
    """
    numbers = []
    for token in re.split(r"\s*,\s*", text.strip()):
        parts = [part.strip() for part in token.split("-")]
        for part in parts:
            if not part.isdigit():
                raise ValueError(f"unparseable line reference {token!r}")
        if len(parts) == 2 and int(parts[0]) <= int(parts[1]):
            numbers.extend(range(int(parts[0]), int(parts[1]) + 1))
        else:
            numbers.extend(int(part) for part in parts)
    return numbers


class CitationReport:
    """What check_citations found, so main can print it without a seven-field tuple."""

    def __init__(self):
        self.violations = []
        self.marked = []  # (document:line, citation) of deliberate quotations
        self.unhashed = []  # pinned-able citations with no hash yet: emitted, and a finding each
        self.pinned = 0  # hashes compared against the live content
        self.unpinned_by_document = {}  # document -> citations too large to pin
        self.resolved = 0
        self.historical_docs = 0
        self.ambiguous = 0
        self.fenced = 0

    def skip_note(self):
        return (
            f"{self.historical_docs} historical document(s) not checked (their citations "
            f"are dead on purpose), {self.ambiguous} ambiguous citation(s) not checked "
            f"(path does not start at a top-level entry), {self.fenced} citation(s) inside "
            f"fenced blocks ignored"
        )

    def unpinned_count(self):
        return sum(self.unpinned_by_document.values())

    def unpinned_note(self):
        total = self.unpinned_count()
        if not total:
            return "none"
        by_file = ", ".join(
            f"{document}: {count}" for document, count in self.unpinned_by_document.items()
        )
        return (
            f"{total} citation(s) in {len(self.unpinned_by_document)} file(s), a region "
            f"rather than a content anchor, so not pinned and not emitted; by file: {by_file}"
        )


def check_citations(root):
    """Return a CitationReport for the citations of the current (non-historical) documents.

    A line may end with MARKER to record that a dead citation on it is a deliberate
    quotation of a path that is not in this tree.  The marker is deliberately NOT
    honoured when the cited file exists but the line does not: a live file is the
    current contract, so an out-of-range line is a pointer that rotted and the reader
    would follow it into the wrong place.  Allowing a marker there would turn the gate
    into a silencer for exactly the defects it exists to catch, and a document could
    accumulate markers instead of fixing its citations.  Missing files are different:
    there is nothing in the tree to point at, so the line can only be a record of
    something that was never here.

    A citation may also carry `@sha256:<16 hex>`: the hash of the content it expects
    to find, in the citation itself (issue #82).  The report's `unhashed` list is what
    `--emit-citation-hashes` prints, so the hash the backfill writes is produced by the
    same function that verifies it, and since S7 a citation in that list is also a
    finding: the citation can be pinned, it carries no hash, so nothing checks what it
    points at.  A citation above MAX_PINNED_LINES is classified instead of pinned: its
    hash, if it has one, cannot be verified and is reported.
    """
    report = CitationReport()
    top_level = {entry.name for entry in root.iterdir()}
    for path, relative in iter_documents(root):
        lines = read_text(path).splitlines()
        if is_historical(lines):
            report.historical_docs += 1
            continue
        in_fence = False
        for index, line in enumerate(lines, 1):
            stripped = line.lstrip()
            if stripped.startswith("```") or stripped.startswith("~~~"):
                in_fence = not in_fence
                continue
            if in_fence:
                if CITATION.search(line):
                    report.fenced += 1
                continue
            location = f"{relative}:{index}"
            # (citation, violation, may be marked as a deliberate quotation): True when a
            # marker on this line may cover it, False when it is a defect on a live
            # line that refuses the marker, None when it is neither.  A citation with no
            # hash is None and not False: it says nothing about whether the path is
            # dead, so it is reported whatever the line says about the marker instead of
            # being read as a refusal of it.
            line_findings = []
            for match in CITATION.finditer(line):
                target_path, numbers, declared = match.group(1), match.group(2), match.group(3)
                # The citation exactly as the document writes it, hash included: the
                # reader has to be able to find the text the finding is about.
                citation = match.group(0)
                if target_path.split("/")[0] not in top_level:
                    report.ambiguous += 1
                    continue
                target = root / target_path
                if not target.is_file():
                    line_findings.append(
                        (
                            citation,
                            Violation(
                                "C3",
                                location,
                                message=(
                                    "the document cites a file that does not exist; "
                                    f"citation: `{citation}`"
                                ),
                            ),
                            True,
                        )
                    )
                    continue
                target_lines = read_text(target).splitlines()
                total = len(target_lines)
                report.resolved += 1
                referenced = parse_line_tokens(numbers)
                out_of_range = [number for number in referenced if not 1 <= number <= total]
                if out_of_range:
                    line_findings.append(
                        (
                            citation,
                            Violation(
                                "C3",
                                location,
                                message=(
                                    "the document cites a line that does not exist; "
                                    f"the file has {total} line(s); "
                                    f"citation: `{citation}`"
                                ),
                            ),
                            False,
                        )
                    )
                    continue
                if len(referenced) > MAX_PINNED_LINES:
                    # A region, not an anchor: pinning it would fire on every edit
                    # anywhere inside it, and a tripwire that always fires is re-pinned
                    # mechanically without being read.  Counted, never verified, never
                    # emitted, and a declared hash here is reported rather than dropped.
                    report.unpinned_by_document[relative] = (
                        report.unpinned_by_document.get(relative, 0) + 1
                    )
                    if declared is not None:
                        line_findings.append(
                            (
                                citation,
                                Violation(
                                    "C3",
                                    location,
                                    message=(
                                        f"the citation carries a content hash but names "
                                        f"{len(referenced)} lines; the gate pins at most "
                                        f"{MAX_PINNED_LINES} lines and will not appear to "
                                        f"verify this one; citation: `{citation}`"
                                    ),
                                ),
                                False,
                            )
                        )
                    continue
                actual = content_digest(target_lines, referenced)
                if declared is None:
                    # S7 (issue #82, T3): a citation this gate can pin and that carries
                    # no hash is a finding.  "Can pin" is not a second classification:
                    # it is exactly the citations that reach this line, after the
                    # dead-file, dead-line, historical, ambiguous, fenced and
                    # MAX_PINNED_LINES checks above have claimed their own classes.
                    # Those keep being counted under their own class instead of being
                    # asked for a hash the gate would never compare: a region is not a
                    # content anchor, a fenced transcript is not a pointer, and an
                    # ambiguous or dead citation has no line to hash.  Printing the
                    # replacement in the finding is the same string
                    # `--emit-citation-hashes` prints, so what the reader is told to
                    # write is what the gate accepts.
                    pinned = f"{citation}{HASH_PREFIX}{actual}"
                    report.unhashed.append(pinned)
                    line_findings.append(
                        (
                            citation,
                            Violation(
                                "C3",
                                location,
                                message=(
                                    "the citation carries no content hash, so nothing "
                                    f"checks what it points at; write `{pinned}`, or "
                                    "run scripts/backfill-citation-hashes.py; "
                                    f"citation: `{citation}`"
                                ),
                            ),
                            None,
                        )
                    )
                    continue
                shape = hash_shape_error(declared)
                if shape is not None:
                    line_findings.append(
                        (
                            citation,
                            Violation(
                                "C3",
                                location,
                                message=f"{shape}; citation: `{citation}`",
                            ),
                            False,
                        )
                    )
                    continue
                report.pinned += 1
                if declared == actual:
                    continue
                contents = [target_lines[number - 1].rstrip() for number in referenced]
                line_findings.append(
                    (
                        citation,
                        Violation(
                            "C3",
                            location,
                            message=(
                                "the cited content changed; "
                                f"expected sha256 {declared}, found sha256 {actual}, "
                                f"{describe_contents(contents)}; "
                                f"citation: `{citation}`"
                            ),
                        ),
                        False,
                    )
                )
            if MARKER_LINE.search(line):
                # The marker is decided by the findings that say something about the
                # path being dead: coverable dead files, and the live-line defects that
                # refuse it.  A missing hash is neither, so it cannot turn a marker on a
                # live line into an honoured one, nor be hidden by one.
                deciding = [entry for entry in line_findings if entry[2] is not None]
                if not deciding:
                    report.violations.append(
                        Violation(
                            "C3",
                            location,
                            message=(
                                "the deliberate-quotation marker covers no dead citation; "
                                "remove the marker or fix the citation"
                            ),
                        )
                    )
                    report.violations.extend(
                        violation
                        for _citation, violation, may_be_marked in line_findings
                        if may_be_marked is None
                    )
                    continue
                refused = False
                for citation, violation, may_be_marked in deciding:
                    if may_be_marked:
                        report.marked.append((location, citation))
                    else:
                        report.violations.append(violation)
                        refused = True
                if refused:
                    report.violations.append(
                        Violation(
                            "C3",
                            location,
                            message=(
                                "the deliberate-quotation marker is refused because the "
                                "cited file exists; a wrong line number in a live file "
                                "is a defect to fix, not a quotation to keep"
                            ),
                        )
                    )
                report.violations.extend(
                    violation
                    for _citation, violation, may_be_marked in line_findings
                    if may_be_marked is None
                )
                continue
            report.violations.extend(
                violation for _citation, violation, _markable in line_findings
            )
    return report


def main(argv):
    parser = argparse.ArgumentParser(
        description="Fail when documentation contradicts itself (issue #44).",
    )
    parser.add_argument(
        "--root",
        default=str(Path(__file__).resolve().parent.parent),
        help="repository root to evaluate (default: the parent of scripts/)",
    )
    parser.add_argument(
        "--report-c3",
        action="store_true",
        help=(
            "report C3 findings (dead citations and citations carrying no content "
            "hash) without failing (explicit opt-out)"
        ),
    )
    parser.add_argument(
        "--quiet",
        action="store_true",
        help="print no summary; violations and findings are still printed",
    )
    parser.add_argument(
        "--emit-citation-hashes",
        action="store_true",
        help=(
            "print, one per line on stdout, every resolved `path:line` citation that "
            "carries no content hash yet, with the hash of the content it finds now "
            "appended (@sha256:...); the strings are ready to be applied as the "
            "backfill. Findings and the summary go to stderr, so stdout stays "
            "applyable, and the exit code still reports every finding — including "
            "the one each emitted citation raises now that a missing hash is a "
            "finding: this is not a way to ignore one"
        ),
    )
    args = parser.parse_args(argv)

    # In emit mode stdout carries only citations, so the output can be applied as-is.
    report = sys.stderr if args.emit_citation_hashes else sys.stdout

    root = Path(args.root).resolve()
    try:
        rows, boundary, boundary_number = parse_register(root)
        files = parse_adr_files(root)
        parity, parity_skip = check_parity(rows, files, boundary, boundary_number)
        integrity = check_integrity(rows, files, boundary_number)
        citations = check_citations(root)
    except GateError as error:
        print(f"check-docs: cannot evaluate the tree: {error}", file=sys.stderr)
        return EXIT_STRUCTURAL

    findings = parity + integrity + citations.violations
    for violation in findings:
        print(f"finding {violation.render()}", file=report)
    for location, citation in citations.marked:
        print(
            f"marked C3: {location}: deliberate quotation of a path that is not in "
            f"this tree: `{citation}`",
            file=report,
        )
    if args.emit_citation_hashes:
        for emitted in citations.unhashed:
            print(emitted)

    enforced = parity + integrity + ([] if args.report_c3 else citations.violations)
    c3_mode = "report mode (--report-c3)" if args.report_c3 else "enforced"

    if not args.quiet and not args.emit_citation_hashes:
        compared = sum(1 for entry in files.values() if entry[3] >= boundary_number)
        print(f"check-docs: C1 status parity: {compared} ADR file(s) compared, "
              f"{len(parity)} violation(s)")
        print(f"check-docs:   skipped: {parity_skip}")
        print(f"check-docs: C2 register integrity: {len(rows)} row(s), {len(files)} ADR "
              f"file(s), {len(integrity)} violation(s)")
        print(f"check-docs: C3 citations: {citations.resolved} citation(s) resolved, "
              f"{citations.pinned} with a content hash verified, "
              f"{len(citations.unhashed)} carrying no hash yet, "
              f"{citations.unpinned_count()} too large to pin, "
              f"{len(citations.violations)} finding(s), "
              f"{len(citations.marked)} marked deliberate citation(s), {c3_mode}")
        print(f"check-docs:   skipped: {citations.skip_note()}")
        print(f"check-docs:   not pinned (more than {MAX_PINNED_LINES} lines): "
              f"{citations.unpinned_note()}")

    if enforced:
        print(f"check-docs: {len(enforced)} violation(s); see the findings above", file=report)
        return EXIT_VIOLATION
    if citations.violations and args.report_c3:
        print(f"check-docs: {len(citations.violations)} C3 finding(s) above are not "
              f"enforced because --report-c3 was passed", file=report)
    if not args.quiet and not args.emit_citation_hashes:
        print("check-docs: OK")
    return EXIT_OK


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

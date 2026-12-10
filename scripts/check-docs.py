#!/usr/bin/env python3
"""Document-consistency gate: does the documentation contradict itself?

Run:
    python3 scripts/check-docs.py                # C1, C2 and C3 enforced
    python3 scripts/check-docs.py --report-c3    # C1 + C2 enforced, C3 reported only (opt-out)
    python3 scripts/check-docs.py --quiet        # no summary; findings and marked citations only
    python3 scripts/check-docs.py --root DIR     # evaluate a different tree (used by the tests)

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

What it does not check (deliberately; extending this gate needs owner approval, issue #44)

  Prose claims; a document that declares itself a proposal while other documents cite
  it as binding; a document that asserts something about the repository state (a file
  "not on main", a branch, a merge); dates written from an author date instead of the
  merge; open issues that describe an older tree.  A gate over documents cannot decide
  those from the tree: it would need a way to mark prose claims, and the marker this
  gate has covers dead citations only.
"""

import argparse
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
CITATION = re.compile(r"([A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.-]+)+):(\d+(?:\s*[,-]\s*\d+)*)")
MARKER_LINE = re.compile(r"<!--\s*check-docs:\s*intentional-dead-citation\s*-->\s*$")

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


def parse_line_tokens(text):
    """'3' / '6,431' / '1-27' / '22-29' -> [3] / [6, 431] / [1, 27] / [22, 29]."""
    numbers = []
    for token in re.split(r"\s*,\s*", text.strip()):
        parts = [part.strip() for part in token.split("-")]
        for part in parts:
            if not part.isdigit():
                raise ValueError(f"unparseable line reference {token!r}")
            numbers.append(int(part))
    return numbers


def check_citations(root):
    """Return (violations, skip note, resolved count, marked citations).

    A line may end with MARKER to record that a dead citation on it is a deliberate
    quotation of a path that is not in this tree.  The marker is deliberately NOT
    honoured when the cited file exists but the line does not: a live file is the
    current contract, so an out-of-range line is a pointer that rotted and the reader
    would follow it into the wrong place.  Allowing a marker there would turn the gate
    into a silencer for exactly the defects it exists to catch, and a document could
    accumulate markers instead of fixing its citations.  Missing files are different:
    there is nothing in the tree to point at, so the line can only be a record of
    something that was never here.
    """
    violations, marked, historical_docs, ambiguous, fenced = [], [], 0, 0, 0
    top_level = {entry.name for entry in root.iterdir()}
    checked = 0
    for path, relative in iter_documents(root):
        lines = read_text(path).splitlines()
        if is_historical(lines):
            historical_docs += 1
            continue
        in_fence = False
        for index, line in enumerate(lines, 1):
            stripped = line.lstrip()
            if stripped.startswith("```") or stripped.startswith("~~~"):
                in_fence = not in_fence
                continue
            if in_fence:
                if CITATION.search(line):
                    fenced += 1
                continue
            location = f"{relative}:{index}"
            # (citation, violation, may be marked as a deliberate quotation)
            line_findings = []
            for match in CITATION.finditer(line):
                target_path, numbers = match.group(1), match.group(2)
                if target_path.split("/")[0] not in top_level:
                    ambiguous += 1
                    continue
                citation = f"{target_path}:{numbers}"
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
                total = len(read_text(target).splitlines())
                checked += 1
                out_of_range = [n for n in parse_line_tokens(numbers) if not 1 <= n <= total]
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
            if MARKER_LINE.search(line):
                if not line_findings:
                    violations.append(
                        Violation(
                            "C3",
                            location,
                            message=(
                                "the deliberate-quotation marker covers no dead citation; "
                                "remove the marker or fix the citation"
                            ),
                        )
                    )
                    continue
                refused = False
                for citation, violation, may_be_marked in line_findings:
                    if may_be_marked:
                        marked.append((location, citation))
                    else:
                        violations.append(violation)
                        refused = True
                if refused:
                    violations.append(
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
                continue
            violations.extend(violation for _citation, violation, _markable in line_findings)
    skip_note = (
        f"{historical_docs} historical document(s) not checked (their citations are dead "
        f"on purpose), {ambiguous} ambiguous citation(s) not checked (path does not start "
        f"at a top-level entry), {fenced} citation(s) inside fenced blocks ignored"
    )
    return violations, skip_note, checked, marked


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
        help="report dead `path:line` citations without failing (explicit opt-out)",
    )
    parser.add_argument(
        "--quiet",
        action="store_true",
        help="print no summary; violations and findings are still printed",
    )
    args = parser.parse_args(argv)

    root = Path(args.root).resolve()
    try:
        rows, boundary, boundary_number = parse_register(root)
        files = parse_adr_files(root)
        parity, parity_skip = check_parity(rows, files, boundary, boundary_number)
        integrity = check_integrity(rows, files, boundary_number)
        citations, citation_skip, citations_checked, marked = check_citations(root)
    except GateError as error:
        print(f"check-docs: cannot evaluate the tree: {error}", file=sys.stderr)
        return EXIT_STRUCTURAL

    findings = parity + integrity + citations
    for violation in findings:
        print(f"finding {violation.render()}")
    for location, citation in marked:
        print(
            f"marked C3: {location}: deliberate quotation of a path that is not in "
            f"this tree: `{citation}`"
        )

    enforced = parity + integrity + ([] if args.report_c3 else citations)
    c3_mode = "report mode (--report-c3)" if args.report_c3 else "enforced"

    if not args.quiet:
        compared = sum(1 for entry in files.values() if entry[3] >= boundary_number)
        print(f"check-docs: C1 status parity: {compared} ADR file(s) compared, "
              f"{len(parity)} violation(s)")
        print(f"check-docs:   skipped: {parity_skip}")
        print(f"check-docs: C2 register integrity: {len(rows)} row(s), {len(files)} ADR "
              f"file(s), {len(integrity)} violation(s)")
        print(f"check-docs: C3 citations: {citations_checked} citation(s) resolved, "
              f"{len(citations)} finding(s), {len(marked)} marked deliberate "
              f"citation(s), {c3_mode}")
        print(f"check-docs:   skipped: {citation_skip}")

    if enforced:
        print(f"check-docs: {len(enforced)} violation(s); see the findings above")
        return EXIT_VIOLATION
    if citations and args.report_c3:
        print(f"check-docs: {len(citations)} C3 finding(s) above are not enforced because "
              f"--report-c3 was passed")
    if not args.quiet:
        print("check-docs: OK")
    return EXIT_OK


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

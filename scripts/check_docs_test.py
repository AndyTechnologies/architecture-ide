#!/usr/bin/env python3
"""Behaviour tests for scripts/check-docs.py (issue #44).

Run: python3 scripts/check_docs_test.py

Every test builds a throw-away tree in a fresh system temporary directory, runs the
gate through its command line (never its internals) and asserts the observable
effects: exit code, the exact discrepancy text, and that a failing run leaves the
tree untouched.  The temporary directory is removed in teardown.
"""

import hashlib
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "check-docs.py"

REGISTER = "docs/bible/DECISIONS.md"
DECISIONS = "docs/bible/decisions"

CONVENTION = (
    "**Register convention:** this register owns the ADR sequence. From ADR-030 "
    "onward a tracked ADR file and its register row share the same identifier one "
    "to one, while the older file-backed ADRs 001..007 each cover several register "
    "rows."
)


def register_text(*rows, convention=CONVENTION):
    body = [
        "# Architecture Decision Register",
        "",
        "| ID | Decision | Status | Consequence |",
        "|---|---|---|---|",
    ]
    body += [f"| {adr_id} | A decision | {status} | Consequence. |" for adr_id, status in rows]
    if convention:
        body += ["", convention]
    return "\n".join(body) + "\n"


def digest(text):
    """sha256 of the expected content, 16 hex characters (issue #82).

    Deliberately does not normalise: a test that wants trailing whitespace ignored
    writes the stripped content here and the whitespace into the fixture file.
    """
    return hashlib.sha256(text.encode("utf-8")).hexdigest()[:16]


def adr_text(status, banner=None):
    lines = []
    if banner:
        lines += [banner, ""]
    lines += ["# An ADR", "", f"- **Status:** {status}", "", "Body.", ""]
    return "\n".join(lines) + "\n"


class GateTest(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp(prefix="check-docs-"))
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)

    # -- helpers ---------------------------------------------------------------

    def write(self, rel, text):
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path

    def run_gate(self, *args):
        return subprocess.run(
            [sys.executable, str(SCRIPT), "--root", str(self.root), *args],
            capture_output=True,
            text=True,
            timeout=120,
        )

    def snapshot(self):
        return {
            str(p.relative_to(self.root)): p.read_bytes()
            for p in sorted(self.root.rglob("*"))
            if p.is_file()
        }

    def assertNoWrites(self, before):
        self.assertEqual(before, self.snapshot(), "the gate must never modify the tree")

    # -- C1: register/ADR status parity ---------------------------------------

    def test_c1_passes_when_statuses_agree_ignoring_the_date(self):
        self.write(REGISTER, register_text(("ADR-031", "Accepted with amendments (2026-12-08)")))
        self.write(
            f"{DECISIONS}/ADR-031-slug.md",
            adr_text("Accepted with amendments (2026-12-08) — the server half is implemented"),
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertNotIn("\nfinding ", "\n" + result.stdout)

    def test_c1_fails_and_names_register_line_file_line_expected_and_found(self):
        self.write(REGISTER, register_text(("ADR-031", "Proposed")))
        self.write(f"{DECISIONS}/ADR-031-slug.md", adr_text("Accepted with amendments (2026-12-08)"))
        before = self.snapshot()
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        out = result.stdout
        self.assertRegex(out, rf"{re.escape(REGISTER)}:\d+")
        self.assertRegex(out, rf"{re.escape(DECISIONS)}/ADR-031-slug\.md:\d+")
        self.assertIn('expected status "Accepted with amendments" (the ADR file)', out)
        self.assertIn('found status "Proposed" (the register row)', out)
        self.assertNoWrites(before)

    def test_c1_skips_the_rows_the_register_numbers_differently(self):
        # ADR-001 has a file, but below the one-to-one boundary parity is not defined.
        self.write(
            REGISTER,
            register_text(
                ("ADR-001", "Proposed"),
                ("ADR-030", "Accepted (2026-12-08)"),
            ),
        )
        self.write(f"{DECISIONS}/ADR-001-slug.md", adr_text("Accepted"))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertRegex(result.stdout, r"skip.*1 register row\(s\) and 1 ADR file\(s\) below ADR-030")

    # -- C2: register integrity ------------------------------------------------

    def test_c2_fails_on_a_duplicate_identifier(self):
        self.write(
            REGISTER,
            register_text(("ADR-030", "Accepted (2026-12-08)"), ("ADR-030", "Accepted (2026-12-08)")),
        )
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        before = self.snapshot()
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn('duplicate id "ADR-030"', result.stdout)
        self.assertRegex(result.stdout, rf"{re.escape(REGISTER)}:\d+.*{re.escape(REGISTER)}:\d+")
        self.assertNoWrites(before)

    def test_c2_fails_when_an_adr_file_has_no_register_row(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write(f"{DECISIONS}/ADR-035-slug.md", adr_text("Proposed"))
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("ADR-035", result.stdout)
        self.assertIn("no register row", result.stdout)

    def test_c2_fails_when_a_register_row_has_no_adr_file(self):
        self.write(
            REGISTER,
            register_text(("ADR-030", "Accepted (2026-12-08)"), ("ADR-035", "Proposed")),
        )
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertRegex(result.stdout, rf"ADR-035.*no ADR file")

    def test_c2_ignores_the_adr_template_and_older_file_backed_adrs(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write(f"{DECISIONS}/ADR-TEMPLATE.md", adr_text("Proposed | Accepted"))
        self.write(f"{DECISIONS}/ADR-001-slug.md", adr_text("Accepted"))
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    # -- C3: file:line citations ----------------------------------------------

    def test_c3_fails_by_default_on_a_dead_line_in_an_existing_file(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", "one\ntwo\nthree\n")
        # The resolving citation carries the hash of what it finds, so the only defect
        # on the line is the dead one: a pinned citation is not what this test reports.
        self.write(
            "docs/CURRENT.md",
            f"See `crates/demo/src/lib.rs:3@sha256:{digest('three')}` and "
            "`crates/demo/src/lib.rs:99`.\n",
        )
        before = self.snapshot()
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("docs/CURRENT.md:1", result.stdout)
        self.assertIn(
            "the document cites a line that does not exist; the file has 3 line(s); "
            "citation: `crates/demo/src/lib.rs:99`",
            result.stdout,
        )
        self.assertIn("1 with a content hash verified", result.stdout)
        self.assertNotIn("crates/demo/src/lib.rs:3`", result.stdout)
        self.assertNoWrites(before)

    def test_c3_names_a_missing_file_distinctly_and_still_fails_by_default(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("docs/CURRENT.md", "See `docs/GONE.md:12`.\n")
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn(
            "the document cites a file that does not exist; citation: `docs/GONE.md:12`",
            result.stdout,
        )
        self.assertNotIn("line(s)", result.stdout)

    def test_c3_report_c3_is_the_explicit_opt_out(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("docs/CURRENT.md", "See `docs/GONE.md:12`.\n")
        result = self.run_gate("--report-c3")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("docs/GONE.md:12", result.stdout)
        self.assertIn("report mode (--report-c3)", result.stdout)
        self.assertIn("not enforced because --report-c3 was passed", result.stdout)

    def test_c3_passes_when_every_citation_resolves(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", "one\ntwo\nthree\n")
        self.write(
            "docs/CURRENT.md",
            "See `crates/demo/src/lib.rs:2,3@sha256:"
            f"{digest('two\nthree')}` and `:1-3`.\n",
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("1 with a content hash verified", result.stdout)

    def test_c3_skips_documents_that_declare_themselves_historical(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write(
            "docs/OLD.md",
            "> **Historical document** — it records the pre-split tree.\n\n"
            "See `docs/GONE.md:12` and `crates/nowhere/src/lib.rs:7`.\n",
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertRegex(result.stdout, r"1 historical document")
    def test_c3_skips_partially_historical_documents(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write(
            "docs/PART.md",
            "> **Partially historical: the product contract still stands; §7 transport does not.**\n\n"
            "See `crates/nowhere/src/lib.rs:7`.\n",
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_c3_ignores_citations_inside_fenced_blocks(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write(
            "docs/TRANSCRIPT.md",
            "A transcript of a past measurement:\n\n```text\n$ grep -rn foo\nsrc/lib.rs:50\n```\n",
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    # -- C3: the deliberate-quotation marker -----------------------------------

    MARKER = "<!-- check-docs: intentional-dead-citation -->"

    def test_c3_marker_does_not_cover_a_content_mismatch(self):
        # The marker means "the target does not exist on purpose"; a hash means "the
        # target exists and must say this".  A changed line is a defect to fix, so the
        # marker cannot silence it.
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", "one\nTWO\n")
        self.write(
            "docs/CURRENT.md",
            f"See `crates/demo/src/lib.rs:2@sha256:{digest('two')}`. {self.MARKER}\n",
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("the cited content changed", result.stdout)
        self.assertIn(
            "the deliberate-quotation marker is refused because the cited file exists",
            result.stdout,
        )
        self.assertNotIn("marked C3:", result.stdout)

    def test_c3_marker_allows_a_quotation_of_a_path_that_is_not_in_the_tree(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", "one\n")
        self.write(
            "docs/OLD.md",
            f"The spike read `crates/codegraph/src/graph/codegraph.rs:85`. {self.MARKER}\n",
        )
        before = self.snapshot()
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn(
            "marked C3: docs/OLD.md:1: deliberate quotation of a path that is not in "
            "this tree: `crates/codegraph/src/graph/codegraph.rs:85`",
            result.stdout,
        )
        self.assertIn("1 marked deliberate citation(s)", result.stdout)
        self.assertNoWrites(before)

    def test_c3_marker_is_printed_on_every_run_even_with_quiet(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", "one\n")
        self.write(
            "docs/OLD.md",
            f"The spike read `crates/codegraph/src/graph/codegraph.rs:85`. {self.MARKER}\n",
        )
        result = self.run_gate("--quiet")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("marked C3: docs/OLD.md:1", result.stdout)
        self.assertNotIn("check-docs: C1 status parity", result.stdout)

    def test_c3_unmarked_dead_citation_still_fails_when_another_line_is_marked(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", "one\n")
        self.write(
            "docs/MARKED.md",
            f"See `crates/codegraph/src/graph/codegraph.rs:85`. {self.MARKER}\n",
        )
        self.write("docs/PLAIN.md", "See `crates/codegraph/src/graph/codegraph.rs:85`.\n")
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("marked C3: docs/MARKED.md:1", result.stdout)
        self.assertIn("finding C3: docs/PLAIN.md:1", result.stdout)
        self.assertIn(
            "the document cites a file that does not exist; "
            "citation: `crates/codegraph/src/graph/codegraph.rs:85`",
            result.stdout,
        )

    def test_c3_unused_marker_is_a_finding(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", "one\ntwo\n")
        self.write(
            "docs/CURRENT.md",
            f"See `crates/demo/src/lib.rs:2`. {self.MARKER}\n",
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn(
            "the deliberate-quotation marker covers no dead citation; "
            "remove the marker or fix the citation",
            result.stdout,
        )

    def test_c3_marker_cannot_cover_a_dead_line_in_a_file_that_exists(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", "one\ntwo\n")
        self.write(
            "docs/CURRENT.md",
            f"See `crates/demo/src/lib.rs:9`. {self.MARKER}\n",
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("the document cites a line that does not exist", result.stdout)
        self.assertIn(
            "the deliberate-quotation marker is refused because the cited file exists; "
            "a wrong line number in a live file is a defect to fix, not a quotation to keep",
            result.stdout,
        )

    # -- C3: the content hash (issue #82, S1-S5, S7) ---------------------------

    def test_c3_hash_matching_the_line_content_passes(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", "one\ntwo\nthree\n")
        self.write(
            "docs/CURRENT.md",
            f"See `crates/demo/src/lib.rs:2@sha256:{digest('two')}`.\n",
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(result.stderr, "")
        self.assertIn("1 with a content hash verified", result.stdout)

    def test_c3_hash_mismatch_names_expected_found_and_the_line_as_it_reads_now(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        # The citation expects "two"; the line now says something else, and exists.
        declared = digest("two")
        self.write("crates/demo/src/lib.rs", "one\nTWO\nthree\n")
        self.write(
            "docs/CURRENT.md",
            f"See `crates/demo/src/lib.rs:2@sha256:{declared}`.\n",
        )
        before = self.snapshot()
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        out = result.stdout
        self.assertIn("finding C3: docs/CURRENT.md:1", out)
        self.assertIn(f"expected sha256 {declared}", out)
        self.assertIn(f"found sha256 {digest('TWO')}", out)
        self.assertIn('the line now reads "TWO"', out)
        self.assertIn(f"citation: `crates/demo/src/lib.rs:2@sha256:{declared}`", out)
        self.assertNotIn("does not exist", out)
        self.assertNoWrites(before)

    def test_c3_hash_on_a_line_that_does_not_exist_is_a_dead_citation(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", "one\ntwo\n")
        self.write(
            "docs/CURRENT.md",
            f"See `crates/demo/src/lib.rs:9@sha256:{digest('three')}`.\n",
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn(
            "the document cites a line that does not exist; the file has 2 line(s); "
            "citation: `crates/demo/src/lib.rs:9@sha256:" + digest("three") + "`",
            result.stdout,
        )
        self.assertNotIn("content changed", result.stdout)

    def test_c3_a_shifted_hash_is_a_content_mismatch_not_a_dead_citation(self):
        # The case the hash exists for (issue #82, L2): lines were inserted above, so
        # the citation still resolves and now points at content the hash does not
        # expect.  It is not a dead citation and must not be reported as one.
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        declared = digest("two")
        self.write("crates/demo/src/lib.rs", "zero\none\ntwo\n")
        self.write(
            "docs/CURRENT.md",
            f"See `crates/demo/src/lib.rs:2@sha256:{declared}`.\n",
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn(f"expected sha256 {declared}", result.stdout)
        self.assertIn(f"found sha256 {digest('one')}", result.stdout)
        self.assertIn('the line now reads "one"', result.stdout)
        self.assertNotIn("does not exist", result.stdout)

    # -- C3: enforcement of the hash (issue #82, S7 and T3) --------------------

    def test_c3_a_citation_without_a_hash_is_a_finding(self):
        # S7: after the backfill, a citation the gate can pin and that carries no hash
        # is a finding, and the finding says which string to write.
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", "one\ntwo\nthree\n")
        self.write(
            "docs/CURRENT.md",
            "See `crates/demo/src/lib.rs:2` and `crates/demo/src/lib.rs:3`.\n",
        )
        before = self.snapshot()
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        out = result.stdout
        self.assertIn("finding C3: docs/CURRENT.md:1", out)
        self.assertIn(
            "the citation carries no content hash, so nothing checks what it points "
            f"at; write `crates/demo/src/lib.rs:2@sha256:{digest('two')}`"
            ", or run scripts/backfill-citation-hashes.py; "
            "citation: `crates/demo/src/lib.rs:2`",
            out,
        )
        self.assertIn(f"write `crates/demo/src/lib.rs:3@sha256:{digest('three')}`", out)
        self.assertIn("0 with a content hash verified", out)
        self.assertIn("2 carrying no hash yet", out)
        self.assertIn("2 finding(s)", out)
        self.assertNotIn("does not exist", out)
        self.assertNotIn("content changed", out)
        self.assertNoWrites(before)

    def test_c3_report_c3_opts_out_of_the_missing_hash_finding(self):
        # --report-c3 stays the explicit opt-out: it reports and leaves the exit code
        # alone, for this finding like the others.
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", "one\ntwo\n")
        self.write("docs/CURRENT.md", "See `crates/demo/src/lib.rs:2`.\n")
        result = self.run_gate("--report-c3")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("carries no content hash", result.stdout)
        self.assertIn("report mode (--report-c3)", result.stdout)
        self.assertIn("not enforced because --report-c3 was passed", result.stdout)

    def test_c3_a_citation_the_gate_cannot_pin_is_not_a_missing_hash_finding(self):
        # The qualifier S7 depends on: only a citation the gate can pin is a finding.
        # A region, an ambiguous path, a fenced transcript and a historical document
        # keep the class the gate already gives them, so the new rule cannot fire on
        # them and the tree stays green.
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", self.lines(12))
        self.write(
            "docs/CURRENT.md",
            "See `crates/demo/src/lib.rs:1-9` and `../elsewhere/src/lib.rs:3`.\n\n"
            "A transcript:\n\n```text\n$ grep -n two\ncrates/demo/src/lib.rs:10\n```\n",
        )
        self.write(
            "docs/OLD.md",
            "> **Historical document** — it records the pre-split tree.\n\n"
            "It read `crates/demo/src/lib.rs:11`.\n",
        )
        before = self.snapshot()
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("0 carrying no hash yet", result.stdout)
        self.assertIn("1 too large to pin", result.stdout)
        self.assertIn("1 ambiguous citation(s)", result.stdout)
        self.assertIn("1 historical document(s)", result.stdout)
        self.assertNotIn("carries no content hash", result.stdout)
        self.assertNoWrites(before)

    def test_c3_hash_ignores_trailing_whitespace_only(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", "one\ntwo   \t\nthree\n")
        self.write(
            "docs/CURRENT.md",
            f"See `crates/demo/src/lib.rs:2@sha256:{digest('two')}`.\n",
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_c3_a_reformat_counts_as_a_change(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        # One space became two: trailing whitespace is ignored, nothing else is.
        self.write("crates/demo/src/lib.rs", "a  b\n")
        self.write(
            "docs/CURRENT.md",
            f"See `crates/demo/src/lib.rs:1@sha256:{digest('a b')}`.\n",
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn('the line now reads "a  b"', result.stdout)

    def test_c3_a_malformed_hash_is_a_shape_error_not_silently_ignored(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", "one\n")
        self.write(
            "docs/CURRENT.md",
            "See `crates/demo/src/lib.rs:1@sha256:deadbeef` and "
            "`crates/demo/src/lib.rs:1@sha256:notahexadecimalhash` and "
            "`crates/demo/src/lib.rs:1@sha256:`.\n",
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        out = result.stdout
        self.assertIn("finding C3: docs/CURRENT.md:1", out)
        self.assertEqual(out.count("is not 16 lowercase hex characters"), 3, out)
        self.assertIn('found "deadbeef"', out)
        self.assertIn('found "notahexadecimalhash"', out)
        self.assertIn('found ""', out)
        self.assertNotIn("content changed", out)
        self.assertNotIn("does not exist", out)

    def test_c3_hash_of_a_multi_line_citation_covers_the_block(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", "one\ntwo\nthree\nfour\n")
        self.write(
            "docs/CURRENT.md",
            f"See `crates/demo/src/lib.rs:2,4@sha256:{digest('two\nfour')}`.\n",
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_c3_hash_of_a_multi_line_citation_fails_when_one_line_changes(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", "one\ntwo\nthree\nFOUR\n")
        declared = digest("two\nfour")
        self.write(
            "docs/CURRENT.md",
            f"See `crates/demo/src/lib.rs:2,4@sha256:{declared}`.\n",
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn(f"expected sha256 {declared}", result.stdout)
        self.assertIn(f"found sha256 {digest('two\nFOUR')}", result.stdout)
        self.assertIn('the lines now read "two" / "FOUR"', result.stdout)

    # -- C3: the size threshold (a region is not a content anchor) -------------

    def lines(self, count):
        return "".join(f"line {number}\n" for number in range(1, count + 1))

    def test_c3_a_range_of_nine_lines_is_not_emitted_and_is_counted_as_too_large(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", self.lines(12))
        self.write("docs/CURRENT.md", "See `crates/demo/src/lib.rs:1-9`.\n")
        emitted = self.run_gate("--emit-citation-hashes")
        self.assertEqual(emitted.returncode, 0, emitted.stdout + emitted.stderr)
        self.assertEqual(emitted.stdout, "", "a range above the threshold must not be emitted")
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("0 carrying no hash yet", result.stdout)
        self.assertIn("1 too large to pin", result.stdout)
        self.assertIn("1 citation(s) in 1 file(s)", result.stdout)
        self.assertIn("docs/CURRENT.md: 1", result.stdout)
        self.assertIn("a region rather than a content anchor, so not pinned and not emitted",
                      result.stdout)

    def test_c3_a_range_of_eight_lines_is_emitted_and_survives_verification(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", self.lines(12))
        self.write("docs/CURRENT.md", "See `crates/demo/src/lib.rs:1-8`.\n")
        # The hash covers the eight lines themselves, not the range endpoints.
        expected = digest("\n".join(f"line {number}" for number in range(1, 9)))
        emitted = self.run_gate("--emit-citation-hashes")
        # The citation it prints carries no hash, which is a finding after S7: the
        # mode does not silence what it prints, and stdout stays a clean patch.
        self.assertEqual(emitted.returncode, 1, emitted.stdout + emitted.stderr)
        self.assertEqual(emitted.stdout, f"crates/demo/src/lib.rs:1-8@sha256:{expected}\n")
        self.assertIn("carries no content hash", emitted.stderr)
        self.write("docs/CURRENT.md", f"See `{emitted.stdout.strip()}`.\n")
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("1 with a content hash verified", result.stdout)
        self.assertIn("0 too large to pin", result.stdout)

    def test_c3_a_single_line_citation_is_not_affected_by_the_threshold(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", self.lines(12))
        self.write("docs/CURRENT.md", "See `crates/demo/src/lib.rs:9`.\n")
        emitted = self.run_gate("--emit-citation-hashes")
        self.assertEqual(emitted.returncode, 1, emitted.stdout + emitted.stderr)
        self.assertEqual(emitted.stdout, f"crates/demo/src/lib.rs:9@sha256:{digest('line 9')}\n")
        self.write("docs/CURRENT.md", f"See `{emitted.stdout.strip()}`.\n")
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("1 with a content hash verified", result.stdout)
        self.assertIn("0 too large to pin", result.stdout)

    def test_c3_a_hash_on_a_range_too_large_to_pin_is_a_finding(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", self.lines(12))
        # A hash the gate will never compare must not sit in a document looking verified.
        declared = digest("\n".join(f"line {number}" for number in range(1, 10)))
        self.write(
            "docs/CURRENT.md",
            f"See `crates/demo/src/lib.rs:1-9@sha256:{declared}`.\n",
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("the citation carries a content hash but names 9 lines", result.stdout)
        self.assertIn(
            "the gate pins at most 8 lines and will not appear to verify this one",
            result.stdout,
        )
        self.assertIn("0 with a content hash verified", result.stdout)
        self.assertIn("1 too large to pin", result.stdout)

    # -- C3: the emit mode (issue #82, T1) -------------------------------------

    def test_c3_emit_mode_prints_the_hash_for_a_citation_that_has_none(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", "one\ntwo\nthree\n")
        self.write("docs/CURRENT.md", "See `crates/demo/src/lib.rs:2`.\n")
        result = self.run_gate("--emit-citation-hashes")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertEqual(result.stdout, f"crates/demo/src/lib.rs:2@sha256:{digest('two')}\n")
        self.assertIn(
            "finding C3: docs/CURRENT.md:1: the citation carries no content hash",
            result.stderr,
        )

    def test_c3_emit_mode_prints_a_multi_line_citation_as_one_string(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", "one\ntwo\nthree\n")
        self.write("docs/CURRENT.md", "See `crates/demo/src/lib.rs:1-2`.\n")
        result = self.run_gate("--emit-citation-hashes")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertEqual(
            result.stdout, f"crates/demo/src/lib.rs:1-2@sha256:{digest('one\ntwo')}\n"
        )

    def test_c3_the_emitted_hash_is_the_one_the_gate_accepts(self):
        # The emit mode and the verifier are one code path: what it prints, the gate
        # accepts.  Applying the emitted string must turn the same tree green.
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", "one\ntwo\n")
        self.write("docs/CURRENT.md", "See `crates/demo/src/lib.rs:2`.\n")
        emitted = self.run_gate("--emit-citation-hashes")
        # Still true while the citation carries no hash: that is the finding S7 adds.
        self.assertEqual(emitted.returncode, 1, emitted.stdout + emitted.stderr)
        self.write("docs/CURRENT.md", f"See `{emitted.stdout.strip()}`.\n")
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("1 with a content hash verified", result.stdout)

    def test_c3_emit_mode_prints_only_citations_that_carry_no_hash(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("crates/demo/src/lib.rs", "one\ntwo\n")
        self.write(
            "docs/CURRENT.md",
            f"Hashed `crates/demo/src/lib.rs:1@sha256:{digest('one')}` and bare "
            "`crates/demo/src/lib.rs:2`.\n",
        )
        result = self.run_gate("--emit-citation-hashes")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertEqual(result.stdout, f"crates/demo/src/lib.rs:2@sha256:{digest('two')}\n")

    def test_c3_emit_mode_does_not_hide_findings_or_change_the_exit_code(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("docs/CURRENT.md", "See `docs/GONE.md:12`.\n")
        result = self.run_gate("--emit-citation-hashes")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertEqual(result.stdout, "")
        self.assertIn("finding C3: docs/CURRENT.md:1", result.stderr)
        self.assertIn(
            "the document cites a file that does not exist; citation: `docs/GONE.md:12`",
            result.stderr,
        )

    # -- options preserved by this change (behaviour tests) --------------------

    def test_quiet_suppresses_the_summary_but_not_the_findings(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        self.write("docs/CURRENT.md", "See `docs/GONE.md:12`.\n")
        result = self.run_gate("--quiet")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("finding C3: docs/CURRENT.md:1", result.stdout)
        self.assertNotIn("check-docs: C1 status parity", result.stdout)
        self.assertNotIn("check-docs: OK", result.stdout)

    def test_structural_failure_exits_two_and_says_what_changed(self):
        self.write(REGISTER, "# Architecture Decision Register\n\nNo table here.\n")
        result = self.run_gate()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn(REGISTER, result.stderr)
        self.assertIn("ID | Decision | Status | Consequence", result.stderr)

    def test_missing_one_to_one_boundary_is_a_structural_failure(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)"), convention=None))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)"))
        result = self.run_gate()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("Register convention", result.stderr)

    def test_adr_file_without_a_status_line_is_a_structural_failure(self):
        self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)")))
        self.write(f"{DECISIONS}/ADR-030-slug.md", "# An ADR\n\nNo status line.\n")
        result = self.run_gate()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("- **Status:**", result.stderr)


if __name__ == "__main__":
    unittest.main(verbosity=2)

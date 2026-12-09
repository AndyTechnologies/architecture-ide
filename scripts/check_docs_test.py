#!/usr/bin/env python3
"""Behaviour tests for scripts/check-docs.py (issue #44).

Run: python3 scripts/check_docs_test.py

Every test builds a throw-away tree in a fresh system temporary directory, runs the
gate through its command line (never its internals) and asserts the observable
effects: exit code, the exact discrepancy text, and that a failing run leaves the
tree untouched.  The temporary directory is removed in teardown.
"""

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
        self.write("docs/CURRENT.md", "See `crates/demo/src/lib.rs:3` and `crates/demo/src/lib.rs:99`.\n")
        before = self.snapshot()
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("docs/CURRENT.md:1", result.stdout)
        self.assertIn(
            "the document cites a line that does not exist; the file has 3 line(s); "
            "citation: `crates/demo/src/lib.rs:99`",
            result.stdout,
        )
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
        self.write("docs/CURRENT.md", "See `crates/demo/src/lib.rs:2,3` and `:1-3`.\n")
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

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

#!/usr/bin/env python3
"""Coverage test for scripts/check-docs.py: what the gate detects, and what it does not.

Run: python3 scripts/check_docs_coverage_test.py

An owner asked whether the gate detects every documentation defect the project has
already suffered.  The honest answer is "no", and this file makes that answer
executable instead of a sentence in a PR body.  Each class below is planted in a
throw-away tree, the gate is run through its command line, and the observed verdict
is asserted: caught (non-zero exit, the discrepancy named) or not caught (exit 0).

The "not caught" assertions are the point.  They are expected to pass today, so the
day somebody closes a gap this file fails and forces a deliberate update of the
table below.  Every assertion message names its class, so a failure reads as
"class 5 (false repository state) is now detected -- update the coverage table".

Coverage table (must match the tests; test_coverage_table_matches_the_tests enforces
the mapping in both directions):

| # | defect class | verdict | check | test |
|---|---|---|---|---|
| 1 | register row status disagrees with its ADR file | caught | C1 | test_class_01_register_row_status_disagreeing_with_its_adr_file_is_caught |
| 2 | register row missing, duplicated, or an ADR file with no row | caught | C2 | test_class_02_register_integrity_defects_are_caught |
| 3 | a `path:line` citation that no longer resolves | caught (by default; `--report-c3` reports it and exits 0) | C3 | test_class_03_dead_citation_is_caught |
| 4 | a document declaring itself a proposal while others cite it as binding | not caught | none | test_class_04_self_declared_proposal_cited_as_binding_is_not_caught |
| 5 | a document asserting repository state that is false | not caught | none | test_class_05_false_repository_state_claim_is_not_caught |
| 6 | an author date presented as a merge date | not caught | none | test_class_06_date_disagreement_is_not_caught |
| 7 | a register row omitting an amendment its ADR file records | not caught | none | test_class_07_register_row_omitting_a_recorded_amendment_is_not_caught |
| 8 | a false claim about the tree inside a code doc-comment | not caught | none | test_class_08_false_claim_in_code_doc_comment_is_not_caught |
| 9 | a volatile reference naming a PR or branch instead of the thing | not caught | none | test_class_09_volatile_pr_or_branch_reference_is_not_caught |
| 10 | the same claim copied into several places, corrected in some | not caught | none | test_class_10_claim_copied_and_partially_corrected_is_not_caught |
| 11 | an issue body describing a tree that has moved | out of reach | issue bodies are not files and the gate reads none | - |
| 12 | unreproducible numbers in a PR body | out of reach | PR bodies are not files and the gate reads none | - |

Classes 11 and 12 are not tested as defects because they are not defects *in a
file tree*: an issue body and a PR body live in the tracker, and this gate only
walks `*.md` files under a root.  They are listed as out of reach rather than
faked with a local file that would prove nothing.

Two further classes are planted in their file-expressible half, which is all a gate
over a tree can be asked about.  Class 5: the planted document makes a claim about
the tree that the tree contradicts, but deciding which side is right is a judgement.
Class 6: the planted pair dates the same event two days apart, one of them the merge
date, but which one *is* the merge date lives in git history, which the gate does not
read.  Closing either gap needs more than the gate now reads.

Nothing here changes the gate: every run goes through its CLI, against a temporary
root, and the tree is removed in teardown.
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

TABLE_ROW = re.compile(r"^\|\s*(\d+)\s*\|([^|]*)\|([^|]*)\|([^|]*)\|([^|]*)\|\s*$", re.MULTILINE)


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


def adr_text(status, body="Body."):
    return "\n".join(["# An ADR", "", f"- **Status:** {status}", "", body, ""]) + "\n"


class CoverageTest(unittest.TestCase):
    def setUp(self):
        self.new_root()

    # -- harness ---------------------------------------------------------------

    def new_root(self):
        root = Path(tempfile.mkdtemp(prefix="check-docs-coverage-"))
        self.addCleanup(shutil.rmtree, root, ignore_errors=True)
        self.root = root
        return root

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

    def base_tree(self, status="Accepted (2026-12-08)"):
        """One row and its matching ADR file: a tree the gate evaluates cleanly."""
        self.write(REGISTER, register_text(("ADR-030", status)))
        self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text(status))

    # -- assertions that name the class ---------------------------------------

    def assertCaught(self, number, defect, check, result):
        label = f"class {number} ({defect})"
        self.assertEqual(
            result.returncode,
            1,
            f"{label}: expected the gate to catch this, got exit {result.returncode}; the "
            f"coverage table says it is caught by {check}\n{result.stdout}{result.stderr}",
        )
        self.assertIn(
            f"finding {check}:",
            result.stdout,
            f"{label}: the run failed but printed no {check} finding",
        )

    def assertNotCaught(self, number, defect, mode, result):
        label = f"class {number} ({defect})"
        self.assertEqual(
            result.returncode,
            0,
            f"{label}: the gate now fails on this defect in {mode} mode (exit "
            f"{result.returncode}). The coverage table says it is not detected; if the gap "
            f"is now closed, update the table and this test.\n{result.stdout}{result.stderr}",
        )
        self.assertNotIn(
            "\nfinding ",
            "\n" + result.stdout,
            f"{label}: the gate printed a finding in {mode} mode",
        )
        self.assertIn(
            "check-docs: OK",
            result.stdout,
            f"{label}: the gate did not complete an evaluation in {mode} mode",
        )

    def assertNotCaughtInBothModes(self, number, defect):
        self.assertNotCaught(number, defect, "default", self.run_gate())
        self.assertNotCaught(number, defect, "report", self.run_gate("--report-c3"))

    # -- 1: register row status disagrees with its ADR file --------------------

    def test_class_01_register_row_status_disagreeing_with_its_adr_file_is_caught(self):
        self.write(REGISTER, register_text(("ADR-031", "Proposed")))
        self.write(
            f"{DECISIONS}/ADR-031-layered-architecture-and-core-isolation.md",
            adr_text("Accepted with amendments (2026-12-08)"),
        )
        result = self.run_gate()
        self.assertCaught(1, "register row status disagrees with its ADR file", "C1", result)
        self.assertRegex(result.stdout, rf"{re.escape(REGISTER)}:\d+")
        self.assertRegex(result.stdout, rf"{re.escape(DECISIONS)}/ADR-031-[^:]*\.md:\d+")
        self.assertIn('expected status "Accepted with amendments" (the ADR file)', result.stdout)
        self.assertIn('found status "Proposed" (the register row)', result.stdout)

    # -- 2: register integrity -------------------------------------------------

    def test_class_02_register_integrity_defects_are_caught(self):
        cases = (
            ("duplicate row", ("ADR-030", "Accepted (2026-12-08)"), 'duplicate id "ADR-030"'),
            ("orphan ADR file", ("ADR-030", "Accepted (2026-12-08)"), "no register row"),
            ("row without ADR file", ("ADR-030", "Accepted (2026-12-08)"), "no ADR file"),
        )
        plantings = (
            # Duplicate: the same id twice, one file.
            lambda _case: (
                self.write(
                    REGISTER,
                    register_text(
                        ("ADR-030", "Accepted (2026-12-08)"),
                        ("ADR-030", "Accepted (2026-12-08)"),
                    ),
                ),
                self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)")),
            ),
            # Orphan file: ADR-035 exists on disk and in no row.
            lambda _case: (
                self.write(REGISTER, register_text(("ADR-030", "Accepted (2026-12-08)"))),
                self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)")),
                self.write(f"{DECISIONS}/ADR-035-slug.md", adr_text("Proposed")),
            ),
            # Row without file: ADR-035 is registered and never written.
            lambda _case: (
                self.write(
                    REGISTER,
                    register_text(
                        ("ADR-030", "Accepted (2026-12-08)"),
                        ("ADR-035", "Proposed"),
                    ),
                ),
                self.write(f"{DECISIONS}/ADR-030-slug.md", adr_text("Accepted (2026-12-08)")),
            ),
        )
        for (label, _row, expected), plant in zip(cases, plantings):
            with self.subTest(case=label):
                self.new_root()
                plant(label)
                result = self.run_gate()
                self.assertCaught(2, f"register integrity: {label}", "C2", result)
                self.assertIn(expected, result.stdout)

    # -- 3: dead path:line citation --------------------------------------------

    def test_class_03_dead_citation_is_caught(self):
        self.base_tree()
        self.write("crates/demo/src/lib.rs", "one\ntwo\n")
        self.write("docs/CURRENT.md", "See `crates/demo/src/lib.rs:9`.\n")

        default = self.run_gate()
        self.assertCaught(3, "a dead path:line citation", "C3", default)
        self.assertIn("crates/demo/src/lib.rs:9", default.stdout)
        self.assertIn("the document cites a line that does not exist", default.stdout)
        self.assertIn("the file has 2 line(s)", default.stdout)

        # The explicit opt-out still reports the same finding and exits 0.
        report = self.run_gate("--report-c3")
        self.assertEqual(report.returncode, 0, report.stdout + report.stderr)
        self.assertIn("crates/demo/src/lib.rs:9", report.stdout)
        self.assertIn("report mode", report.stdout)

    # -- 4: self-declared proposal cited as binding ----------------------------

    def test_class_04_self_declared_proposal_cited_as_binding_is_not_caught(self):
        self.base_tree()
        self.write(
            "docs/LAYERS.md",
            "# Layers\n\n- **Status:** Proposed (2026-12-07)\n\n"
            "The crate-to-layer map and the direction rule.\n",
        )
        self.write(
            "docs/AGENTS-LIKE.md",
            "# Authority\n\n"
            "The vocabulary of layers is owned by docs/LAYERS.md and is binding on every "
            "change: read it before you touch a crate boundary.\n",
        )
        self.assertNotCaughtInBothModes(
            4, "a document declaring itself a proposal while others cite it as binding"
        )

    # -- 5: false repository state claim ---------------------------------------

    def test_class_05_false_repository_state_claim_is_not_caught(self):
        self.base_tree()
        self.write(
            "docs/STATE.md",
            "# Current state\n\n"
            "Two files named the crate before the split; neither of them is on main today, "
            "so the rename is still pending in this branch.\n",
        )
        self.assertNotCaughtInBothModes(
            5, "a document asserting repository state that is false"
        )

    # -- 6: author date presented as a merge date ------------------------------

    def test_class_06_date_disagreement_is_not_caught(self):
        # The row carries the wrong date (the author date), the ADR file the real one
        # (the merge date).  Every other word of the status is identical.
        self.write(REGISTER, register_text(("ADR-031", "Accepted with amendments (2026-12-08)")))
        self.write(
            f"{DECISIONS}/ADR-031-slug.md",
            adr_text("Accepted with amendments (2026-12-10)"),
        )
        self.write(
            "docs/MERGE.md",
            "# Merge log\n\nADR-031 was merged on 2026-12-08.\n",
        )
        self.assertNotCaughtInBothModes(6, "an author date presented as a merge date")
        # Evidence for why: the gate compares the pair and deliberately drops the date.
        result = self.run_gate()
        self.assertIn("C1 status parity: 1 ADR file(s) compared, 0 violation(s)", result.stdout)

    # -- 7: register row omitting a recorded amendment -------------------------

    def test_class_07_register_row_omitting_a_recorded_amendment_is_not_caught(self):
        # Status text agrees exactly; the ADR file records a later amendment in its body
        # that the row's status and consequence never mention.
        self.write(
            REGISTER,
            register_text(("ADR-031", "Accepted with amendments (2026-12-08)")),
        )
        self.write(
            f"{DECISIONS}/ADR-031-slug.md",
            adr_text(
                "Accepted with amendments (2026-12-08)",
                body=(
                    "## Amendments\n\n"
                    "Amended 2026-12-09: the host declares five direct path dependencies and "
                    "the transport crate no longer names models.\n"
                ),
            ),
        )
        self.assertNotCaughtInBothModes(
            7, "a register row omitting an amendment its ADR file records"
        )

    # -- 8: false claim inside a code doc-comment ------------------------------

    def test_class_08_false_claim_in_code_doc_comment_is_not_caught(self):
        self.base_tree()
        self.write(
            "crates/demo/src/lib.rs",
            "//! Demo crate.\n"
            "//!\n"
            "//! No file under src/ ever named the crate, so no rename was needed.\n"
            "\n"
            "/// See crates/nowhere/src/lib.rs:7 for the old wiring.\n"
            "pub fn demo() {}\n",
        )
        self.assertNotCaughtInBothModes(
            8, "a false claim about the tree inside a code doc-comment"
        )
        # Evidence for why: the gate never opens a .rs file, not even for citations.
        result = self.run_gate()
        self.assertNotIn("crates/nowhere", result.stdout)

    # -- 9: volatile PR/branch reference ---------------------------------------

    def test_class_09_volatile_pr_or_branch_reference_is_not_caught(self):
        self.base_tree()
        self.write("crates/architecture-application/src/ports.rs", "one\ntwo\nthree\n")
        self.write(
            "docs/REF.md",
            "# The port\n\n"
            "The port lives in "
            "`crates/architecture-application/src/ports.rs:2@sha256:3fc4ccfe745870e2` "
            "(today in PR #39 on branch fix/manifest-port).\n",
        )
        # The citation resolves and carries the hash of the content it points at, which
        # is the only thing C3 asks of it now; the volatile reference stays invisible.
        self.assertNotCaughtInBothModes(
            9, "a volatile reference naming a PR or branch instead of the thing"
        )

    # -- 10: claim copied into several places, corrected in some ----------------

    def test_class_10_claim_copied_and_partially_corrected_is_not_caught(self):
        self.base_tree()
        self.write(
            "docs/A.md",
            "# Host dependencies\n\nThe host declares six library crates as path dependencies.\n",
        )
        self.write(
            "docs/B.md",
            "# Host dependencies\n\nThe host declares five library crates as path dependencies.\n",
        )
        self.assertNotCaughtInBothModes(
            10, "the same claim copied into several places, corrected in some"
        )

    # -- the table must match the tests ---------------------------------------

    def test_coverage_table_matches_the_tests(self):
        rows = TABLE_ROW.findall(__doc__)
        self.assertEqual(
            sorted(int(row[0]) for row in rows),
            list(range(1, 13)),
            "the coverage table must have one row per class 1..12",
        )
        named = []
        for number, defect, verdict, check, test in rows:
            verdict_text = " ".join(verdict.split()).lower()
            label = f"class {number} ({defect.strip()})"
            verdict = next(
                (
                    known
                    for known in ("caught", "not caught", "out of reach")
                    if verdict_text.startswith(known)
                ),
                None,
            )
            self.assertIsNotNone(verdict, f"{label}: unknown verdict {verdict_text!r}")
            test = test.strip()
            if verdict == "out of reach":
                self.assertEqual(test, "-", f"{label}: out of reach rows name no test")
                self.assertIn(
                    "not files",
                    check,
                    f"{label}: an out of reach row must say why the gate cannot see it",
                )
                continue
            self.assertTrue(
                test.startswith("test_class_"),
                f"{label}: a checked row must name its proving test",
            )
            named.append(test)
            self.assertTrue(
                hasattr(self.__class__, test),
                f"{label}: no test named {test} in this file",
            )
            if verdict == "not caught":
                self.assertIn("none", check, f"{label}: a not-caught row names no check")
                self.assertTrue(
                    test.endswith("_is_not_caught"),
                    f"{label}: the row says not caught but {test} does not",
                )
            else:
                self.assertRegex(
                    check,
                    r"\bC[123]\b",
                    f"{label}: a caught row must name the check that catches it",
                )
                # The test name states its own verdict, so a flipped verdict fails here.
                if "only with" in verdict_text:
                    self.assertIn(
                        "_caught_only_when",
                        test,
                        f"{label}: a qualified catch must say so in the test name",
                    )
                else:
                    self.assertTrue(
                        test.endswith(("_is_caught", "_are_caught")),
                        f"{label}: the row says caught but {test} does not",
                    )

        present = {
            name
            for name in dir(self.__class__)
            if name.startswith("test_class_")
        }
        self.assertEqual(
            sorted(set(named)),
            sorted(present),
            "every test_class_* test must appear in the coverage table exactly once",
        )
        self.assertEqual(len(named), len(set(named)), "a class names its test twice")


if __name__ == "__main__":
    unittest.main(verbosity=2)

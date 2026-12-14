#!/usr/bin/env python3
"""Behaviour tests for scripts/check-status-vocabulary.py (issue #30, T3 — spec S3).

Run: python3 scripts/check_status_vocabulary_test.py

Every rule is asserted twice: against the real tree, where it must report nothing,
and against a throw-away copy of that tree in a fresh system temporary directory with
one defect planted, where it must report exactly that defect and nothing else. The
copy carries only the two surfaces the gate reads — `crates/*/src/` and
`apps/desktop/src-tauri/src/` — so the planted defect is the only difference from the
tree CI runs the gate on. Each test removes its own copy in teardown.
"""

import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "check-status-vocabulary.py"
REPOSITORY = SCRIPT.parent.parent

CRATES_SOURCE = Path("crates")
HOST_SOURCE = Path("apps") / "desktop" / "src-tauri" / "src"
SCANNED = (CRATES_SOURCE, HOST_SOURCE)

RUST_SUFFIXES = (".rs",)

# A file under crates/*/src that we know exists at the base commit; we'll plant the
# defect in a copy of it. The exact path doesn't matter as long as it's under the
# scanned surface and not test scaffolding.
CRATE_FILE = "crates/architecture-domain/src/architecture/session.rs"


TEST_SCAFFOLDING = {"testing.rs"}
TEST_FILE_SUFFIX = "_tests.rs"

def files_under(root, relative, suffixes):
    """Count files matching the gate's glob patterns."""
    files = []
    base = root / relative
    # Pattern 1: crates/*/src/**/*.rs
    if relative.name == "crates":
        for crate_dir in base.iterdir():
            if not crate_dir.is_dir():
                continue
            src_dir = crate_dir / "src"
            if not src_dir.is_dir():
                continue
            for path in src_dir.rglob("*"):
                if path.is_file() and path.suffix in suffixes:
                    if path.name not in TEST_SCAFFOLDING and not path.name.endswith(TEST_FILE_SUFFIX):
                        files.append(path)
    # Pattern 2: apps/desktop/src-tauri/src/**/*.rs
    elif relative.name == "src" and base.parent.name == "src-tauri":
        for path in base.rglob("*"):
            if path.is_file() and path.suffix in suffixes:
                if path.name not in TEST_SCAFFOLDING and not path.name.endswith(TEST_FILE_SUFFIX):
                    files.append(path)
    return files


class GateTest(unittest.TestCase):
    def setUp(self):
        self.scratch = Path(tempfile.mkdtemp(prefix="check-status-vocabulary-"))
        self.addCleanup(shutil.rmtree, self.scratch, ignore_errors=True)

    # -- helpers ---------------------------------------------------------------

    def copy_tree(self):
        """A throw-away copy of the two surfaces the gate reads."""
        for relative in SCANNED:
            source = REPOSITORY / relative
            self.assertTrue(source.is_dir(), f"the gate's subject is gone: {source}")
            shutil.copytree(
                source,
                self.scratch / relative,
                ignore=shutil.ignore_patterns("node_modules", "__pycache__"),
            )
        return self.scratch

    def write(self, relative, text):
        path = self.scratch / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path

    def run_gate(self, *arguments):
        return subprocess.run(
            [sys.executable, str(SCRIPT), "--root", str(self.scratch), *arguments],
            capture_output=True,
            text=True,
        )

    def findings(self, result):
        """The finding lines of a run, i.e. everything that is not the summary."""
        return [
            line
            for line in result.stdout.splitlines()
            if line.strip() and not line.startswith("check-status-vocabulary:")
        ]

    def assert_only_finding(self, result, expected):
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        found = self.findings(result)
        self.assertEqual(found, [expected], result.stdout + result.stderr)
        self.assertIn("1 finding(s)", result.stdout)

    def assert_no_finding(self, result):
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(self.findings(result), [])
        self.assertIn("0 findings", result.stdout)

    # -- the real tree: the rule reports nothing -------------------------------

    def test_the_real_tree_reports_nothing(self):
        self.copy_tree()
        result = self.run_gate()
        self.assert_no_finding(result)
        self.assertIn("check-status-vocabulary: OK", result.stdout)

    def test_the_count_printed_matches_the_files_that_are_read(self):
        """Anti-vacuity: a parse that reads nothing also reports zero findings."""
        self.copy_tree()
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        crates = len(files_under(self.scratch, CRATES_SOURCE, RUST_SUFFIXES))
        host = len(files_under(self.scratch, HOST_SOURCE, RUST_SUFFIXES))
        self.assertGreater(crates, 0)
        self.assertGreater(host, 0)
        self.assertIn(f"{crates + host} file(s) scanned", result.stdout)
        self.assertIn("construction(s) inspected", result.stdout)

    # -- the four forbidden constructions --------------------------------------

    def test_parsing_is_caught(self):
        self.copy_tree()
        self.write(
            CRATE_FILE,
            """\
use crate::architecture::identifiers::SessionId;

pub fn bad() -> IndexingStatus {
    IndexingStatus::Parsing
}
""",
        )
        result = self.run_gate()
        self.assert_only_finding(
            result,
            f"{CRATE_FILE}:4: constructs `Parsing`, which has no wire member and maps to UNSPECIFIED",
        )

    def test_extracting_is_caught(self):
        self.copy_tree()
        self.write(
            CRATE_FILE,
            """\
use crate::architecture::identifiers::SessionId;

pub fn bad() -> IndexingStatus {
    IndexingStatus::Extracting
}
""",
        )
        result = self.run_gate()
        self.assert_only_finding(
            result,
            f"{CRATE_FILE}:4: constructs `Extracting`, which has no wire member and maps to UNSPECIFIED",
        )

    def test_resolving_is_caught(self):
        self.copy_tree()
        self.write(
            CRATE_FILE,
            """\
use crate::architecture::identifiers::SessionId;

pub fn bad() -> IndexingStatus {
    IndexingStatus::Resolving
}
""",
        )
        result = self.run_gate()
        self.assert_only_finding(
            result,
            f"{CRATE_FILE}:4: constructs `Resolving`, which has no wire member and maps to UNSPECIFIED",
        )

    def test_building_graph_is_caught(self):
        self.copy_tree()
        self.write(
            CRATE_FILE,
            """\
use crate::architecture::identifiers::SessionId;

pub fn bad() -> IndexingStatus {
    IndexingStatus::BuildingGraph
}
""",
        )
        result = self.run_gate()
        self.assert_only_finding(
            result,
            f"{CRATE_FILE}:4: constructs `BuildingGraph`, which has no wire member and maps to UNSPECIFIED",
        )

    def test_a_construction_in_a_cfg_test_module_is_not_reported(self):
        """Test code may construct any status; the rule is about production paths."""
        self.copy_tree()
        self.write(
            CRATE_FILE,
            """\
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parsing_is_a_fixture() {
        let _ = IndexingStatus::Parsing;
    }
}
""",
        )
        self.assert_no_finding(self.run_gate())

    def test_a_construction_in_a_test_scaffolding_file_is_not_reported(self):
        """Files named `testing.rs` or ending in `_tests.rs` are excluded entirely."""
        self.copy_tree()
        self.write(
            "crates/architecture-domain/src/architecture/testing.rs",
            """\
// This file is test scaffolding; the gate excludes it by name.
pub fn fixture() -> IndexingStatus {
    IndexingStatus::Parsing
}
""",
        )
        self.assert_no_finding(self.run_gate())

    def test_a_construction_in_a_tests_rs_file_is_not_reported(self):
        self.copy_tree()
        self.write(
            "crates/architecture-domain/src/architecture/session_tests.rs",
            """\
// This file ends in _tests.rs; the gate excludes it by name.
pub fn fixture() -> IndexingStatus {
    IndexingStatus::Extracting
}
""",
        )
        self.assert_no_finding(self.run_gate())

    def test_the_variant_named_in_rust_prose_is_not_reported(self):
        """Comments and string literals do not count as constructions."""
        self.copy_tree()
        self.write(
            CRATE_FILE,
            """\
// The pipeline never constructs IndexingStatus::Parsing in production.
/* IndexingStatus::Extracting is a variant that maps to UNSPECIFIED. */
const MESSAGE: &str = "IndexingStatus::Resolving";
const RAW: &str = r#"IndexingStatus::BuildingGraph"#;
""",
        )
        self.assert_no_finding(self.run_gate())

    def test_a_reachable_status_is_not_reported(self):
        """The seven reachable statuses are allowed."""
        self.copy_tree()
        self.write(
            CRATE_FILE,
            """\
use crate::architecture::identifiers::SessionId;

pub fn good() -> IndexingStatus {
    IndexingStatus::Hashing
}
""",
        )
        self.assert_no_finding(self.run_gate())

    # -- the gate's own contract ----------------------------------------------

    def test_one_finding_per_violation_and_the_copy_is_left_untouched(self):
        self.copy_tree()
        host = self.write(
            "apps/desktop/src-tauri/src/main.rs",
            "fn a() -> IndexingStatus { IndexingStatus::Parsing }\n"
            "fn b() -> IndexingStatus { IndexingStatus::Extracting }\n",
        )
        frontend = self.write(
            CRATE_FILE,
            "fn c() -> IndexingStatus { IndexingStatus::Resolving }\n",
        )
        before = (host.read_text(encoding="utf-8"), frontend.read_text(encoding="utf-8"))
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertEqual(len(self.findings(result)), 3)
        self.assertIn("3 finding(s)", result.stdout)
        self.assertEqual(
            (host.read_text(encoding="utf-8"), frontend.read_text(encoding="utf-8")),
            before,
        )


if __name__ == "__main__":
    unittest.main(verbosity=2)

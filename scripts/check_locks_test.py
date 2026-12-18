#!/usr/bin/env python3
"""Behaviour tests for scripts/check-locks.py (issue #30, H4).

Run: python3 scripts/check_locks_test.py

Every test builds a throw-away tree in a fresh system temporary directory, runs the
gate through its command line (never its internals) and asserts the observable
effects: exit code, the finding text, and that the run leaves the tree untouched.
The temporary directory is removed in teardown.

The two cases the old `grep -c 'lock().unwrap()'` criterion missed get their own
tests, because they are the reason this gate exists: an acquisition and its unwrap
split across two lines, and a `Condvar` wait that reacquires the mutex.
"""

import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "check-locks.py"
REPOSITORY = SCRIPT.parent.parent

CRATE = "crates/demo/src/lib.rs"

# A file the gate must accept: the acquisition's result is matched explicitly, and
# the second one is propagated with `?`.
CLEAN = """\
use std::sync::{Condvar, Mutex};

pub struct Store {
    state: Mutex<u32>,
    published: Condvar,
}

impl Store {
    pub fn read(&self) -> Result<u32, String> {
        let guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(_) => return Err("poisoned".to_string()),
        };
        Ok(*guard)
    }

    pub fn read_question(&self) -> Result<u32, String> {
        let guard = self.state.lock().map_err(|_| "poisoned".to_string())?;
        Ok(*guard)
    }
}
"""


class GateTest(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp(prefix="check-locks-test-"))

    def tearDown(self):
        shutil.rmtree(self.root, ignore_errors=True)

    # -- helpers ---------------------------------------------------------------

    def write(self, relative, text):
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path

    def run_gate(self, *arguments):
        return subprocess.run(
            [sys.executable, str(SCRIPT), "--root", str(self.root), *arguments],
            capture_output=True,
            text=True,
        )

    def assert_finding(self, result, check, message_fragment):
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn(f"finding {check}: {CRATE}:", result.stdout)
        self.assertIn(message_fragment, result.stdout)

    # -- L1: a lock result turned into a panic ---------------------------------

    def test_clean_tree_passes(self):
        self.write(CRATE, CLEAN)
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("check-locks: OK", result.stdout)
        self.assertIn("0 findings", result.stdout)
        self.assertIn("2 lock acquisition(s)", result.stdout)

    def test_same_line_lock_unwrap_fails(self):
        self.write(CRATE, "fn f(s: &std::sync::Mutex<u32>) -> u32 {\n    *s.lock().unwrap()\n}\n")
        result = self.run_gate()
        self.assert_finding(result, "L1", "becomes a panic through `unwrap`")

    def test_split_line_lock_unwrap_fails(self):
        # The first case the naive grep missed: `.lock()` and `.unwrap()` on
        # different lines, so no single line contains `lock().unwrap()`.
        self.write(
            CRATE,
            """\
fn f(s: &std::sync::Mutex<u32>) -> u32 {
    let guard = s
        .lock()
        .unwrap();
    *guard
}
""",
        )
        result = self.run_gate()
        self.assert_finding(result, "L1", "becomes a panic through `unwrap` at line 4")
        self.assertIn(f"finding L1: {CRATE}:3:", result.stdout)

    def test_expect_on_a_lock_result_fails(self):
        self.write(
            CRATE,
            'fn f(s: &std::sync::Mutex<u32>) -> u32 {\n    *s.lock().expect("busy")\n}\n',
        )
        result = self.run_gate()
        self.assert_finding(result, "L1", "becomes a panic through `expect`")

    def test_a_chain_broken_by_a_map_err_then_unwrap_is_not_this_gate(self):
        # Documented limit: the gate follows the acquisition's own chain. A guard
        # mapped with `map_err` before being unwrapped elsewhere is not a finding.
        self.write(
            CRATE,
            """\
fn f(s: &std::sync::Mutex<u32>) -> u32 {
    let guard = s.lock().map_err(|_| "poisoned");
    *guard.unwrap()
}
""",
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    # -- L2: silent recovery ---------------------------------------------------

    def test_silent_recovery_with_into_inner_fails(self):
        self.write(
            CRATE,
            """\
fn f(s: &std::sync::Mutex<u32>) -> u32 {
    let guard = s.lock().unwrap_or_else(|e| e.into_inner());
    *guard
}
""",
        )
        result = self.run_gate()
        self.assert_finding(result, "L2", "silently recovered with `unwrap_or_else`")
        self.assertIn("half-written", result.stdout)

    def test_silent_recovery_with_default_fails(self):
        self.write(
            CRATE,
            "fn f(s: &std::sync::Mutex<u32>) -> u32 {\n    *s.lock().unwrap_or_default()\n}\n",
        )
        result = self.run_gate()
        self.assert_finding(result, "L2", "silently recovered with `unwrap_or_default`")

    # -- L3: the condvar reacquisition ----------------------------------------

    def test_condvar_wait_on_a_poisoned_mutex_fails(self):
        # The second case the naive grep missed: `Condvar::wait` reacquires the
        # mutex it was handed and reports the same poison.
        self.write(
            CRATE,
            """\
struct Bus {
    state: std::sync::Mutex<u32>,
    published: std::sync::Condvar,
}

fn f(bus: &Bus) {
    let mut state = match bus.state.lock() {
        Ok(state) => state,
        Err(_) => return,
    };
    loop {
        state = bus.published.wait(state).unwrap();
    }
}
""",
        )
        result = self.run_gate()
        self.assert_finding(result, "L3", "`Condvar::wait` reacquires the mutex")

    def test_split_line_condvar_wait_fails(self):
        self.write(
            CRATE,
            """\
struct Bus {
    state: std::sync::Mutex<u32>,
    published: std::sync::Condvar,
}

fn f(bus: &Bus, state: std::sync::MutexGuard<u32>) {
    let state = bus
        .published
        .wait(state)
        .expect("busy");
    let _ = state;
}
""",
        )
        result = self.run_gate()
        self.assert_finding(result, "L3", "unwrapped with `expect`")

    def test_a_wait_without_a_condvar_in_the_file_is_not_a_finding(self):
        # `.wait()` on anything else is not this rule: the file never names Condvar.
        self.write(
            CRATE,
            "fn f(queue: &Queue) {\n    queue.wait(1).unwrap();\n}\n",
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    # -- scope -----------------------------------------------------------------

    def test_cfg_test_items_are_not_scanned(self):
        self.write(
            CRATE,
            CLEAN
            + """
#[cfg(test)]
mod tests {
    #[test]
    fn a_test_may_unwrap_its_own_lock() {
        let state = std::sync::Mutex::new(1u32);
        let _guard = state.lock().unwrap();
    }
}
""",
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("2 lock acquisition(s)", result.stdout)

    def test_test_scaffolding_files_are_not_scanned(self):
        self.write("crates/demo/src/testing.rs", "fn f() { state.lock().unwrap(); }\n")
        self.write("crates/demo/src/bus_tests.rs", "fn f() { state.lock().unwrap(); }\n")
        self.write(CRATE, CLEAN)
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("1 file(s) scanned", result.stdout)

    def test_a_comment_and_a_string_mentioning_an_unwrap_are_not_findings(self):
        self.write(
            CRATE,
            """\
// The old gate looked for `state.lock().unwrap()` on one line.
/* state.lock().unwrap() would be the shape to avoid */
fn f() {
    let message = "state.lock().unwrap()";
    let _ = message;
}
""",
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    # -- the tree this gate ships with -----------------------------------------

    def test_the_tree_this_gate_ships_with_passes(self):
        # Every case above proves the gate *can* catch a defect in a throw-away tree.
        # This one proves the rule holds on the tree it ships with, so a production
        # `lock()` that starts unwrapping fails here and not only in a run somebody
        # remembers to make. The inspected counts are asserted positive, so a run
        # that read nothing fails instead of passing vacuously.
        result = subprocess.run(
            [sys.executable, str(SCRIPT), "--root", str(REPOSITORY)],
            capture_output=True,
            text=True,
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("0 findings", result.stdout)
        inspected = re.search(
            r"(\d+) file\(s\) scanned, (\d+) lock acquisition", result.stdout
        )
        self.assertIsNotNone(inspected, result.stdout)
        self.assertGreater(int(inspected.group(1)), 0, result.stdout)
        self.assertGreater(int(inspected.group(2)), 0, result.stdout)

    # -- the gate's own contract ----------------------------------------------

    def test_findings_are_reported_and_the_tree_is_left_untouched(self):
        path = self.write(CRATE, "fn f(s: &std::sync::Mutex<u32>) -> u32 {\n    *s.lock().unwrap()\n}\n")
        before = path.read_text(encoding="utf-8")
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertEqual(path.read_text(encoding="utf-8"), before)
        self.assertIn("1 finding(s)", result.stdout)

    def test_quiet_prints_findings_without_the_summary(self):
        self.write(CRATE, "fn f(s: &std::sync::Mutex<u32>) -> u32 {\n    *s.lock().unwrap()\n}\n")
        result = self.run_gate("--quiet")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("finding L1:", result.stdout)
        self.assertNotIn("check-locks: 1 finding(s)", result.stdout)

    def test_no_sources_is_a_structural_failure(self):
        result = self.run_gate()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("no Rust sources under", result.stderr)
        self.assertIn("crates/*/src", result.stderr)


if __name__ == "__main__":
    unittest.main(verbosity=2)

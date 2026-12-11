#!/usr/bin/env python3
"""Behaviour tests for scripts/check_ipc.py (issue #28, T4 — spec S3).

Run: python3 scripts/check_ipc_test.py

Every rule is asserted twice: against the real tree, where it must report nothing,
and against a throw-away copy of that tree in a fresh system temporary directory with
one defect planted, where it must report exactly that defect and nothing else. The
copy carries only the two surfaces the gate reads — `apps/desktop/src-tauri/src/` and
`src/` — so the planted defect is the only difference from the tree CI runs the gate
on. Each test removes its own copy in teardown.

The two false positives S3 exists to survive are pinned as cases that must not be
reported: the `invoke` parameter in `src/lib/grpc/client.ts` and the comment in
`src/lib/tauri/events.ts` that names `@tauri-apps/api/core`. A gate written against
the string instead of the statement fails on a tree that is already correct, and the
cheapest way out of that red would be to edit two innocent files.
"""

import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "check_ipc.py"
REPOSITORY = SCRIPT.parent.parent

HOST_SOURCE = Path("apps") / "desktop" / "src-tauri" / "src"
FRONTEND_SOURCE = Path("src")
SCANNED = (HOST_SOURCE, FRONTEND_SOURCE)

RUST_SUFFIXES = (".rs",)
FRONTEND_SUFFIXES = (".ts", ".tsx", ".js", ".jsx", ".mts", ".cts", ".mjs", ".cjs")

MODULE = "@tauri-apps/api/core"

# The two files whose innocent content a text scan reports, and what each contains.
FALSE_POSITIVE_SOURCES = (
    ("src/lib/grpc/client.ts", "invoke"),
    ("src/lib/tauri/events.ts", MODULE),
)

# The thirteen attributes the retirement removed live in this one file at the base
# commit; the gate has to name the file and the line, not just count.
HOST_FILE_WITH_A_COMMAND = "apps/desktop/src-tauri/src/commands.rs"


def files_under(root, relative, suffixes):
    walked = (root / relative).rglob("*")
    return [path for path in walked if path.is_file() and path.suffix in suffixes]


class GateTest(unittest.TestCase):
    def setUp(self):
        self.scratch = Path(tempfile.mkdtemp(prefix="check-ipc-"))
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
            if line.strip() and not line.startswith("check-ipc:")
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

    # -- the real tree: both rules report nothing -------------------------------

    def test_the_real_tree_reports_nothing(self):
        self.copy_tree()
        result = self.run_gate()
        self.assert_no_finding(result)
        self.assertIn("check-ipc: OK", result.stdout)

    def test_the_count_printed_matches_the_files_that_are_read(self):
        """Anti-vacuity: a parse that reads nothing also reports zero findings."""
        self.copy_tree()
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        host = len(files_under(self.scratch, HOST_SOURCE, RUST_SUFFIXES))
        frontend = len(files_under(self.scratch, FRONTEND_SOURCE, FRONTEND_SUFFIXES))
        self.assertGreater(host, 0)
        self.assertGreater(frontend, 0)
        self.assertIn(f"{host} Rust file(s)", result.stdout)
        self.assertIn(f"{frontend} TypeScript/JavaScript file(s)", result.stdout)

    def test_the_two_false_positive_sources_are_still_in_the_tree(self):
        """Pins the reason the rules match statements: without them, nothing is pinned."""
        for relative, needle in FALSE_POSITIVE_SOURCES:
            text = (REPOSITORY / relative).read_text(encoding="utf-8")
            self.assertIn(
                needle,
                text,
                f"{relative} no longer carries {needle!r}; the false-positive pins below "
                f"have lost their subject and this test should be updated with the tree",
            )

    # -- the two false positives: not reported ---------------------------------

    def test_a_parameter_named_invoke_is_not_reported(self):
        self.copy_tree()
        self.write(
            "src/lib/ipc/helper.ts",
            """\
export async function call<T>(invoke: () => Promise<T>): Promise<T | null> {
  try {
    return await invoke();
  } catch {
    return null;
  }
}
""",
        )
        self.assert_no_finding(self.run_gate())

    def test_the_module_named_in_a_comment_is_not_reported(self):
        self.copy_tree()
        self.write(
            "src/lib/ipc/notes.ts",
            """\
// The business channel used to be @tauri-apps/api/core; it is gRPC now.
/**
 * Do not import `@tauri-apps/api/core` again: it hands out `invoke`.
 */
export const NOTE = "the frontend binds no IPC channel";
""",
        )
        self.assert_no_finding(self.run_gate())

    def test_the_module_named_as_a_string_is_not_an_import(self):
        """`vi.mock("@tauri-apps/api/core", …)` is a value, not a binding."""
        self.copy_tree()
        self.write(
            "src/lib/ipc/commands.test.ts",
            """\
import { vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

export const MOCKED = "@tauri-apps/api/core";
""",
        )
        self.assert_no_finding(self.run_gate())

    # -- R1: a host command is reported ---------------------------------------

    def test_a_command_attribute_is_caught(self):
        self.copy_tree()
        self.write(
            HOST_FILE_WITH_A_COMMAND,
            """\
use tauri::State;

#[tauri::command]
pub fn list_workspaces(state: State<'_, u32>) -> Result<Vec<u32>, String> {
    let _ = state;
    Ok(Vec::new())
}
""",
        )
        result = self.run_gate()
        self.assert_only_finding(
            result,
            f"{HOST_FILE_WITH_A_COMMAND}:3: `#[tauri::command]` declares a host IPC "
            f"command, and R1 is zero of them under "
            f"apps/desktop/src-tauri/src/; a command that is genuinely not business "
            f"amends R1 in that PR, by name",
        )

    def test_a_command_attribute_in_a_nested_module_is_caught(self):
        self.copy_tree()
        self.write(
            "apps/desktop/src-tauri/src/commands/mod.rs",
            "#[tauri::command]\nfn nested() {}\n",
        )
        result = self.run_gate()
        self.assert_only_finding(
            result,
            "apps/desktop/src-tauri/src/commands/mod.rs:1: `#[tauri::command]` declares "
            "a host IPC command, and R1 is zero of them under "
            "apps/desktop/src-tauri/src/; a command that is genuinely not business "
            "amends R1 in that PR, by name",
        )

    def test_the_attribute_named_in_rust_prose_is_not_reported(self):
        """The Rust half of the false-positive discipline: comments and literals."""
        self.copy_tree()
        self.write(
            "apps/desktop/src-tauri/src/prose.rs",
            """\
// The host used to declare thirteen `#[tauri::command]` items in commands/mod.rs.
/* #[tauri::command] is what this module must never carry again */
const MESSAGE: &str = "#[tauri::command]";
const RAW: &str = r#"#[tauri::command]"#;
""",
        )
        self.assert_no_finding(self.run_gate())

    # -- R2: a channel import is reported -------------------------------------

    def test_a_channel_import_is_caught(self):
        self.copy_tree()
        self.write(
            "src/lib/ipc/commands.ts",
            """\
import { invoke } from "@tauri-apps/api/core";

export const list = () => invoke("list_workspaces");
""",
        )
        result = self.run_gate()
        self.assert_only_finding(
            result,
            "src/lib/ipc/commands.ts:1: the module `@tauri-apps/api/core` is bound "
            "here, and R2 is zero imports of it under src/: that module is the one "
            "that hands out `invoke`",
        )

    def test_a_channel_import_split_across_lines_is_caught(self):
        """The statement, not the line: the specifier sits on its own line."""
        self.copy_tree()
        self.write(
            "src/lib/ipc/spread.ts",
            """\
import {
  invoke,
  Channel,
} from "@tauri-apps/api/core";

export { invoke, Channel };
""",
        )
        result = self.run_gate()
        self.assert_only_finding(
            result,
            "src/lib/ipc/spread.ts:1: the module `@tauri-apps/api/core` is bound "
            "here, and R2 is zero imports of it under src/: that module is the one "
            "that hands out `invoke`",
        )

    def test_a_side_effect_import_of_the_channel_is_caught(self):
        self.copy_tree()
        self.write("src/lib/ipc/side-effect.ts", 'import "@tauri-apps/api/core";\n')
        result = self.run_gate()
        self.assert_only_finding(
            result,
            "src/lib/ipc/side-effect.ts:1: the module `@tauri-apps/api/core` is bound "
            "here, and R2 is zero imports of it under src/: that module is the one "
            "that hands out `invoke`",
        )

    def test_a_dynamic_import_of_the_channel_is_caught(self):
        self.copy_tree()
        self.write(
            "src/lib/ipc/late.ts",
            """\
export async function late() {
  const core = await import("@tauri-apps/api/core");
  return core.invoke("list_workspaces");
}
""",
        )
        result = self.run_gate()
        self.assert_only_finding(
            result,
            "src/lib/ipc/late.ts:2: the module `@tauri-apps/api/core` is bound "
            "here, and R2 is zero imports of it under src/: that module is the one "
            "that hands out `invoke`",
        )

    def test_a_re_export_of_the_channel_is_caught(self):
        self.copy_tree()
        self.write(
            "src/lib/ipc/re-export.ts",
            'export { invoke } from "@tauri-apps/api/core";\n',
        )
        result = self.run_gate()
        self.assert_only_finding(
            result,
            "src/lib/ipc/re-export.ts:1: the module `@tauri-apps/api/core` is bound "
            "here, and R2 is zero imports of it under src/: that module is the one "
            "that hands out `invoke`",
        )

    def test_another_tauri_module_is_not_the_channel(self):
        """`homeDir()` is the platform's core API and S3 has to let it through."""
        self.copy_tree()
        self.write(
            "src/lib/ipc/platform.ts",
            'import { homeDir } from "@tauri-apps/api/path";\n'
            'import { dirname } from "@tauri-apps/api/../api/core";\n'
            "export const where = async () => dirname(await homeDir());\n",
        )
        self.assert_no_finding(self.run_gate())

    # -- the gate's own contract ----------------------------------------------

    def test_one_finding_per_violation_and_the_copy_is_left_untouched(self):
        self.copy_tree()
        host = self.write(
            HOST_FILE_WITH_A_COMMAND,
            "#[tauri::command]\nfn a() {}\n\n#[tauri::command]\nfn b() {}\n",
        )
        frontend = self.write(
            "src/lib/ipc/commands.ts",
            'import { invoke } from "@tauri-apps/api/core";\n',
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

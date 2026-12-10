#!/usr/bin/env python3
"""Behaviour tests for scripts/check-claims.py (issue #77).

Run: python3 scripts/check_claims_test.py

Every test builds a throw-away tree in a fresh system temporary directory, runs the
gate through its command line (never its internals) and asserts the observable
effects: exit code, the text that names the claim and what moved, and that a failing
run leaves the tree untouched. The temporary directory is removed in teardown.

The four resolution kinds are each exercised on a fixture. The last section proves
the gate fails: a temporary copy of a manifest whose fact changes is flagged, first
as a fixture and then in the report's demonstrated-failure run.
"""

import hashlib
import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "check-claims.py"


def digest_of(value):
    return "sha256:" + hashlib.sha256(value.encode("utf-8")).hexdigest()


def toml_value(value):
    if isinstance(value, str):
        return json.dumps(value)
    if isinstance(value, list):
        return "[" + ", ".join(toml_value(item) for item in value) + "]"
    if isinstance(value, bool):
        return "true" if value else "false"
    raise TypeError(f"unsupported fixture value: {value!r}")


def inline_table(mapping):
    body = ", ".join(f"{key} = {toml_value(value)}" for key, value in mapping.items())
    return "{ " + body + " }"


def claim_text(
    claim_id,
    resolves,
    expects,
    digest=None,
    stated=("doc.md",),
    asserts="a fact worth pinning",
):
    if digest is None:
        digest = digest_of(expects)
    return "\n".join(
        [
            "[[claim]]",
            f"id = {toml_value(claim_id)}",
            f"stated = {toml_value(list(stated))}",
            f"asserts = {toml_value(asserts)}",
            f"resolves = {inline_table(resolves)}",
            f"expects = {toml_value(expects)}",
            f"digest = {toml_value(digest)}",
            "",
        ]
    )


def manifest_text(*claims):
    return "\n".join(claims)


CARGO_MINIMAL = """[package]
name = "{name}"
version = "0.1.0"
"""

SOURCE = """pub struct Widget;

pub fn run() {}

enum Hidden { A }

pub trait Port {}
"""

ENUM_SOURCE = """#[non_exhaustive]
pub enum Demo {
    /// doc comment
    Beta,
    Alpha,
    Gamma { value: u8 },
    Delta(u8, u8),
}
"""


class GateTest(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp(prefix="check-claims-"))
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)

    # -- helpers ---------------------------------------------------------------

    def write(self, rel, text):
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path

    def crate(self, name, dependencies=""):
        self.write(f"crates/{name}/Cargo.toml", CARGO_MINIMAL.format(name=name) + dependencies)

    def write_manifest(self, *claims):
        self.write("scripts/claims.toml", manifest_text(*claims))

    def run_gate(self, *args):
        return subprocess.run(
            [sys.executable, str(SCRIPT), "--root", str(self.root), *args],
            capture_output=True,
            text=True,
            timeout=120,
        )

    def snapshot(self):
        return {
            str(path.relative_to(self.root)): path.read_bytes()
            for path in sorted(self.root.rglob("*"))
            if path.is_file()
        }

    def assertNoWrites(self, before):
        self.assertEqual(before, self.snapshot(), "the gate must never modify the tree")

    # -- each resolution kind resolves on a fixture ----------------------------

    def test_cargo_edge_resolves_absent_and_present(self):
        self.crate("demo")
        self.crate("other")
        self.write_manifest(
            claim_text(
                "no-edge",
                {"kind": "cargo-edge", "from": "demo", "to": "other"},
                "absent",
            )
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("1 claim(s) checked, 1 digest(s) verified, 0 stale", result.stdout)

        self.crate(
            "demo",
            '\n[dependencies]\nother = { path = "../other" }\n',
        )
        self.write_manifest(
            claim_text(
                "has-edge",
                {"kind": "cargo-edge", "from": "demo", "to": "other"},
                "present: dependencies",
            )
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_cargo_edge_parses_the_manifest_instead_of_grepping_it(self):
        # A comment naming the crate is not an edge; a version-only entry is not a
        # path edge either.
        self.crate(
            "demo",
            "\n# other is deliberately absent\n[dependencies]\nother = \"1.0\"\n",
        )
        self.crate("other")
        self.write_manifest(
            claim_text(
                "no-edge",
                {"kind": "cargo-edge", "from": "demo", "to": "other"},
                "absent",
            )
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_cargo_edge_counts_a_dev_dependency_as_an_edge(self):
        self.crate(
            "demo",
            '\n[dev-dependencies]\nother = { path = "../other" }\n',
        )
        self.crate("other")
        self.write_manifest(
            claim_text(
                "dev-edge",
                {"kind": "cargo-edge", "from": "demo", "to": "other"},
                "present: dev-dependencies",
            )
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_enum_members_resolve_normalised_and_sorted(self):
        self.write("src/lib.rs", ENUM_SOURCE)
        self.write_manifest(
            claim_text(
                "demo-enum",
                {"kind": "enum-members", "file": "src/lib.rs", "name": "Demo"},
                "4 variant(s): Alpha, Beta, Delta, Gamma",
            )
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_symbol_exists_resolves_present_and_absent(self):
        self.write("src/lib.rs", SOURCE)
        self.write_manifest(
            claim_text(
                "run-exists",
                {"kind": "symbol-exists", "file": "src/lib.rs", "name": "run"},
                "present",
            ),
            claim_text(
                "gone-exists",
                {"kind": "symbol-exists", "file": "src/lib.rs", "name": "gone"},
                "absent",
            ),
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_count_resolves_normalised_stdout(self):
        self.write_manifest(
            claim_text(
                "six",
                {
                    "kind": "count",
                    "command": [
                        sys.executable,
                        "-c",
                        "print('6  '); print()",
                    ],
                },
                "6",
            )
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    # -- stale claim -----------------------------------------------------------

    def test_stale_digest_names_the_claim_where_it_is_stated_and_what_moved(self):
        self.crate("demo", '\n[dependencies]\nother = { path = "../other" }\n')
        self.crate("other")
        self.write_manifest(
            claim_text(
                "no-edge",
                {"kind": "cargo-edge", "from": "demo", "to": "other"},
                "absent",
                stated=("README.md", "docs/LAYERS.md"),
                asserts="demo does not depend on other",
            )
        )
        before = self.snapshot()
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        out = result.stdout
        self.assertIn("finding claim no-edge: stale", out)
        self.assertIn("stated: README.md, docs/LAYERS.md", out)
        self.assertIn("asserts: demo does not depend on other", out)
        self.assertIn(f"recorded digest: {digest_of('absent')}", out)
        self.assertIn(f"current digest:  {digest_of('present: dependencies')}", out)
        self.assertIn("recorded expects: 'absent'", out)
        self.assertIn("now resolves to:  'present: dependencies'", out)
        self.assertIn("the gate does not decide which moved", out)
        self.assertIn("1 claim(s) stale", out)
        self.assertNoWrites(before)

    def test_a_matching_digest_with_a_stale_expects_is_reported_as_inconsistent(self):
        self.crate("demo")
        self.crate("other")
        self.write_manifest(
            claim_text(
                "no-edge",
                {"kind": "cargo-edge", "from": "demo", "to": "other"},
                "present: dependencies",  # digest matches "absent" below...
                digest=digest_of("absent"),  # ...but the fact resolves to absent
            )
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("finding claim no-edge: inconsistent", result.stdout)
        self.assertIn("`expects` does not describe the fact", result.stdout)
        self.assertIn("now resolves to:  'absent'", result.stdout)

    # -- structural failures ---------------------------------------------------

    def test_manifest_that_does_not_parse_exits_two(self):
        self.write("scripts/claims.toml", "[[claim]\nid = 'broken'\n")
        result = self.run_gate()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("cannot parse TOML", result.stderr)

    def test_missing_manifest_exits_two(self):
        result = self.run_gate()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("manifest not found", result.stderr)

    def test_manifest_with_no_claims_exits_two(self):
        self.write("scripts/claims.toml", "# empty\n")
        result = self.run_gate()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("expected at least one [[claim]]", result.stderr)

    def test_resolution_whose_file_is_missing_exits_two(self):
        self.write_manifest(
            claim_text(
                "missing",
                {"kind": "symbol-exists", "file": "src/gone.rs", "name": "run"},
                "present",
            )
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("claim 'missing': src/gone.rs: file not found", result.stderr)

    def test_missing_cargo_manifest_exits_two(self):
        self.write_manifest(
            claim_text(
                "missing-crate",
                {"kind": "cargo-edge", "from": "nowhere", "to": "other"},
                "absent",
            )
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("crates/nowhere/Cargo.toml: file not found", result.stderr)

    def test_enum_that_does_not_exist_exits_two(self):
        self.write("src/lib.rs", SOURCE)
        self.write_manifest(
            claim_text(
                "missing-enum",
                {"kind": "enum-members", "file": "src/lib.rs", "name": "RelationKind"},
                "0 variant(s): ",
            )
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("no `enum RelationKind` declaration", result.stderr)

    def test_text_match_kind_is_refused(self):
        self.write("doc.md", "demo does not depend on other\n")
        self.write_manifest(
            claim_text(
                "prose",
                {"kind": "text-match", "pattern": "does not depend"},
                "present",
            )
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn('resolves.kind "text-match" is not supported', result.stderr)
        self.assertIn("resolves a resemblance, not a fact", result.stderr)

    def test_an_unknown_resolution_kind_is_refused(self):
        self.write_manifest(
            claim_text("odd", {"kind": "regex", "pattern": "x"}, "present")
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("resolves.kind 'regex' is not one of the four", result.stderr)

    def test_a_count_command_that_fails_exits_two(self):
        self.write_manifest(
            claim_text(
                "failing",
                {"kind": "count", "command": [sys.executable, "-c", "raise SystemExit(3)"]},
                "0",
            )
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("command exited 3", result.stderr)

    # -- `stated` names a document, never a line (decided 2026-12-10) ---------

    def test_a_path_only_stated_passes(self):
        self.crate("demo")
        self.crate("other")
        self.write("docs/LAYERS.md", "demo does not depend on other\n")
        self.write("README.md", "demo does not depend on other\n")
        self.write_manifest(
            claim_text(
                "no-edge",
                {"kind": "cargo-edge", "from": "demo", "to": "other"},
                "absent",
                stated=("README.md", "docs/LAYERS.md"),
            )
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("1 claim(s) checked, 1 digest(s) verified, 0 stale", result.stdout)

    def test_a_stated_entry_that_names_a_line_exits_two(self):
        self.crate("demo")
        self.crate("other")
        self.write_manifest(
            claim_text(
                "no-edge",
                {"kind": "cargo-edge", "from": "demo", "to": "other"},
                "absent",
                stated=("README.md:280",),
            )
        )
        before = self.snapshot()
        result = self.run_gate()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("`stated` entry 'README.md:280' names a line", result.stderr)
        self.assertIn("`stated` names a document and never a line", result.stderr)
        self.assertIn("rots every time the document above it grows", result.stderr)
        self.assertNotIn("claim(s) checked", result.stdout)
        self.assertNoWrites(before)

    def test_a_stated_entry_that_names_a_range_exits_two(self):
        self.crate("demo")
        self.crate("other")
        self.write_manifest(
            claim_text(
                "no-edge",
                {"kind": "cargo-edge", "from": "demo", "to": "other"},
                "absent",
                stated=("docs/LAYERS.md:163-165",),
            )
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("`stated` entry 'docs/LAYERS.md:163-165' names a line", result.stderr)
        self.assertIn("`stated` names a document and never a line", result.stderr)

    def test_a_stated_entry_that_names_a_list_of_lines_exits_two(self):
        self.crate("demo")
        self.crate("other")
        self.write_manifest(
            claim_text(
                "no-edge",
                {"kind": "cargo-edge", "from": "demo", "to": "other"},
                "absent",
                stated=("README.md:280, 282",),
            )
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("`stated` entry 'README.md:280, 282' names a line", result.stderr)
        self.assertIn("`stated` names a document and never a line", result.stderr)

    def test_a_digest_without_the_sha256_prefix_exits_two(self):
        self.write_manifest(
            claim_text(
                "bad-digest",
                {"kind": "cargo-edge", "from": "demo", "to": "other"},
                "absent",
                digest="0000",
            )
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("`digest` must start with 'sha256:'", result.stderr)

    # -- options preserved -----------------------------------------------------

    def test_quiet_suppresses_the_summary_but_not_the_findings(self):
        self.crate("demo", '\n[dependencies]\nother = { path = "../other" }\n')
        self.crate("other")
        self.write_manifest(
            claim_text(
                "no-edge",
                {"kind": "cargo-edge", "from": "demo", "to": "other"},
                "absent",
            )
        )
        result = self.run_gate("--quiet")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("finding claim no-edge: stale", result.stdout)
        self.assertNotIn("claim(s) checked", result.stdout)
        self.assertNotIn("check-claims: OK", result.stdout)

    # -- S4: the gate is shown failing ----------------------------------------

    def test_cargo_edge_flipping_from_absent_to_present_is_caught(self):
        self.crate("demo")
        self.crate("other")
        self.write_manifest(
            claim_text(
                "no-edge",
                {"kind": "cargo-edge", "from": "demo", "to": "other"},
                "absent",
            )
        )
        first = self.run_gate()
        self.assertEqual(first.returncode, 0, first.stdout + first.stderr)

        # The fact changes; the manifest is untouched.
        self.crate("demo", '\n[dependencies]\nother = { path = "../other" }\n')
        second = self.run_gate()
        self.assertEqual(second.returncode, 1, second.stdout + second.stderr)
        self.assertIn("finding claim no-edge: stale", second.stdout)
        self.assertIn("now resolves to:  'present: dependencies'", second.stdout)


if __name__ == "__main__":
    unittest.main(verbosity=2)

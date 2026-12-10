#!/usr/bin/env python3
"""Behaviour tests for scripts/check-skills.py (issue #72, T10).

Run: python3 scripts/check_skills_test.py

Every test builds a throw-away tree in a fresh system temporary directory, runs the
gate through its command line (never its internals) and asserts the observable
effects: exit code, the exact finding text, and that a failing run leaves the tree
untouched.  The temporary directory is removed in teardown, so the tests never mutate
the real tree and never depend on the skills being written in parallel.
"""

import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "check-skills.py"

SKILLS = ".agents/skills"
INDEX = "AGENTS.md"

HEADERS_EN = ("If you are going to\u2026", "Read", "Done when")
SKILL_HEADER = "Read"


def agents_text(*names, headers=HEADERS_EN):
    """AGENTS.md whose routing table lists `names`, with the given header columns."""
    skill_header = next(header for header in headers if header == SKILL_HEADER)

    def row(name):
        cells = []
        for header in headers:
            if header == skill_header:
                cells.append(f"`{name}`")
            elif header == headers[0]:
                cells.append("do a thing")
            else:
                cells.append("the reader can say it is done")
        return "| " + " | ".join(cells) + " |"

    lines = [
        "# AGENTS.md",
        "",
        "## 1. Project context",
        "",
        "What this project is.",
        "",
        "## 2. Routing table",
        "",
        "| " + " | ".join(headers) + " |",
        "| " + " | ".join("---" for _ in headers) + " |",
    ]
    lines += [row(name) for name in names]
    return "\n".join(lines) + "\n"


def skill_text(name, description="Use when declaring new work; done when the PR names the issue."):
    return f"---\nname: {name}\ndescription: {description}\n---\n\n# {name}\n\nBody.\n"


class GateTest(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp(prefix="check-skills-"))
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)

    # -- helpers ---------------------------------------------------------------

    def write(self, rel, text):
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path

    def write_skill(self, directory, text=None):
        return self.write(f"{SKILLS}/{directory}/SKILL.md", text or skill_text(directory))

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

    # -- F1/F2: frontmatter and identity --------------------------------------

    def test_passes_when_every_skill_declares_itself_and_has_a_row(self):
        self.write(INDEX, agents_text("ceremony", "claims"))
        self.write_skill("ceremony")
        self.write_skill("claims")
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertNotIn("finding ", result.stdout)
        self.assertIn("check-skills: F1 frontmatter: 2 skill file(s) checked, 0 violation(s)", result.stdout)
        self.assertIn("check-skills: R2 every row names a skill: 2 row(s) checked, 0 violation(s)", result.stdout)
        self.assertIn("check-skills: OK", result.stdout)

    def test_fails_when_a_skill_has_no_frontmatter(self):
        self.write(INDEX, agents_text("ceremony"))
        self.write_skill("ceremony", "# Ceremony\n\nBody.\n")
        before = self.snapshot()
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn(
            "finding F1: .agents/skills/ceremony/SKILL.md:1: no YAML frontmatter: "
            "the file does not start with a '---' line",
            result.stdout,
        )
        self.assertIn("check-skills: 1 violation(s); see the findings above", result.stdout)
        self.assertNoWrites(before)

    def test_fails_when_the_name_does_not_match_its_directory(self):
        self.write(INDEX, agents_text("ceremony"))
        self.write_skill("ceremony", skill_text("authored"))
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn(
            'finding F2: .agents/skills/ceremony/SKILL.md:2: expected name "ceremony" '
            '(its directory), found name "authored"',
            result.stdout,
        )

    def test_fails_when_a_frontmatter_field_is_missing(self):
        self.write(INDEX, agents_text("ceremony"))
        self.write_skill("ceremony", "---\nname: ceremony\n---\n\n# Ceremony\n")
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn(
            "expected a `description` field in the YAML frontmatter, found none",
            result.stdout,
        )
        self.assertNotIn("`name` field", result.stdout)

    def test_fails_when_a_description_is_empty(self):
        self.write(INDEX, agents_text("ceremony"))
        self.write_skill("ceremony", '---\nname: ceremony\ndescription: ""\n---\n')
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("the `description` field is empty", result.stdout)

    def test_fails_when_a_skill_directory_has_no_skill_file(self):
        self.write(INDEX, agents_text("ceremony"))
        (self.root / SKILLS / "ceremony").mkdir(parents=True)
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn(
            "expected a SKILL.md file with YAML frontmatter, found no such file",
            result.stdout,
        )

    # -- R1/R2: the routing table and the tree --------------------------------

    def test_fails_on_an_orphan_skill(self):
        self.write(INDEX, agents_text("ceremony"))
        self.write_skill("ceremony")
        self.write_skill("claims")
        before = self.snapshot()
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn(
            'finding R1: .agents/skills/claims/SKILL.md:1: expected a row naming "claims" '
            f"in the routing table of {INDEX}, found no such row",
            result.stdout,
        )
        self.assertNoWrites(before)

    def test_fails_on_a_dangling_row(self):
        self.write(INDEX, agents_text("ceremony", "claims-auditor"))
        self.write_skill("ceremony")
        before = self.snapshot()
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertRegex(result.stdout, rf"finding R2: {INDEX}:\d+: expected a skill directory "
                                        rf"\.agents/skills/claims-auditor/, found no such skill")
        self.assertIn('the row names "claims-auditor"', result.stdout)
        self.assertNoWrites(before)

    def test_fails_when_the_routing_table_misses_a_column(self):
        self.write(INDEX, agents_text("ceremony", headers=HEADERS_EN[:2]))
        self.write_skill("ceremony")
        result = self.run_gate()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertEqual(result.stdout, "")
        self.assertIn("check-skills: cannot evaluate the tree:", result.stderr)
        self.assertIn("no routing table", result.stderr)
        self.assertIn("Done when", result.stderr)

    def test_fails_when_the_third_column_is_not_the_exit_condition(self):
        self.write(INDEX, agents_text("ceremony", headers=("Trigger", "Read", "Notes")))
        self.write_skill("ceremony")
        result = self.run_gate()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertEqual(result.stdout, "")
        self.assertIn("no routing table", result.stderr)

    def test_accepts_a_reworded_trigger_column(self):
        self.write(INDEX, agents_text("ceremony", headers=("Trigger", "Read", "Done when")))
        self.write_skill("ceremony")
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("check-skills: OK", result.stdout)

    def test_fails_when_a_row_does_not_name_one_backticked_bare_skill(self):
        self.write(
            INDEX,
            agents_text("ceremony")
            + "| do a thing | ceremony and claims | done |\n"
            + "| do a thing | `ceremony claims` | done |\n",
        )
        self.write_skill("ceremony")
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertRegex(result.stdout, rf"finding R2: {INDEX}:\d+: expected one backticked "
                                        rf"bare skill name in the 'Read' column")
        self.assertIn("found 'ceremony and claims'", result.stdout)
        self.assertIn("found '`ceremony claims`'", result.stdout)
        self.assertIn("check-skills: 2 violation(s); see the findings above", result.stdout)

    def test_a_row_with_a_different_cell_count_is_a_structural_failure(self):
        self.write(
            INDEX,
            agents_text("ceremony")
            + "| do a thing | `claims` |\n",
        )
        self.write_skill("ceremony")
        result = self.run_gate()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("expected 3 table cells like the header, found 2", result.stderr)

    def test_two_routing_tables_are_a_structural_failure(self):
        self.write(INDEX, agents_text("ceremony") + "\n" + agents_text("claims").split("## 2.")[1])
        self.write_skill("ceremony")
        result = self.run_gate()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("two tables carry the routing header", result.stderr)

    # -- structural preconditions --------------------------------------------

    def test_missing_skills_directory_is_a_structural_failure(self):
        self.write(INDEX, agents_text("ceremony"))
        result = self.run_gate()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn(".agents/skills/: not found", result.stderr)

    def test_missing_agents_md_is_a_structural_failure(self):
        self.write_skill("ceremony")
        result = self.run_gate()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("AGENTS.md: not found", result.stderr)

    # -- the option this gate shares with check-docs.py ------------------------

    def test_quiet_suppresses_the_summary_but_not_the_findings(self):
        self.write(INDEX, agents_text("ceremony", "claims-auditor"))
        self.write_skill("ceremony")
        result = self.run_gate("--quiet")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("finding R2: ", result.stdout)
        self.assertNotIn("check-skills: F1 frontmatter", result.stdout)
        self.assertNotIn("check-skills: OK", result.stdout)


if __name__ == "__main__":
    unittest.main(verbosity=2)

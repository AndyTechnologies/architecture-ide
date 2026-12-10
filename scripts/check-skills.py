#!/usr/bin/env python3
"""Skill-index gate: does AGENTS.md route to exactly the skills that exist?

Run:
    python3 scripts/check-skills.py                # F1, F2, R1 and R2 enforced
    python3 scripts/check-skills.py --quiet        # no summary; findings are still printed
    python3 scripts/check-skills.py --root DIR     # evaluate a different tree (used by the tests)

Exit codes: 0 = no violation, 1 = at least one violation, 2 = the gate could not
evaluate the tree (AGENTS.md or .agents/skills/ is missing, the routing table lost a
column or a row changed shape; fix the tree, do not relax the parser).

What it checks

  F1  Frontmatter: every directory under .agents/skills/ holds a SKILL.md whose YAML
      frontmatter declares `name` and `description`, and the description is not empty.
  F2  Identity: the frontmatter `name` equals the directory name. The directory name is
      the identifier the routing table uses, so a mismatch would make the index point at
      one skill and load another.
  R1  Orphan skill: every skill directory has a row in the routing table of AGENTS.md.
      A skill nobody can be routed to is a skill nobody reads.
  R2  Dangling row: every routing row names a skill that exists. A row naming a skill
      that is not in the tree sends the reader to nothing.

Both index directions are errors, not warnings, because the table is the only index
this repository has: an orphan skill and a dangling row are the same defect seen from
opposite sides, and a warning would let the index decay back into prose.

Exit code 2 is reserved for a tree whose shape stops the evaluation: no AGENTS.md, no
`.agents/skills/`, a routing table without its three columns, a row whose cell count
differs from its header, or a table with no rows. Defects inside a skill file (absent
frontmatter, a missing field, a name that disagrees with its directory) stay exit 1 so
one run reports every finding of the tree, not only the first one.

The routing table is found by what its columns mean, not by its section number or its
prose, so the gate keeps working when AGENTS.md renumbers its sections or rewords a
column: the table is the one with exactly three columns whose second column names the
skill to read and whose third names the exit condition, matching the English header
AGENTS.md carries (`| If you are going to… | Read | Done when |`). Column one is free
prose and a trailing ellipsis is punctuation, but the second column's value must be one
backticked bare skill name — the directory name, which is the identifier both index
directions compare.
"""

import argparse
import re
import sys
import unicodedata
from pathlib import Path

SKILLS_DIR = ".agents/skills"
SKILL_FILE = "SKILL.md"
INDEX = "AGENTS.md"

ROUTING_COLUMNS = 3
SKILL_COLUMN_HEADER = ("read", "lee")
EXIT_CONDITION_HEADER = ("when", "cuando")
SKILL_NAME = re.compile(r"^[a-z0-9][a-z0-9-]*$")
EXPECTED_HEADER = "| If you are going to\u2026 | Read | Done when |"

SEPARATOR = re.compile(r"\|(\s*:?-+:?\s*\|)+")
KEY_LINE = re.compile(r"^([A-Za-z0-9_.-]+):[ \t]*(.*)$")
BACKTICKED = re.compile(r"`([^`]+)`")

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
        return f"{self.check}: {self.location}: expected {self.expected}, found {self.found}"


def normalize(text):
    """Compare a column name, not its spelling: case, accents and punctuation are free."""
    decomposed = unicodedata.normalize("NFD", text)
    unaccented = "".join(char for char in decomposed if not unicodedata.combining(char))
    return re.sub(r"[^a-z0-9]", "", unaccented.lower())


def read_lines(path):
    return path.read_text(encoding="utf-8", errors="replace").splitlines()


def table_cells(line):
    return [cell.strip() for cell in line.strip().strip("|").split("|")]


def is_separator(line):
    return bool(SEPARATOR.fullmatch(line.strip()))


def routing_skill_column(cells):
    """The skill column index when `cells` is a routing header, else None.

    The table is found by what its columns mean, not by the prose they use, because
    S1 fixes the meaning (what to read when you are about to do something, and what
    being finished means) while the wording of column one is free prose: exactly three
    columns, the second naming the skill to read and the third naming the exit
    condition.  A trailing ellipsis is punctuation, not part of any comparison.  A
    table that lost the exit-condition column is not the index and stops the gate
    instead of silently comparing half an index.
    """
    if len(cells) != ROUTING_COLUMNS:
        return None
    if not normalize(cells[0]):
        return None
    if normalize(cells[1]) not in SKILL_COLUMN_HEADER:
        return None
    if not any(word in normalize(cells[2]) for word in EXIT_CONDITION_HEADER):
        return None
    return 1


def find_routing_table(lines):
    """Return (header index, header cells, skill column) for the one routing table."""
    found = []
    for index in range(len(lines) - 1):
        if not lines[index].strip().startswith("|"):
            continue
        if not is_separator(lines[index + 1]):
            continue
        cells = table_cells(lines[index])
        skill_column = routing_skill_column(cells)
        if skill_column is not None:
            found.append((index, cells, skill_column))
    if not found:
        raise GateError(
            f"{INDEX}: no routing table with the routing columns; the gate finds the "
            f"table by what its columns mean, so a table that is not exactly three "
            f"columns (trigger, skill to read, exit condition) stops it. Expected:\n"
            f"  {EXPECTED_HEADER}"
        )
    if len(found) > 1:
        first, second = found[0][0] + 1, found[1][0] + 1
        raise GateError(
            f"{INDEX}:{first} and {INDEX}:{second}: two tables carry the routing "
            f"header; the gate cannot tell which one is the index"
        )
    return found[0]


def parse_rows(lines, header_index, width):
    """Return [(cells, lineno)] for the table rows below the header."""
    rows = []
    for index in range(header_index + 2, len(lines)):
        if not lines[index].strip().startswith("|"):
            break
        cells = table_cells(lines[index])
        if len(cells) != width:
            raise GateError(
                f"{INDEX}:{index + 1}: expected {width} table cells like the header, "
                f"found {len(cells)}"
            )
        rows.append((cells, index + 1))
    if not rows:
        raise GateError(f"{INDEX}:{header_index + 2}: the routing table has no rows")
    return rows


def row_skill(cell):
    """The skill name a routing cell names, or None when it is not one bare name.

    The second column's value must be exactly one backticked bare skill name: the
    directory it points at is the identifier R1 and R2 compare, so `ceremony and
    claims`, a bare `ceremony` or an empty cell is a defect of the row, not two rows.
    """
    names = [name.strip() for name in BACKTICKED.findall(cell)]
    if len(names) != 1 or not SKILL_NAME.fullmatch(names[0]):
        return None
    return names[0]


def unquote(value):
    value = value.strip()
    if len(value) >= 2 and value[0] == value[-1] and value[0] in "\"'":
        return value[1:-1]
    return value


def parse_frontmatter(path):
    """Return ({key: (value, lineno)}, [(lineno, problem)]) for a SKILL.md.

    Only the flat subset this gate needs is understood: `key: value` at column zero
    and, for a folded or literal block (`key: >`), the indented lines that follow.  An
    unreadable frontmatter is a problem of that skill, not a reason to stop the run.
    """
    lines = read_lines(path)
    if not lines or lines[0].strip() != "---":
        return {}, [(1, "no YAML frontmatter: the file does not start with a '---' line")]
    fields = {}
    index = 1
    while index < len(lines):
        line = lines[index]
        if line.strip() == "---":
            return fields, []
        if not line.strip() or line.lstrip().startswith("#"):
            index += 1
            continue
        match = KEY_LINE.match(line)
        if not match:
            return fields, [
                (
                    index + 1,
                    f"the frontmatter line {line.strip()!r} is not a 'key: value' pair",
                )
            ]
        key, value = match.group(1), match.group(2).strip()
        lineno = index + 1
        if value in (">", "|", ">-", "|-", ">+", "|+"):
            block = []
            index += 1
            while index < len(lines) and lines[index].strip() != "---":
                if lines[index].strip() and not lines[index].startswith((" ", "\t")):
                    break
                block.append(lines[index].strip())
                index += 1
            value = " ".join(part for part in block if part)
        else:
            index += 1
        fields[key] = (unquote(value), lineno)
    return fields, [(1, "the YAML frontmatter is not closed by a '---' line")]


def read_skills(root):
    """Return [(directory name, SKILL.md path)] for every skill directory, sorted."""
    directory = root / SKILLS_DIR
    if not directory.is_dir():
        raise GateError(f"{SKILLS_DIR}/: not found")
    skills = [
        (entry.name, entry / SKILL_FILE) for entry in sorted(directory.iterdir()) if entry.is_dir()
    ]
    if not skills:
        raise GateError(f"{SKILLS_DIR}/: no skill directory; there is nothing to index")
    return skills


def check_skills(root, skills):
    """F1 and F2: the frontmatter of every skill declares its identity."""
    violations = []
    for directory_name, path in skills:
        relative = path.relative_to(root).as_posix()
        if not path.is_file():
            violations.append(
                Violation(
                    "F1",
                    f"{relative}:1",
                    message="expected a SKILL.md file with YAML frontmatter, found no such file",
                )
            )
            continue
        fields, problems = parse_frontmatter(path)
        if problems:
            for lineno, problem in problems:
                violations.append(Violation("F1", f"{relative}:{lineno}", message=problem))
            continue
        name = fields.get("name")
        description = fields.get("description")
        if name is None:
            violations.append(
                Violation(
                    "F1",
                    f"{relative}:1",
                    message="expected a `name` field in the YAML frontmatter, found none",
                )
            )
        if description is None:
            violations.append(
                Violation(
                    "F1",
                    f"{relative}:1",
                    message="expected a `description` field in the YAML frontmatter, found none",
                )
            )
        elif not description[0].strip():
            violations.append(
                Violation(
                    "F1",
                    f"{relative}:{description[1]}",
                    message="the `description` field is empty; say what triggers the skill "
                    "and what its finished condition is",
                )
            )
        if name is not None and name[0] != directory_name:
            violations.append(
                Violation(
                    "F2",
                    f"{relative}:{name[1]}",
                    f'name "{directory_name}" (its directory)',
                    f'name "{name[0]}"',
                )
            )
    return violations


def check_index(root, skills):
    """R1 and R2: the routing table and the tree name each other's skills."""
    path = root / INDEX
    if not path.is_file():
        raise GateError(f"{INDEX}: not found")
    lines = read_lines(path)
    header_index, header_cells, skill_column = find_routing_table(lines)
    rows = parse_rows(lines, header_index, len(header_cells))
    skill_header = header_cells[skill_column]

    violations, listed = [], {}
    for cells, lineno in rows:
        name = row_skill(cells[skill_column])
        if name is None:
            violations.append(
                Violation(
                    "R2",
                    f"{INDEX}:{lineno}",
                    f"one backticked bare skill name in the {skill_header!r} column",
                    repr(cells[skill_column]),
                )
            )
            continue
        listed.setdefault(name, lineno)

    existing = {directory_name for directory_name, _path in skills}
    for name, lineno in sorted(listed.items()):
        if name not in existing:
            violations.append(
                Violation(
                    "R2",
                    f"{INDEX}:{lineno}",
                    f"a skill directory {SKILLS_DIR}/{name}/",
                    f'no such skill (the row names "{name}")',
                )
            )
    for directory_name, _path in skills:
        if directory_name not in listed:
            violations.append(
                Violation(
                    "R1",
                    f"{SKILLS_DIR}/{directory_name}/{SKILL_FILE}:1",
                    f'a row naming "{directory_name}" in the routing table of {INDEX}',
                    "no such row",
                )
            )
    return violations, rows


def main(argv):
    parser = argparse.ArgumentParser(
        description="Fail when AGENTS.md and .agents/skills/ disagree about the skill index.",
    )
    parser.add_argument(
        "--root",
        default=str(Path(__file__).resolve().parent.parent),
        help="repository root to evaluate (default: the parent of scripts/)",
    )
    parser.add_argument(
        "--quiet",
        action="store_true",
        help="print no summary; findings are still printed",
    )
    args = parser.parse_args(argv)

    root = Path(args.root).resolve()
    try:
        skills = read_skills(root)
        skill_findings = check_skills(root, skills)
        index_findings, rows = check_index(root, skills)
    except GateError as error:
        print(f"check-skills: cannot evaluate the tree: {error}", file=sys.stderr)
        return EXIT_STRUCTURAL

    findings = skill_findings + index_findings
    for violation in findings:
        print(f"finding {violation.render()}")

    if not args.quiet:
        f1 = sum(1 for violation in skill_findings if violation.check == "F1")
        f2 = sum(1 for violation in skill_findings if violation.check == "F2")
        r1 = sum(1 for violation in index_findings if violation.check == "R1")
        r2 = sum(1 for violation in index_findings if violation.check == "R2")
        print(f"check-skills: F1 frontmatter: {len(skills)} skill file(s) checked, "
              f"{f1} violation(s)")
        print(f"check-skills: F2 name matches directory: {len(skills)} skill(s) checked, "
              f"{f2} violation(s)")
        print(f"check-skills: R1 every skill has a row: {len(skills)} skill(s) checked, "
              f"{r1} violation(s)")
        print(f"check-skills: R2 every row names a skill: {len(rows)} row(s) checked, "
              f"{r2} violation(s)")

    if findings:
        print(f"check-skills: {len(findings)} violation(s); see the findings above")
        return EXIT_VIOLATION
    if not args.quiet:
        print("check-skills: OK")
    return EXIT_OK


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

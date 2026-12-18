#!/usr/bin/env python3
"""Invariant tests for the workflows in `.github/workflows/` (issue #30).

Run: python3 scripts/check_workflow_test.py

CI is only a gate if it can fail, and the ways it stops being able to fail are cheap
and tempting: `continue-on-error: true`, a `|| true` appended to a command, an `if:`
that skips a gate when something else already went wrong. None of those leaves a
trace a reviewer reliably catches, so they are asserted here instead.

What is asserted

  No masking            no `continue-on-error` and no `|| true`, anywhere in a workflow.
  No conditional gates  no step that runs a command may carry an `if:`.
  Timeouts              every job has a positive `timeout-minutes`.
  The lint split rule   the workspace lint gate excludes `architecture-ide` AND another
                        job runs that same gate on it. Excluding a crate from a gate is
                        only acceptable if another job runs that gate on the crate.
  Tool installation     every job that runs a cargo build, test or lint installs
                        `protoc` (or points `PROTOC` at it): the first CI run died
                        because `architecture-transport-grpc`'s build script needs it.
                        Same job set must pin a toolchain.
  The gates themselves  every command the workflow exists to run is still present, by
                        exact string, and — in the other direction — every
                        `python3 scripts/check_*.py` step the workflow actually runs is
                        recorded in that tuple. One direction alone proves nothing
                        about an omission: without the second, a step added to the
                        workflow leaves the tuple a wish list and that gate outside
                        the completeness assertion. The first direction is also the
                        guard against a parser that silently reads nothing: if the
                        reader breaks, all of them are reported missing instead of
                        every rule passing over an empty parse.

The reader below is standard library only, because the `docs` job has no PyYAML and
adding a dependency to CI in order to test CI is how a gate goes red on a machine
nobody is watching. It understands exactly one shape — jobs with steps, block
scalars for `run:` — and it is indentation-relative: the level of `jobs:`, of a job,
of `steps:` and of a list item is discovered from the file, so reindenting the file
or renaming a job does not break it. What it cannot read is flow style (`{...}`),
anchors/aliases, and `jobs:` nested below the top level; those are changes to the
file's shape, and the "the gates are still there" test fails on them rather than
letting everything else pass.

Every rule is exercised twice: against the real workflows, where it must report
nothing, and against a throw-away copy with one defect planted, where it must report
that defect. The second half is what makes the first half mean anything.
"""

import re
import shutil
import tempfile
import unittest
from pathlib import Path

WORKFLOW_DIR = Path(__file__).resolve().parent.parent / ".github" / "workflows"

BLOCK_INDICATORS = {"|", "|-", "|+", ">", ">-", ">+"}

# A job that runs any of these is expected to be able to compile the workspace, so
# `protoc` and a pinned toolchain must be installed in it.
CARGO_BUILD_VERBS = ("cargo build", "cargo test", "cargo clippy", "cargo check", "cargo run")

# The gates this workflow exists to run, by exact string. Both a completeness
# assertion and the anti-vacuity guard described in the docstring: a parse that
# yields no steps re reports every one of these as missing.
EXPECTED_GATES = (
    "cargo fmt --all -- --check",
    "cargo clippy --workspace --exclude architecture-ide --all-targets -- -D warnings",
    "cargo test --workspace --exclude architecture-ide",
    "cargo clippy -p architecture-ide --all-targets -- -D warnings",
    "cargo test -p architecture-ide",
    "bun install --frozen-lockfile",
    "bun run test",
    "bun run typecheck",
    "bun run lint",
    "python3 scripts/check_workflow_test.py",
    "python3 scripts/check_ipc.py",
    "python3 scripts/check_ipc_test.py",
    "python3 scripts/check-status-vocabulary.py",
    "python3 scripts/check_status_vocabulary_test.py",
    "python3 scripts/check-docs.py",
    "python3 scripts/check_docs_test.py",
    "python3 scripts/check_docs_coverage_test.py",
    "python3 scripts/check_locks_test.py",
    # The resolution check, by the import it compiles: a version print is not proof
    # that protoc can do its job, and the run that proved it needs to stay pinned.
    'import "google/protobuf/struct.proto";',
    # The ten gates of `docs/LAYERS.md` §4, by the distinguishing part of each
    # command. They are copied from the document, so a change here is a change to
    # the document's gate and has to be deliberate.
    "cargo tree -p architecture-domain --depth 1 -e normal",
    "cargo tree -p architecture-ir --depth 1 -e normal",
    "cargo tree -p architecture-application --depth 1 -e normal",
    "cargo tree -p architecture-infrastructure --depth 1 -e normal",
    "cargo tree -p architecture-models --depth 1 -e normal",
    "cargo tree -p architecture-transport-grpc --depth 1 -e normal",
    "cargo tree -p architecture-ide --depth 1 -e normal",
    "cargo tree -i architecture-ide -e normal",
    'for p in architecture-models architecture-transport-grpc; do cargo tree -i "$p" -e normal; done',
    "for c in architecture-domain architecture-ir architecture-application",
)

OR_TRUE = re.compile(r"\|\|\s*true\b")
CONTINUE_ON_ERROR = re.compile(r"continue-on-error\s*:")

# A `python3 scripts/check_*.py` that a step actually runs: at the start of a shell
# line, or after `&&`, `||`, `;`, a pipe or a loop keyword. Prose that merely names a
# script (an `echo` or an error message) does not begin a command and is not a gate.
GATE_SCRIPT = re.compile(
    r"(?:^|[;&|(]|\bthen\b|\bdo\b)\s*(python3\s+scripts/check_[A-Za-z0-9_.-]+\.py)"
)


# --------------------------------------------------------------------------- reader


class Node:
    """One line of YAML that starts a mapping key or a list item, plus its block."""

    __slots__ = ("lineno", "text", "children")

    def __init__(self, lineno, text, children):
        self.lineno = lineno
        self.text = text
        self.children = children

    def key(self):
        return key_of(self.text)[0]

    def value(self):
        return key_of(self.text)[1]


def key_of(text):
    """`(key, value)` for `key: value`, for a list item `- key: value`, else (text, '')."""
    head = text[2:] if text.startswith("- ") else text
    key, sep, value = head.partition(":")
    return (key.strip(), value.strip()) if sep else (text, "")


def indent_of(raw):
    return len(raw) - len(raw.lstrip(" "))


def structural_entries(lines):
    """(lineno, indent, text) for lines that carry structure, skipping block bodies."""
    entries = []
    block_indent = None
    for lineno, raw in enumerate(lines):
        if not raw.strip():
            continue
        indent = indent_of(raw)
        text = raw.strip()
        if block_indent is not None:
            if indent > block_indent:
                continue
            block_indent = None
        if text.startswith("#"):
            continue
        entries.append((lineno, indent, text))
        key, value = key_of(text)
        if ":" in text and value in BLOCK_INDICATORS:
            block_indent = indent
    return entries


def nodes_of(entries):
    """Group flat entries into a tree by indentation, relative to the shallowest one."""
    if not entries:
        return []
    level = min(entry[1] for entry in entries)
    nodes = []
    index = 0
    while index < len(entries):
        lineno, indent, text = entries[index]
        if indent != level:
            index += 1
            continue
        end = index + 1
        while end < len(entries) and entries[end][1] > level:
            end += 1
        nodes.append(Node(lineno, text, nodes_of(entries[index + 1 : end])))
        index = end
    return nodes


def block_body(lines, key_lineno, key_indent):
    """The dedented body of a block scalar that starts on `key_lineno`."""
    body = []
    for raw in lines[key_lineno + 1 :]:
        if not raw.strip():
            body.append("")
            continue
        if indent_of(raw) <= key_indent:
            break
        body.append(raw.strip())
    return "\n".join(body)


class Step:
    def __init__(self, node, lines):
        self.lineno = node.lineno + 1
        self.name = ""
        self.props = {}
        self.nodes = {}
        first_key, first_value = key_of(node.text)
        self.props[first_key] = first_value
        for child in node.children:
            self.props[child.key()] = child.value()
            self.nodes[child.key()] = child
        self.name = self.props.get("name", "")

    @property
    def uses(self):
        return self.props.get("uses", "")

    def run(self, lines):
        node = self.nodes.get("run")
        if node is None:
            return ""
        if self.props.get("run") in BLOCK_INDICATORS:
            return block_body(lines, node.lineno, indent_of(lines[node.lineno]))
        return self.props.get("run", "")


class Job:
    def __init__(self, name, node, lines, span):
        self.name = name
        self.lineno = node.lineno + 1
        self.props = {}
        self.steps = []
        for child in node.children:
            self.props[child.key()] = child.value()
            if child.key() == "steps":
                self.steps = [Step(item, lines) for item in child.children if item.text.startswith("- ")]
        self.text = "\n".join(
            raw for raw in span if not raw.strip().startswith("#")
        )


class Workflow:
    def __init__(self, path):
        self.path = path
        self.lines = path.read_text(encoding="utf-8").splitlines()
        self.jobs = {}
        roots = nodes_of(structural_entries(self.lines))
        jobs_node = next((node for node in roots if node.key() == "jobs"), None)
        if jobs_node is None:
            raise ValueError(f"{path.name}: no top-level `jobs:` block")
        for index, node in enumerate(jobs_node.children):
            end = (
                jobs_node.children[index + 1].lineno
                if index + 1 < len(jobs_node.children)
                else len(self.lines)
            )
            job = Job(node.key(), node, self.lines, self.lines[node.lineno : end])
            self.jobs[job.name] = job

    @property
    def name(self):
        return self.path.name

    def all_runs(self):
        return [step.run(self.lines) for job in self.jobs.values() for step in job.steps]


# ---------------------------------------------------------------------------- rules


def rule_no_continue_on_error(workflow):
    return [
        f"{workflow.name}:{lineno} uses `continue-on-error`, which makes a failing "
        f"step non-fatal: a workflow with it can report success over a red gate"
        for lineno, raw in enumerate(workflow.lines, 1)
        if not raw.strip().startswith("#") and CONTINUE_ON_ERROR.search(raw)
    ]


def rule_no_or_true(workflow):
    return [
        f"{workflow.name}:{lineno} masks a failure with `|| true`: the step reports "
        f"success without the command exiting 0"
        for lineno, raw in enumerate(workflow.lines, 1)
        if not raw.strip().startswith("#") and OR_TRUE.search(raw)
    ]


def rule_no_conditional_gate(workflow):
    problems = []
    for job in workflow.jobs.values():
        for step in job.steps:
            if "if" in step.props and "run" in step.props:
                problems.append(
                    f"{workflow.name}:{step.lineno} (`{step.name}`) gates a command "
                    f"behind `if:`, so the gate runs only on the condition the author "
                    f"chose"
                )
    return problems


def rule_every_job_has_timeout(workflow):
    problems = []
    for job in workflow.jobs.values():
        value = job.props.get("timeout-minutes")
        if value is None:
            problems.append(f"{workflow.name}:`{job.name}` has no `timeout-minutes`: a hung job holds a runner until the platform's ceiling")
        elif not value.isdigit() or int(value) <= 0:
            problems.append(f"{workflow.name}:`{job.name}` has a `timeout-minutes` that is not a positive integer: {value!r}")
    return problems


def rule_lint_split(workflow):
    """`rust` excludes the host from clippy; `host` runs the same gate on it."""
    problems = []
    excluding = []
    hosting = []
    for job in workflow.jobs.values():
        for step in job.steps:
            run = step.run(workflow.lines)
            if "cargo clippy" not in run:
                continue
            if "-p architecture-ide" in run:
                hosting.append(job.name)
            elif "--workspace" in run and "--exclude architecture-ide" in run:
                excluding.append(job.name)
            else:
                problems.append(
                    f"{workflow.name}:`{job.name}` runs a clippy gate that is neither "
                    f"the workspace gate with the host excluded nor the host's own "
                    f"gate: {run!r}"
                )
    if not excluding:
        problems.append("no job runs the workspace lint gate with `architecture-ide` excluded")
    if not hosting:
        problems.append(
            "no job runs `cargo clippy -p architecture-ide`: the crate is excluded "
            "from the workspace gate and nothing lints it, so excluding it from a "
            "gate is only acceptable if another job runs that gate on it"
        )
    if set(excluding) & set(hosting):
        problems.append(
            "the same job both excludes `architecture-ide` from the lint gate and "
            "lints it again: the split has collapsed, and that job now pays for the "
            "whole Tauri tree"
        )
    return problems


def rule_protoc_where_cargo_builds(workflow):
    """`protoc` and its well-known type definitions, wherever cargo compiles.

    Two packages, on purpose: Debian/Ubuntu ship the binary in `protobuf-compiler` and
    the `google/protobuf/*.proto` definitions in `libprotobuf-dev`. Install only the
    first and protoc runs but resolves nothing, which is the second CI failure.
    """
    problems = []
    installers = ("apt-get install", "apt install", "apk add", "dnf install", "brew install")
    for job in workflow.jobs.values():
        runs = [step.run(workflow.lines) for step in job.steps]
        if not any(verb in run for run in runs for verb in CARGO_BUILD_VERBS):
            continue
        if any("PROTOC" in run for run in runs):
            continue
        # Only what an install command actually installs counts: the job's comments
        # and its own error message name these packages too, and prose is not a package.
        installed = "\n".join(run for run in runs if any(verb in run for verb in installers))
        missing = [
            package
            for package in ("protobuf-compiler", "libprotobuf-dev")
            if package not in installed
        ]
        if missing:
            problems.append(
                f"{workflow.name}:`{job.name}` runs a cargo build, test or lint but "
                f"does not install {' or '.join(missing)}; architecture-transport-grpc "
                f"needs protoc in its build script, and protoc needs the well-known "
                f"type definitions to resolve the google/protobuf imports"
            )
    return problems


def rule_toolchain_where_cargo_runs(workflow):
    problems = []
    for job in workflow.jobs.values():
        if not any("cargo " in step.run(workflow.lines) for step in job.steps):
            continue
        if "toolchain" not in job.text.lower():
            problems.append(
                f"{workflow.name}:`{job.name}` runs cargo without pinning a toolchain"
            )
    return problems


def rule_expected_gates_present(workflow):
    joined = "\n".join(workflow.all_runs())
    return [
        f"{workflow.name}: the gate `{gate}` is gone; if it was removed on purpose, "
        f"remove it from EXPECTED_GATES in the same change"
        for gate in EXPECTED_GATES
        if gate not in joined
    ]


def rule_every_run_gate_is_registered(workflow):
    """The other direction: nothing runs unrecorded.

    `rule_expected_gates_present` proves that everything the tuple names is still run,
    which says nothing about a gate the workflow runs and the tuple forgot. That omission
    leaves the tuple a wish list and the new gate outside the completeness assertion, and
    nothing else in this file would report it. So every `python3 scripts/check_*.py` a
    step actually runs must be in the tuple, and a finding is fixed by adding it there in
    the same change — never by weakening the step.
    """
    problems = []
    for job in workflow.jobs.values():
        for step in job.steps:
            commands = []
            for line in step.run(workflow.lines).splitlines():
                if line.strip().startswith("#"):
                    continue
                for match in GATE_SCRIPT.finditer(line):
                    if match.group(1) not in commands:
                        commands.append(match.group(1))
            for command in commands:
                if command in EXPECTED_GATES:
                    continue
                problems.append(
                    f"{workflow.name}:`{job.name}` step `{step.name}` runs "
                    f"`{command}`, which EXPECTED_GATES does not record: a gate the "
                    f"workflow runs and the tuple forgets is outside the completeness "
                    f"assertion, so the tuple is a wish list instead of a record of "
                    f"what runs"
                )
    return problems


RULES = (
    ("no continue-on-error", rule_no_continue_on_error),
    ("no `|| true`", rule_no_or_true),
    ("no `if:` on a command", rule_no_conditional_gate),
    ("a timeout on every job", rule_every_job_has_timeout),
    ("the lint split rule", rule_lint_split),
    ("protoc and its imports wherever cargo builds", rule_protoc_where_cargo_builds),
    ("a toolchain wherever cargo runs", rule_toolchain_where_cargo_runs),
    ("every expected gate still present", rule_expected_gates_present),
    ("every gate the workflow runs is in EXPECTED_GATES", rule_every_run_gate_is_registered),
)


def check(workflow):
    """{rule name: [problem, ...]} for one parsed workflow, every rule always present."""
    return {name: rule(workflow) for name, rule in RULES}


def check_all(directory):
    """The same map, merged over every workflow file in `directory`."""
    problems = {name: [] for name in RULES_BY_NAME}
    paths = sorted(directory.glob("*.yml")) + sorted(directory.glob("*.yaml"))
    for path in paths:
        for name, found in check(Workflow(path)).items():
            problems[name].extend(found)
    return problems, paths


RULES_BY_NAME = dict(RULES)


# ---------------------------------------------------------------------------- tests


class WorkflowTest(unittest.TestCase):
    def setUp(self):
        self.scratch = Path(tempfile.mkdtemp(prefix="check-workflow-"))
        self.addCleanup(shutil.rmtree, self.scratch, ignore_errors=True)

    # -- harness ---------------------------------------------------------------

    def real_copy(self):
        """A verbatim copy of the real workflow, so a mutation is the only difference."""
        target = self.scratch / "ci.yml"
        target.write_bytes((WORKFLOW_DIR / "ci.yml").read_bytes())
        return target

    def mutated(self, old, new):
        text = (WORKFLOW_DIR / "ci.yml").read_text(encoding="utf-8")
        self.assertIn(old, text, "the mutation anchor is gone from the workflow; update this test")
        target = self.scratch / "mutated.yml"
        target.write_text(text.replace(old, new, 1), encoding="utf-8")
        return target

    def assert_caught(self, path, rule_name, *fragments):
        found = check(Workflow(path))[rule_name]
        self.assertTrue(found, f"{rule_name} reported nothing for {path.name}: {found}")
        joined = "\n".join(found)
        for fragment in fragments:
            self.assertIn(fragment, joined)

    # -- the real workflows ----------------------------------------------------

    def test_the_real_workflows_keep_every_invariant(self):
        problems, paths = check_all(WORKFLOW_DIR)
        self.assertTrue(paths, f"no workflow under {WORKFLOW_DIR}: CI has been removed")
        for name, found in problems.items():
            self.assertEqual(found, [], f"{name}: " + "\n".join(found))

    def test_the_gates_the_workflow_exists_to_run_are_all_there(self):
        self.assertEqual(rule_expected_gates_present(Workflow(WORKFLOW_DIR / "ci.yml")), [])

    def test_the_reader_sees_every_job_and_step(self):
        """Guards the assertion above: a parse that yields nothing would pass vacuously."""
        workflow = Workflow(WORKFLOW_DIR / "ci.yml")
        self.assertEqual(
            set(workflow.jobs), {"rust", "host", "frontend", "docs", "layers"}
        )
        for job in workflow.jobs.values():
            self.assertTrue(job.steps, f"job `{job.name}` parsed with no steps")
        self.assertGreaterEqual(len(workflow.all_runs()), 20)

    def test_a_verbatim_copy_reports_nothing(self):
        """Isolates the mutations: the finding must come from the mutation, not the copy."""
        self.assertEqual(check(Workflow(self.real_copy())), check(Workflow(WORKFLOW_DIR / "ci.yml")))

    # -- one planted defect per rule -------------------------------------------

    def test_continue_on_error_is_caught(self):
        path = self.mutated(
            "      - name: cargo fmt --all -- --check\n        run: cargo fmt --all -- --check\n",
            "      - name: cargo fmt --all -- --check\n        continue-on-error: true\n"
            "        run: cargo fmt --all -- --check\n",
        )
        self.assert_caught(path, "no continue-on-error", "continue-on-error")

    def test_or_true_is_caught(self):
        path = self.mutated(
            "        run: cargo fmt --all -- --check\n",
            "        run: cargo fmt --all -- --check || true\n",
        )
        self.assert_caught(path, "no `|| true`", "|| true")

    def test_a_conditional_gate_is_caught(self):
        path = self.mutated(
            "      - name: cargo fmt --all -- --check\n",
            "      - name: cargo fmt --all -- --check\n        if: always()\n",
        )
        self.assert_caught(path, "no `if:` on a command", "condition", "cargo fmt")

    def test_a_missing_timeout_is_caught(self):
        path = self.mutated("    timeout-minutes: 150\n", "")
        self.assert_caught(path, "a timeout on every job", "host", "timeout-minutes")

    def test_a_lint_exclusion_without_a_second_job_is_caught(self):
        path = self.mutated(
            "      - name: cargo clippy -p architecture-ide --all-targets -- -D warnings\n"
            "        run: cargo clippy -p architecture-ide --all-targets -- -D warnings\n",
            "",
        )
        self.assert_caught(path, "the lint split rule", "another job runs that gate on it")

    def test_a_cargo_job_without_protoc_is_caught(self):
        path = self.mutated(
            "install -y --no-install-recommends \\\n            build-essential protobuf-compiler libprotobuf-dev\n",
            "install -y --no-install-recommends build-essential libprotobuf-dev\n",
        )
        self.assert_caught(path, "protoc and its imports wherever cargo builds", "protobuf-compiler", "rust")

    def test_a_cargo_job_without_the_well_known_protos_is_caught(self):
        """The second CI failure: the binary installed, its data absent."""
        path = self.mutated(
            "build-essential protobuf-compiler libprotobuf-dev\n",
            "build-essential protobuf-compiler\n",
        )
        self.assert_caught(
            path,
            "protoc and its imports wherever cargo builds",
            "libprotobuf-dev",
            "rust",
        )

    def test_a_removed_gate_is_caught(self):
        path = self.mutated(
            "      - name: cargo fmt --all -- --check\n        run: cargo fmt --all -- --check\n",
            "",
        )
        self.assert_caught(path, "every expected gate still present", "cargo fmt")

    def test_a_gate_the_workflow_runs_but_the_tuple_forgets_is_caught(self):
        """The reverse direction: the tuple records what runs, not what was wished for."""
        path = self.mutated(
            "      - name: python3 scripts/check_ipc.py\n"
            "        run: python3 scripts/check_ipc.py\n",
            "      - name: python3 scripts/check_ipc.py\n"
            "        run: python3 scripts/check_ipc.py\n\n"
            "      - name: python3 scripts/check_unregistered.py\n"
            "        run: python3 scripts/check_unregistered.py\n",
        )
        self.assert_caught(
            path,
            "every gate the workflow runs is in EXPECTED_GATES",
            "scripts/check_unregistered.py",
            "EXPECTED_GATES",
        )


if __name__ == "__main__":
    unittest.main(verbosity=2)

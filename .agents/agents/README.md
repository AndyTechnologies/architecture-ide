# Agents

Agent definitions for this repository, versioned here and installed into your user agent directory. Two agents, decided 2026-12-10 (`odd/tasks/project-skills.md`, S9 and L3).

A skill is knowledge; an agent is context plus a tool surface, and one is created only when the work needs isolation or a restriction. These two exist for exactly that:

| Agent | What it is | Tools | Model |
| --- | --- | --- | --- |
| `docs-writer` | Writes documentation and nothing else. Its tool surface cannot reach Rust source, cannot commit and cannot push; a request to do any of that is a blocker it reports, not a step it takes. | `read`, `grep`, `find`, `edit`, `write`, `bash` (documentation gate only) | `opencode-go/glm-5.3`, thinking `high` |
| `claims-auditor` | Read-only audit of one document against the tree, in a fresh context. Returns every claim the tree contradicts, with the evidence, and fixes nothing. | `read`, `grep`, `find`, `bash` (read-only inspection) | `opencode-go/deepseek-v4.1-flash`, thinking `high` |

Both files keep their instructions in English (`AGENTS.md` §1; S10 in `odd/tasks/project-skills.md`): artifacts are English, the conversation and `README.md`, `docs/WAY-OF-WORKING.md` and `docs/LAYERS.md` stay in Spanish.

## Install

Pi does not discover agents from a repository. It reads the **user** agent directory, which by default is `~/.pi/agent/agents/`. So a definition committed here does nothing until it is installed there.

From the repository root:

```bash
mkdir -p ~/.pi/agent/agents
ln -sf "$PWD/.agents/agents/docs-writer.md" ~/.pi/agent/agents/docs-writer.md
ln -sf "$PWD/.agents/agents/claims-auditor.md" ~/.pi/agent/agents/claims-auditor.md
```

If your harness points `PI_CODING_AGENT_DIR` somewhere else, that variable **is** your user agent directory, and the commands must target it. This machine's running session sets it to `/home/andy/.gentle-shell/agent`, where the previously installed agents (such as `gentle-ai-verify`) actually live. Copy-paste form that works either way:

```bash
AGENTS_DIR="${PI_CODING_AGENT_DIR:-$HOME/.pi/agent}/agents"
mkdir -p "$AGENTS_DIR"
ln -sf "$PWD/.agents/agents/docs-writer.md" "$AGENTS_DIR/docs-writer.md"
ln -sf "$PWD/.agents/agents/claims-auditor.md" "$AGENTS_DIR/claims-auditor.md"
```

`$PWD` must be the repository root when you run it; the symlink stores an absolute path, so run it again from a moved clone.

A copy instead of a symlink, if you would rather pin a snapshot:

```bash
cp .agents/agents/docs-writer.md .agents/agents/claims-auditor.md ~/.pi/agent/agents/
```

The difference matters and is worth stating: a symlink keeps the installed agent equal to the versioned definition, so a change here takes effect on your next session with no reinstall; a copy is a snapshot and must be re-copied after every change here, and silently goes stale when you forget.

Then check that it landed, and that the frontmatter came with it:

```bash
ls -l ~/.pi/agent/agents/docs-writer.md ~/.pi/agent/agents/claims-auditor.md
head -3 ~/.pi/agent/agents/docs-writer.md
```

**A teammate who does not run these commands does not have these agents.** Nothing else in the repository installs them, no gate installs them, and cloning the branch is not the same as having them: the files are versioned here, the registration is a user-level step each person runs once.

## The model line

Both definitions pin a `model` and a `thinking` level. The chosen ids, `opencode-go/glm-5.3` and `opencode-go/deepseek-v4.1-flash`, are real entries of the `opencode-go` provider in this machine's model store (`$PI_CODING_AGENT_DIR/models-store.json`), and the same ids are what the already-installed agents in `$PI_CODING_AGENT_DIR/agents/` run on.

The model is not a project decision. If your configuration does not offer that id, edit the `model:` line in your installed copy to one your own `models.json`, catalog or model store provides, and keep the `thinking` level to one that model actually supports. Do not commit that edit as a repository change unless the project agrees: the versioned definition is the one that has to work for everyone.

## What these agents are not

- They are not skills. The routing in `AGENTS.md` §2 sends a person to a skill; an agent is launched with its own context.
- They are not review. `claims-auditor` reports contradictions between a document and the tree; it does not review code, and it does not judge whether a decision is right.
- They are not gates. The gates are the scripts in `scripts/`, and both agents report their observed output rather than a verdict.

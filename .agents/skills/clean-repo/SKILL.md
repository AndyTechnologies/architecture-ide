---
name: clean-repo
description: Read when a PR is merged and work on its branch ends. Asks the user explicitly whether to delete the branch and records the answer, keeping local and remote branch state apart from the merged PR. Done when the user answered and the resulting branch state is recorded.
---

# clean-repo

Trigger: the PR for this issue was merged and work on its branch is over. From `docs/WAY-OF-WORKING.md`
§3, a branch exists for one issue and its PR carries `Closes #N`, so a merged PR is the moment the
branch stops having a purpose — and the moment to ask.

The rule: **the branch is the user's to remove.** Asking is not a courtesy before a cleanup somebody
already decided; the answer **is** the decision, and a branch removed on the agent's own judgment is a
decision nobody made.

## 1. Establish the three states separately

"The PR is merged", "the local branch exists" and "the remote branch exists" are three facts, and one
of them true says nothing about the other two. Read each one:

```bash
# the PR: merged or not, and at which commit
gh pr view <N> --json state,mergedAt,mergeCommit
# the branch fully contained in main: exit 0 means every commit is already in main
git merge-base --is-ancestor <branch> origin/main; echo $?
# the local branch
git branch --list <branch>
# the remote branch, read from the remote and not from a stale remote-tracking ref
git ls-remote --heads origin <branch>
```

Two habits this replaces:

- **Do not infer the remote branch from the local one.** A merged PR may already have deleted the
  remote branch, and a local branch survives every deletion on the remote; `git ls-remote` asks the
  remote, a remote-tracking ref only says what the last fetch saw.
- **Do not infer "merged" from "the branch exists".** `git merge-base --is-ancestor` exiting non-zero
  means commits on the branch are not in `origin/main`, whatever the PR page says about it.

## 2. Ask the user explicitly, and record the answer

Ask one closed question: does the branch get deleted, yes or no, and which of it — the local branch,
the remote branch, or both. Do not bundle it with a summary of the work and do not proceed on an
assumed yes.

The answer is recorded where the work is recorded, `odd/tasks/<feature>.md` under `## Log`, per
`CONTRIBUTING.md` §7: the exact commands, the observed result, and which branch state they left. A
merged PR and a deleted branch written in chat but missing from the log leave the next person unable
to tell a cleaned repository from an abandoned one.

## 3. Never delete a branch with unmerged commits without saying so

Before any deletion, name what would be lost:

```bash
git log --oneline origin/main..<branch>
```

Non-empty output means those commits exist only on that branch. State the count and the SHAs, and say
that deleting the branch makes them unreachable from `origin/main`. If the user's answer did not
cover that fact, ask again — a yes given before the fact was known does not cover it.

Afterwards the deletion itself is the user's or the parent's, not a writer's, and it is
`git branch -d <branch>` (the safe form, which refuses an unmerged branch) and
`git push origin --delete <branch>` — never `-D` to get past a refusal the rule exists for.

## 4. `git push --force` is blocked; the exit is a new branch, never a merge to avoid one

`git push --force` is blocked by policy in this repository. When a branch has diverged, or its history
has to be replaced, no force is available and none is worked around. The sanctioned exit is a **new
branch from `main`**, named for the same issue (`docs/WAY-OF-WORKING.md` §3, one branch per issue),
where `main` only accepts changes by pull request (`docs/WAY-OF-WORKING.md`, "Los dueños del proyecto").

The shortcut that is explicitly not sanctioned is **merging `main` into the branch to avoid a force**.
That merge resolution is not read as a diff, and this repository has already paid for it: two merges
of `main` into a feature branch resolved `docs/bible/DECISIONS.md` with one side, and the `Accepted`
rows `ADR-030` to `ADR-034` disappeared from `main` without a review ever seeing a deletion
(`odd/tasks/refactor-grpc-and-layering.md` L38; the rule that catches it is `docs/WAY-OF-WORKING.md`
§7, which reads the lines a branch deletes relative to `origin/main` in a register file). The
append-only history is what `CONTRIBUTING.md` §1 and §8 protect: a decision is not retro-edited, and a
merge with a note leaves a change in history the contract did not authorize.

So: diverged branch → new branch from the fetched `main`, the content replayed there, a new PR. The
old branch stays until the user answers §2.

## 5. Leave no residue

The branch is the smallest thing this skill settles. Before reporting the cleanup done, check that the
worktree is gone or listed with an owner, that no scratch path from the task is left in the tree, and
that `git status --short` shows only what this task explains.

## Exit condition

The cleanup is done only when both are **observed**:

1. The user answered the branch question, and the answer covers the local branch, the remote branch,
   and — when there were any — the unmerged commits named in §3.
2. The answer and the branch state that resulted are recorded in `odd/tasks/<feature>.md` under
   `## Log`: the branches as they now exist (`git branch --list`, `git ls-remote --heads origin`), and
   the answer that decided it.

If the user has not answered, the skill is not finished: report the state, leave both branches as they
are, and wait. Deleting a branch is never the way to close out an unanswered question.

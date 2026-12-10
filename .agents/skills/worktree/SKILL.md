---
name: worktree
description: Read before launching a writer or working in parallel. Creates one git worktree per writer on the intended base and proves the base is the intended one. Done when, inside the worktree, `git rev-parse HEAD` equals the intended base after a `git fetch` and the branch name is the intended one.
---

# worktree

Trigger: you are about to launch a writer (an agent or a person that edits files) or to work in
parallel with somebody else.

The rule this skill exists for: **the base a worker plans against must be the base the repository
currently governs from.** A worktree is how two workers get two working trees, two indexes and two
HEADs without one moving the other; it is not how a worker gets a movable base.

## 1. One worktree, one writer, one branch

A worktree is a working directory plus its own index and HEAD. Two branches in one worktree is not
a parallel setup: it is one setup whose HEAD moves. `git switch` or `git checkout` inside it changes
the base under whoever is running there, so the writer's verification evidence stops describing the
tree it was run on while the run continues.

- One branch per worktree, and git refuses to check out a branch that another worktree already has
  checked out — treat that refusal as the rule, not as an obstacle.
- One writer per worktree. `git worktree list` is the roster: every entry but the main checkout is
  a writer, and no entry should be shared by two.
- A branch belongs to an issue: `docs/WAY-OF-WORKING.md` §3, one branch per issue, named with its
  number when possible, and the PR that closes it.

## 2. Always `git fetch` before creating a worktree from `main`

A worktree created from a stale local `main` produces a worker planning against a base that
predates the document governing its task.

**This already happened here.** Issue template section `## Base` exists because an issue was planned
on a commit that was 20 commits behind `main` and not an ancestor of it, on a base where the RFC that
governs parsing did not exist. The analysis was good and the base was old, and nothing in the format
asked which base was used (`git log 121e1eb`, the merge that added that section). The same field says
the base is a hash, **never a branch name**, because a branch name does not say what was read.

So the base is fetched, then named by hash:

```bash
git fetch origin
git rev-parse --short origin/main     # the base, as a hash
```

`docs/WAY-OF-WORKING.md` §5 already asks for `git pull` before writing; the worktree case is the same
obligation one step earlier, because the worktree's HEAD is fixed at creation. `.github/ISSUE_TEMPLATE/task.md`
carries the other half of it in `## Al empezar`: before writing, the base is reconfirmed against
`origin/main` **and the document that governs the topic is checked to still be in force there**.

If the issue declared a base that is not `origin/main`, the intended base is the declared hash and the
check is whether it is an ancestor of `origin/main`; a declared base that is not an ancestor plans
against a tree nobody else sees.

## 3. Never move a branch under a running writer

- Do not `git switch`, `git checkout`, `git reset` or `git rebase` a worktree a writer is using, and
  do not push a different commit to the branch it is on. The writer's report names a base; moving the
  branch makes that report unverifiable and the next reviewer cannot tell a good analysis from an old
  one — the distinction `## Base` was added for.
- If the base must change, the sanctioned move is a **new worktree from the new base** with its own
  branch, and the writer is relaunched there. The old worktree is left where it is until its writer
  finishes.
- Do not delete a worktree while a writer is running in it. Prune only after `git worktree list` and
  `git status` in that directory show nothing in flight.

## 4. Verify the worktree is on the intended base

Run all of these from inside the worktree, after the fetch, and read the output rather than assuming
it:

```bash
git rev-parse --abbrev-ref HEAD    # the intended branch name
git rev-parse HEAD                 # must equal the intended base hash
git rev-parse origin/main          # the base the repository governs from, as fetched
git merge-base --is-ancestor <intended-base> HEAD && echo "base is an ancestor"
git status --short                 # only paths this task explains
```

`git status --short` matters here for the same reason as the hash: a worktree that already carries
somebody else's edits is not a clean base, and the writer will report them as its own.

Keep new worktrees outside the repository tree, in a sibling directory, because `.gitignore` does not
cover a `.worktrees/` directory and an untracked directory inside the checkout pollutes every
`git status` the parent reads.

## Exit condition

The worktree is ready to receive a writer only when all three are **observed**, not inferred:

1. `git fetch origin` has run in this session and the intended base is the hash the issue declared,
   or `origin/main`'s hash when the issue declared none.
2. Inside the worktree, `git rev-parse HEAD` prints that hash and `git rev-parse --abbrev-ref HEAD`
   prints the intended branch.
3. `git worktree list` shows one worktree per writer and no other worktree holds that branch.

If any line disagrees, the worktree is not ready: stop before launching the writer, create a new
worktree from the fetched base, and re-run the commands. Do not `git switch` an existing worktree onto
another base to make line 2 pass, and do not report a writer as launched while one of the three lines
is unchecked.

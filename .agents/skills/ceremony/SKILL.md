---
name: ceremony
description: "The contract before designing or implementing anything: declare an issue, keep its labels matching its real state, work one branch per issue, and land it through one or more pull requests that name the issue and the base it was built on. Use when starting new work, opening an issue, cutting a branch, or opening or updating a pull request."
---

# Ceremony

**Rule:** work is declared before it is planned or written, and every PR can be traced back to the
issue that declared it and to the `main` commit it was built on.

**Authority:** `docs/WAY-OF-WORKING.md` §1–§4 owns the flow, `.github/ISSUE_TEMPLATE/task.md` owns
the issue body, `.github/pull_request_template.md` owns the PR body. This skill is the checklist;
where this skill and those documents disagree, the documents win.

## The flow

Issue first, then one branch per issue, then one or more PRs.

1. **Declare the issue** (`docs/WAY-OF-WORKING.md` §1). Before planning or writing a line — code,
   document, RFC, ADR, contract change, analysis — open an issue with the task template. One issue =
   one topic: if the topic already has an issue, comment there instead of opening a second one. The
   body carries objective, scope, out of scope, completion criterion and how it is verified. An
   issue without a completion criterion is not declared, it is hinted at.

   Two fields are not optional, and both are in the template:

   - **`## Base`** — the hash of `main` the work was planned against, produced by
     `git fetch origin && git rev-parse --short origin/main`. A hash or "none yet"; **never a branch
     name**. The field exists because an issue can be planned on a commit that is not an ancestor of
     `main`, and then the governing RFC does not exist on that base: without the hash nobody can tell
     "this is wrong" from "this was written against an old tree", and the two need different answers
     (merge commit of PR #65, which added the field).
   - **`## RFC/ADR que lo gobierna`** — the document that decides this, by path
     (`docs/rfc/…`, `docs/bible/decisions/…`). **"None, and why" is a valid and expected answer:**
     many issues have no governing document, and a field that punishes honesty gets filled with a
     plausible-looking reference — the same failure as a gate that reports problems and exits 0.
     Which document governs a case is the `authority` skill's job.

2. **Signal, the minute you start** (`docs/WAY-OF-WORKING.md` §2). Assign the issue, move the label
   to `in-progress`, and comment three lines: the branch, the plan in two or three steps, and whether
   it touches shared surface (`proto/`, `architecture-domain`, `architecture-ir`, contracts). If the
   issue is already assigned to someone else, comment before touching it.

3. **Labels must match the real state.** The label table in `docs/WAY-OF-WORKING.md` is closed:
   `proposed` (declared, nobody working), `in-progress` (someone is working now), `blocked` (cannot
   advance; the comment says what is missing), `review` (the PR is open and waiting). Every other
   label (`bug`, `documentation`, `enhancement`, …) is classification, not state. A stale label is a
   false claim in the issue tracker, of the same kind the `claims` skill exists to prevent.

4. **One branch per issue** (`docs/WAY-OF-WORKING.md` §3), named with the issue number when it can
   be (`feat/12-index-buffer`).

5. **One or more PRs per issue.** The PR opens with `Closes #12`, so the issue closes itself and the
   conversation stays linked. The issue is the conversation and the design; the PR is the proposal
   and the content review. A PR over ~400 changed lines is split (`CONTRIBUTING.md` §6), so an issue
   that lands in several PRs is normal — "one or more PRs" is the shape, not a failure.

6. **A PR that skips the issue is not merged with a note; it is asked to change**
   (`CONTRIBUTING.md` §8). Work that was not declared gets an issue before the first line and the PR
   says so — "this was not declared, it came out of X". Late declaration is acceptable; no
   declaration is not (`docs/WAY-OF-WORKING.md` §4).

## Why

The repository has a recorded incident: on 2026-12-06 and 07, two people produced correct documents
in parallel — one the kit and the CodeGraph analysis, the other F1..F7 and the transport change — and
each ignored what the other had already decided. It was not a content error, it was a coordination
error: nobody declared what they were doing or when they started (`docs/WAY-OF-WORKING.md`,
introduction). The base hash and the governing-document field close the other half of the same hole:
they make "what tree was this decided on" a field instead of a memory.

## Exit condition

The PR body carries all four, and a reviewer can check each one without asking anyone:

```text
Closes #<issue number>            # the issue it serves
labels: <the issue's real state>  # proposed / in-progress / blocked / review, matching reality
base: <short hash of main>        # never a branch name
governs: <path> | none, and why   # the document that decides this
```

`gh pr view <n> --json body,closingIssuesReferences` shows the body and the linked issue; the labels
are the issue's own (`gh issue view <n> --json labels`), and the base is the hash the branch was cut
from, not the one CI printed. If any of the four is missing, or says a branch instead of a hash, or
the label does not match what is actually happening, the ceremony is not done.

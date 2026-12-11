# readme-dependency-edges — the dependency sentence names two edges the tree removed

Issue: #73. Branch: `docs/readme-dependency-edges`.

## Specs

**S1.** The sentence at `README.md:278` states that `application` depends on `domain` and `models`, and that `transport-grpc` depends on `application`, `models` and `domain`. The manifests declare `domain` only for the first, and `application` plus `domain` for the second.

**S2.** The `models` edge was removed from `transport-grpc` on 2026-12-09 in issue #40 (PR #49). The crate's own manifest records it in a comment.

**S3.** The original sentence stays; a dated note records what was removed and when. This repository does not retro-edit.

**S4.** `docs/HOW-IT-WORKS.md:5@sha256:7c52ae46f43993f4` says "seven crates" and is NOT a drift: six library crates plus the host. It is out of scope and must not be touched.

## Tasks

| ID | Spec | Route | Commit |
| --- | --- | --- | --- |
| T1 | S1-S3 | fix the dependency sentence in `README.md` with a dated note | — |

## Log

L1. «entonces puedo mergear la #73? y luego que sigue?» — the user asked to merge the issue; the PR was #74. Confirmed here: #73 is the README fix, unstarted.

L2. Measured 2026-12-10: `crates/architecture-application/Cargo.toml:7@sha256:2993baf3a6d385fe` declares `architecture-domain` only; `crates/architecture-transport-grpc/Cargo.toml` declares `application` and `domain`, with a comment recording the F6 amendment and the removal of `models`.

L3. `docs/HOW-IT-WORKS.md:5@sha256:7c52ae46f43993f4` verified as consistent: "siete crates" = six under `crates/` plus the host, the same set `README.md:267` counts as six plus the host. A worker flagged it as an ambiguity; it is not an error.
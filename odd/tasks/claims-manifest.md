# claims-manifest — a gate that catches a document gone stale by a code change

Issue: #77. Branch: `feat/claims-manifest`.

## Specs

**S1.** For every claim that matters, record **what computable fact it resolves to** and the digest of that fact. The gate recomputes the digest; a changed fact flags the claim **even when nobody touched the document**.

**S2.** Four resolution kinds only: `cargo-edge`, `enum-members`, `symbol-exists`, `count`. **No `text-match`** — a regex over prose resolves a resemblance, not a fact.

**S3.** Three seed claims, each one that a real change in this repository would have made false:
- `no-application-to-models` (issue #75)
- `no-transport-to-models` (issue #40)
- `relation-core-is-six` (PRs #68, #70, #71)

**S4.** Demonstrated failing: change a manifest, the gate flags the claim, and a test proves it.

**S5.** It does not cover prose that resolves to nothing, and it does not replace `check-docs.py`. They are orthogonal: one checks citations, the other checks facts.

**S6.** It does not decide. It marks that the claim went stale; a person reconciles it or updates the digest knowingly.

## Tasks

| ID | Spec | Route | Commit |
| --- | --- | --- | --- |
| T1 | S1-S4 | `scripts/claims.toml`, `scripts/check-claims.py`, `scripts/check_claims_test.py` | — |
| T2 | S1, S5 | wire into the CI `docs` job and mention it in the `verify-documentation` skill | — |

## Log

L1. «En paralelo, ve analizando el #30 y lo que dices que nos falta del `el manifiesto de afirmaciones resueltas`.» Y después: «ok, continua.»

L2. El manifiesto es la única pieza de esta sesión que **cambia la clase de error** en vez de un caso. La evidencia son doce afirmaciones que quedaron falsas sin que nadie tocara el documento: la arista `application → models` (doce documentos), el núcleo de trece (diez lugares de RFC-002), CF-04, y G-07.

L3. Decidido: cuatro tipos de resolución y **ninguno de coincidencia de texto**. Un regex sobre prosa no resuelve un hecho.
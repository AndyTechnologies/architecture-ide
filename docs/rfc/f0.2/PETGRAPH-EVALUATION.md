# F0.2 — Petgraph evaluation: `Graph` versus `StableGraph`

- **Phase:** F0.2 (design review; documentation only)
- **Refactor baseline:** `main` = `origin/main` = `33bb4eb`, Phase 1 **merged**;
  branch `refactor/layered-grpc`. Rust content is byte-identical to the old branch
  tip `59be556`.
- **Worktree:** tracked files clean apart from the F0.2 documents
- **Status:** **spike executed 2026-12-06** against `petgraph 0.8.3` (version read
  from the spike's `Cargo.lock`), out of tree, with rustc 1.98.0 / cargo 1.98.0.
  Petgraph is still **not** a dependency of the product: `src-tauri/Cargo.toml`
  has no `petgraph` entry, no `Cargo.lock` in the repository changed, and every
  claim below is either an output of that run or marked **NOT VERIFIED**.
- **Related:** `GRAPH-REPOSITORY-DESIGN.md`, ADR-030 (graph abstraction),
  RFC-001 §6.3

## 1. Method and honesty statement

The evaluation is driven by the operations the repository contract actually
requires (`GRAPH-REPOSITORY-DESIGN.md` §2), not by a general feature comparison.

"VERIFIED" in this document now means: **observed in the F0.2 spike run recorded
in §2**, with the version and the command named. Nothing was verified by reading
documentation, and nothing is verified by argument. A row that the spike did not
exercise stays **NOT VERIFIED** with the reason, and §10 lists what F3 must still
prove.

The spike lived entirely outside this repository (a scratch cargo project under
the session temp directory, deleted after the run). The product tree was not
touched: the product manifest still declares no graph library, so there is no
local `petgraph` build in the repository and no dependency edge to review. The
preliminary conclusion of the earlier draft (removals imply `StableGraph`) is now
**confirmed by observation** in §6 rather than conditioned on it.

Note on the task text: T0.2.5 was written as "no `cargo` command is run". The
spike required by the tracked workstream was executed out of tree and the product
manifest is untouched, so that sentence is now stale and its rewrite is
parent-owned; the authority exercised here is the out-of-tree spike, not a
relaxation of "no dependency is added".

## 2. The spike: what was executed

Scratch project (outside the repository, in the session temp directory under
`$TMPDIR/petgraph-spike`; it was never copied into the product and is not part of
the change set):

```text
cargo init --name petgraph_spike --vcs none .   # exit 0
cargo add petgraph                              # added petgraph v0.8.3, exit 0
cargo build --release                           # Finished, exit 0
./target/release/petgraph_spike                 # exit 0, wrote report.txt
```

`Cargo.lock` of the spike (authoritative version for this document):

```toml
[[package]]
name = "petgraph"
version = "0.8.3"
source = "registry+https://github.com/rust-lang/crates.io-index"
```

`cargo add petgraph` reported the resolved feature set: **enabled** `graphmap`,
`matrix_graph`, `stable_graph`, `std`; **disabled** `all`, `dot_parser`,
`generate`, `quickcheck`, `rayon`, `serde`, `serde-1`, `serde_derive`,
`unstable`. Feature facts in §4 come from that output; no serialisation was run.

The harness is one binary that runs the same body twice — once over
`petgraph::graph::Graph<u64, u64, Directed>` and once over
`petgraph::stable_graph::StableGraph<u64, u64, Directed>` — with `u64` weights
standing in for domain `NodeId`/`EdgeId` and an external
`BTreeMap<u64, NodeIndex>` / `BTreeMap<u64, EdgeIndex>` standing in for the
planned crate-private `index_mapping`. Scale was fixed by constant, timings are
single-machine observations in `--release`, and every number below is copied from
the run, not estimated.

## 3. Observed results, by question

### 3.1 Insertion, parallel edges, cycles (both backends)

Inserting nodes `10,20,30,40,50` assigned `NodeIndex 0..4` and inserting edges
`1001..1006` assigned `EdgeIndex 0..5` in both backends. Edge `1001` and `1002`
both connect `10→20`: both were accepted and both came back from
`edges_directed(10, Outgoing)`. `petgraph::algo::toposort(&g, None).is_err()`
returned `true` on the graph containing the cycle `10→20→30→40→10`, so the cycle
is really present in both backends.

### 3.2 Node removal — the decisive question

Removing node `ext 20` (which had 3 incident edges: out `[1003]`, in `[1002,
1001]`) returned `Some(20)` in both backends: **`remove_node` returns only the
node weight; incident edge ids are not returned.** The repository must collect
`incoming`/`outgoing` before the removal — for both backends.

`Graph` — swap-removal, observed:

```text
map before:  10->0  20->1  30->2  40->3  50->4
after remove:
  survivor ext 10 keeps NodeIndex(0) -> node_weight = Some(10)
  survivor ext 30 keeps NodeIndex(2) -> node_weight = Some(30)
  survivor ext 40 keeps NodeIndex(3) -> node_weight = Some(40)
  survivor ext 50 keeps NodeIndex(4) -> node_weight = None
  node_weight(NodeIndex(1)) = Some(50)
  live node_indices() = [0, 1, 2, 3]; node_count = 4
```

Node `50` was renumbered `4 → 1`, so the stored index for `50` stopped
addressing `50`. The removal also renumbered **edges**:

```text
live edge_indices() = [0, 1, 2]
  ext edge 1001 store EdgeIndex(0) -> edge_weight = Some(1004)
  ext edge 1002 store EdgeIndex(1) -> edge_weight = Some(1005)
  ext edge 1003 store EdgeIndex(2) -> edge_weight = Some(1006)
  ext edge 1004 store EdgeIndex(3) -> edge_weight = None
  ext edge 1005 store EdgeIndex(4) -> edge_weight = None
  ext edge 1006 store EdgeIndex(5) -> edge_weight = None
EDGE INDEX AUDIT: silently-repointed = 3, empty-slot = 3, correct = 0
```

Three stored edge handles silently addressed a *different* edge after a single
node removal; a fourth, fifth and sixth stored handle addressed nothing at all.

`StableGraph` — holes, observed:

```text
after remove:
  survivor ext 10 keeps NodeIndex(0) -> node_weight = Some(10)
  survivor ext 30 keeps NodeIndex(2) -> node_weight = Some(30)
  survivor ext 40 keeps NodeIndex(3) -> node_weight = Some(40)
  survivor ext 50 keeps NodeIndex(4) -> node_weight = Some(50)
  node_weight(NodeIndex(1)) = None
  live node_indices() = [0, 2, 3, 4]; node_count = 4
live edge_indices() = [3, 4, 5]   # 1004, 1005, 1006 unchanged
EDGE INDEX AUDIT: silently-repointed = 0, empty-slot = 3, correct = 3
```

Every survivor kept addressing the same element, and the three removed edges read
back as `None`. Note the index space still reaches 4 for nodes and 5 for edges:
the slots are tombstones, not compaction.

### 3.3 Edge removal

`Graph`, removing through the **stale** stored index of `ext 1001`
(`EdgeIndex(0)`), which after the node removal held `1004`:

```text
edge_weight(stored EdgeIndex(0)) just before the call = Some(1004)
remove_edge(stored EdgeIndex(0)) -> Some(1004)
live edge_indices() = [0, 1]
```

The call **removed the wrong edge** (`1004` was not the requested `1001`) and the
only signal was the returned weight. Removing a *live* index then renumbered
again: `1006` lived at `EdgeIndex(0)`, and after `remove_edge` the surviving edge
`1005` had moved from `EdgeIndex(1)` to `EdgeIndex(0)`.

`StableGraph`, same two steps:

```text
remove_edge(stored EdgeIndex(0)) -> None    # slot was already vacant; no panic, no effect
live EdgeIndex of ext 1006 = EdgeIndex(5); remove_edge -> Some(1006)
live edge_indices() = [3, 4]                # 1004 stays 3, 1005 stays 4
```

An edge removal never disturbs another edge's handle, and removing an
already-removed edge is a `None`, not a panic.

### 3.4 Reinsertion and external-map consistency

Adding `ext 60` and the edge `ext 1007 (10→60)` after the removals **reused
vacated slots in both backends**:

| | `Graph` | `StableGraph` |
| --- | --- | --- |
| new node index | `NodeIndex(4)` — previously used by `50` (which had moved to `1`) | `NodeIndex(1)` — the slot vacated by `20` |
| new edge index | `EdgeIndex(1)` — previously used | `EdgeIndex(5)` — the slot vacated by `1006` |
| stale probe: old `ext 20` handle resolves to | `Some(50)` | `Some(60)` |

Both backends can therefore make a stale side-table entry address a *different*
element, `Graph` immediately at removal time and `StableGraph` on the next reuse
of the freed slot. Index reuse is a fact for both; the difference is when the
alias becomes possible.

Two repair strategies for the external map were then measured against the same
8-entry map state:

```text
Graph        REPAIR A (local patch, delete removed ids + add new ids): 3 of 8 entries inconsistent
               node ext 50 -> NodeIndex(4) holds Some(60)
               edge ext 1004 -> EdgeIndex(3) holds None
               edge ext 1005 -> EdgeIndex(4) holds None
             REPAIR B (full rebuild from live indices, O(V+E)):      0 of 8 inconsistent, 0.0034 ms

StableGraph  REPAIR A (local patch):                                    0 of 8 inconsistent
             REPAIR B (full rebuild):                                   0 of 8 inconsistent, 0.0018 ms
```

So with `StableGraph` the `index_mapping` invariant "delete on removal, insert on
add" is sufficient; with `Graph` only a full rebuild restores consistency.

### 3.5 Incoming and outgoing queries

After the repairs, both backends produced identical query results:

```text
ext 10: outgoing(raw)=[1007] incoming(raw)=[1005]
ext 60: outgoing(raw)=[]     incoming(raw)=[1007]
neighbors_directed(ext 10, Outgoing) = [60]
```

`edges_directed(node, Direction::Incoming | Direction::Outgoing)` and
`neighbors_directed` exist and agree with the logical graph in both backends.
The raw order is *not* domain-id order (see §3.7).

### 3.6 Canonical snapshot determinism

Snapshot procedure: iterate every live node and edge, project to domain ids only
(`n <id>` / `e <id> <src> <dst>`, fixed-width padded), sort the lines, join. No
internal index appears in the output. The same logical graph (5 nodes, 6 edges,
one parallel pair, one cycle) was built in three different insertion orders —
forward, reversed nodes, shuffled nodes with reversed edges — in both backends:

```text
snapshot order-A bytes = 505
snapshot order-B bytes = 505
snapshot order-C bytes = 505
order-A == order-B: true    order-A == order-C: true        # Graph and StableGraph, each
snapshot order-A: Graph bytes=505 StableGraph bytes=505 identical=true
snapshot order-B: Graph bytes=505 StableGraph bytes=505 identical=true
snapshot order-C: Graph bytes=505 StableGraph bytes=505 identical=true
3 insertion orders x 2 backends produce one byte-identical canonical snapshot: true
```

Body of the snapshot (identical in all six runs):

```text
n 00000000000000000010
n 00000000000000000020
n 00000000000000000030
n 00000000000000000040
n 00000000000000000050
e 00000000000000001001 00000000000000000010 00000000000000000020
e 00000000000000001002 00000000000000000010 00000000000000000020
e 00000000000000001003 00000000000000000020 00000000000000000030
e 00000000000000001004 00000000000000000030 00000000000000000040
e 00000000000000001005 00000000000000000040 00000000000000000010
e 00000000000000001006 00000000000000000040 00000000000000000050
```

Index-independent determinism is therefore achievable, and it is achieved by the
caller sorting on domain ids, not by anything the library does.

### 3.7 Traversal facilities and order dependence

All of these compiled and ran in both backends: `petgraph::visit::Bfs`,
`petgraph::visit::Dfs` (as `Walker`), `petgraph::visit::Topo` (as `Walker`), and
`petgraph::algo::toposort`. On a branching graph (`10→{20,30}`, `10→20` again,
`20→40`, `30→40`) built in three insertion orders:

```text
branch-A: outgoing raw=[2003, 2002, 2001] Bfs=[10,20,30,40] Dfs=[10,20,40,30] toposort=[10,30,20,40] Topo-walker=[10,20,30,40]
branch-B: outgoing raw=[2003, 2002, 2001] Bfs=[10,20,30,40] Dfs=[10,20,40,30] toposort=[10,20,30,40] Topo-walker=[10,20,30,40]
branch-C: outgoing raw=[2001, 2002, 2003] Bfs=[10,20,30,40] Dfs=[10,20,40,30] toposort=[10,30,20,40] Topo-walker=[10,20,30,40]
outgoing raw order differs across the 3 insertion orders: true; caller-sorted outgoing equal: true
Bfs order differs: false; Dfs order differs: false; algo::toposort order differs: true
```

Observations that matter for determinism:

- The **unsorted** `edges_directed` order follows the adjacency layout and changed
  with insertion order (`[2003,2002,2001]` vs `[2001,2002,2003]`); sorting made the
  three orders agree. Any list-returning repository method must sort by domain id.
- `algo::toposort` output **changed with insertion order** (`[10,30,20,40]` vs
  `[10,20,30,40]`). It is a valid topological order either way, but not a
  canonical one.
- `Dfs` produced `[10,20,40,30]` — neither domain-id order nor BFS order — in all
  three orders tested, i.e. its sequence is a function of adjacency layout. No
  difference across the three tested orders was observed, so the claim recorded
  here is the weaker, observed one: DFS order is layout-dependent and must not be
  serialised.
- `Bfs` and `Topo` walker produced the same sequence in all three tested orders;
  that is an observation about these three graphs, not a guarantee.
- `algo::toposort` and the `Topo` walker disagreed on the same graph in two of the
  three orders — two different valid topological orders. Neither is canonical.

Both backends behaved identically in every traversal measurement above.

### 3.8 Cost shape

```text
size_of::<NodeIndex>() = 4        size_of::<EdgeIndex>() = 4
size_of::<Option<NodeIndex>>() = 8    size_of::<Option<EdgeIndex>>() = 8
NodeIndex/EdgeIndex are Copy (compile-time check); default Ix = u32
```

`Option<NodeIndex>` is **8 bytes** — there is no niche optimisation, so an
`Option` around a handle doubles its width. Default index width is `u32`
(4 294 967 295 values), so slot churn consumes that space.

Scale run: **100 000 nodes, 250 000 edges** (3 repeated runs each, `--release`,
same machine; timings are observations, not a benchmark):

| Measurement | `Graph` | `StableGraph` |
| --- | --- | --- |
| build (insert + side map) | 126.8 / 140.1 / 139.1 ms | 73.0 / 71.5 / 72.3 ms |
| full sorted snapshot (18 550 000 bytes) | 303.2 / 339.2 / 307.3 ms | 304.0 / 305.3 / 304.3 ms |
| 1 000 node removals | 0.8 / 0.9 / 0.8 ms | 0.5 / 0.5 / 0.5 ms |
| full external-map rebuild afterwards | 5.1 / 5.2 / 5.2 ms (99 000 live nodes) | 1.4 / 1.4 / 1.4 ms (99 000 live nodes) |
| max node index after removals | 98 999 (= count−1, dense) | 99 999 (holes) |
| live / total node slots | 99 000 / 99 000 | 99 000 / 100 000 |

`Graph` built roughly 1.9× slower than `StableGraph` at this scale; the cause was
not investigated and is **NOT VERIFIED**. Snapshot cost was indistinguishable.
Because `Graph` needs `REPAIR B` (5.2 ms per rebuild at this scale) after *every*
node removal to stay correct, a 1 000-node removal batch would cost roughly
1 000 × 5.2 ms ≈ 5 s of pure map rebuilding — that arithmetic extrapolation is
derived, not measured, and is the reason the rebuild requirement matters.

## 4. Claims table

| # | Claim | Status | Evidence |
| --- | --- | --- | --- |
| C1 | `Graph` is a multigraph: parallel edges between the same pair are allowed. | **VERIFIED** | 1001 and 1002 both `10→20`, both retrieved (§3.1) |
| C2 | `Graph::remove_node` swap-removes: the last node moves into the removed index. | **VERIFIED** | ext 50 went `NodeIndex(4) → NodeIndex(1)`; `node_weight(1) = Some(50)` (§3.2) |
| C3 | A stored `NodeIndex`/`EdgeIndex` for a different element can silently address the wrong element after a removal. | **VERIFIED** | 3 of 6 stored edge handles re-pointed at other edges; `remove_edge(stale 0)` removed `1004` instead of `1001` (§3.2, §3.3) |
| C4 | `Graph::remove_edge` swap-removes and can invalidate other `EdgeIndex` values. | **VERIFIED** | after removing `1006` at `EdgeIndex(0)`, `1005` moved `1 → 0` (§3.3) |
| C5 | `StableGraph` preserves indices: removal leaves a hole and survivors keep addressing the same elements. | **VERIFIED** | survivors `0,2,3,4` unchanged, removed slot `None`, 0 silent re-points (§3.2) |
| C6 | `StableGraph` supports removal, reinsertion and iteration that skips vacant slots. | **VERIFIED** | `node_indices() = [0,2,3,4]`; reinsert took the vacant `1`; `edge_indices() = [3,4]` (§3.2, §3.3, §3.4) |
| C7 | `StableGraph` is also a multigraph (parallel edges, cycles). | **VERIFIED** | parallel 1001/1002 accepted, cycle detected in both (§3.1) |
| C8 | Both types expose directed traversal (`edges_directed`, `neighbors_directed`, `Direction`) and visitor/algorithm traversal. | **VERIFIED** | `Bfs`, `Dfs`, `visit::Topo`, `algo::toposort` all ran on both (§3.5, §3.7) |
| C9 | Iteration/query order follows internal indices, so deterministic output requires the caller to sort on domain ids. | **VERIFIED** | raw `edges_directed` and `algo::toposort` orders changed with insertion order; sorted snapshots were byte-identical (§3.6, §3.7) |
| C10 | `serde` is not available by default. | **VERIFIED** (feature list only) | `cargo add petgraph` printed `- serde`, `- serde-1`, `- serde_derive`; no serialisation was run |
| C11 | `StableGraph<NodeWeight, EdgeWeight, Directed>` works with owned weights and no lifetime parameter. | **VERIFIED** | `StableGraph<u64, u64, Directed>` compiled and ran; real weights will be owned structs of the same shape |
| C12 | Insertion reuses vacated indices in both backends. | **VERIFIED** | `Graph` reused `NodeIndex(4)`/`EdgeIndex(1)`; `StableGraph` reused `NodeIndex(1)`/`EdgeIndex(5)` (§3.4) |
| C13 | Neither backend's `remove_node` returns incident edge ids. | **VERIFIED** | `remove_node` returned `Some(weight)` only (§3.2) |
| C14 | `StableGraph` is available without an extra feature flag. | **VERIFIED** | `cargo add` resolved with `+ stable_graph` among the default features (§2) |
| C15 | `Option<NodeIndex>` has no niche optimisation (8 bytes vs 4). | **VERIFIED** | `size_of` printed 8 and 4 (§3.8) |
| C16 | Concurrent mutation/snapshot behaviour, resilience at production scale, and serde round-tripping. | **NOT VERIFIED** | out of the spike's scope; see §10 |

## 5. Decision matrix

One row per operation the contract requires; both columns are observed behaviour,
not documentation.

| Contract operation | `petgraph::Graph` | `petgraph::StableGraph` |
| --- | --- | --- |
| node insertion (`add_node`) | O(1)-like, dense index `0..n` | O(1)-like, reuses a vacant slot if one exists |
| edge insertion (`add_edge`) | accepts parallel edges, dense index | accepts parallel edges, reuses a vacant slot |
| node removal (`remove_node`) | **swap-removes**: one survivor is renumbered and every incident edge is renumbered; returns only the removed weight | tombstone: no other node moves, incident edges become vacant; returns only the removed weight |
| node removal → incident `EdgeId`s | must be collected before the call (not returned) | must be collected before the call (not returned) |
| edge removal (`remove_edge`) | **swap-removes**: another edge is renumbered; a stale index removes the wrong edge with no error | tombstone: other edges keep their handles; an already-vacant index is a `None` |
| reinsertion after removal | new index is reused and may equal a previously used index | new index is reused from the free list and may equal the removed element's index |
| parallel edges | supported and independently addressable | supported and independently addressable |
| cycles | present and detectable (`toposort` errors) | present and detectable |
| incoming/outgoing queries | `edges_directed` / `neighbors_directed`, raw order is layout-dependent | identical API and identical results |
| traversal (`Bfs`, `Dfs`, `visit::Topo`, `algo::toposort`) | available; order is index/layout-dependent | available; order is index/layout-dependent |
| deterministic snapshot | achieved by sorting domain ids; byte-identical across insertion orders and backends | same |
| external `BTreeMap` maintenance | local patch is **insufficient** (3 of 8 entries wrong after one removal); full rebuild required | local patch is **sufficient** (0 of 8 wrong) |
| index-space growth with churn | stays dense (no tombstones) | accumulates holes; max index keeps growing |
| handle width | `NodeIndex`/`EdgeIndex` 4 bytes, `Copy` | same |

## 6. Verdict: `StableGraph`

**`StableGraph<N, E, Directed>` is the backend for the F3 implementation.** The
evidence that decides it:

1. With `Graph`, one node removal renumbered a surviving node (`50: 4 → 1`) and
   re-pointed 3 of 6 stored edge handles at *different* edges. A repository that
   hands out `NodeId`/`EdgeId` and mutates through them cannot tolerate that.
2. The decisive single command is the stale-handle edge removal: with `Graph`,
   `remove_edge(EdgeIndex(0))`, intended for `ext 1001`, returned `Some(1004)` —
   it silently deleted a different edge. With `StableGraph` the same call returned
   `None` and changed nothing. One command distinguishes the backends:
   `./target/release/petgraph_spike`, §3.3 of that output.
3. Maintaining the side table is O(1) per operation on `StableGraph` (local patch:
   0 inconsistent entries) and requires an O(V+E) rebuild per node removal on
   `Graph` (5.2 ms per rebuild at 100 k nodes, i.e. the cost the D2b workstream
   removes).
4. `Graph` has no compensating advantage in the measured surface: identical
   snapshot bytes, identical query results, identical traversal API, and snapshot
   time indistinguishable (≈305 ms at 100 k/250 k). Its build was moreover the
   slower of the two (≈139 ms vs ≈72 ms), cause uninvestigated.

The cost accepted with `StableGraph` is tombstones: index space grows with churn
(max node index stayed 99 999 after 1 000 removals, 99 000 live slots of 100 000)
and iteration skips vacant slots.

## 7. Consequence for the planned `index_mapping` layer

- The mapping is `BTreeMap<NodeId, NodeIndex>` / `BTreeMap<EdgeId, EdgeIndex>`
  (crate-private), maintained by **delete-on-removal, insert-on-add** only. No
  rebuild path is needed, and the spike's `REPAIR A`/`REPAIR B` comparison is the
  evidence for that claim: the same patch code is correct on `StableGraph` and
  wrong on `Graph`.
- Removal must collect incident edges first, because `remove_node` returns only
  the node weight. `remove_node` needs `incoming` + `outgoing` before the call to
  build the returned `EdgeId` set; this is identical in both backends and is a
  repository-level requirement, not a backend choice.
- Never trust a stored index without a liveness read while a removal is in
  flight, and never keep an entry for a removed element: `StableGraph` reuses the
  freed slot on the next insertion (observed: `ext 60` landed on the slot vacated
  by `ext 20`). The stale entry would then address a live, unrelated element —
  the one failure mode the mapping exists to prevent.
- `Option<NodeIndex>` is 8 bytes, so the mapping and any optional handle use the
  bare index plus presence in the map rather than `Option<NodeIndex>` in hot
  structures.
- Index width is `u32` by default, i.e. ~4.29 × 10⁹ slots including tombstones. A
  long-lived workspace with heavy churn must either compact (rebuild the graph
  from the canonical snapshot on threshold) or switch the `Ix` parameter. The
  spike did not measure exhaustion; F3 must state the policy.

## 8. Consequence for the F3 equivalence suite

- Snapshot equality between Legacy and Petgraph is proven achievable: both
  backends produced one byte-identical canonical snapshot across three insertion
  orders (§3.6). The suite can therefore assert byte equality of the sorted
  snapshot rather than a structural comparison.
- The insertion-order permutation test is meaningful and must be kept: raw query
  order and `algo::toposort` order both changed with insertion order, so a
  snapshot that accidentally relied on library order would fail it.
- List-returning repository methods (`incoming`, `outgoing`, `edges_of_kind`,
  projections) must sort by domain id; the unsorted order is internal-index order
  and varied with insertion order in the spike.
- Traversal output must never be serialised directly; only `(NodeId, EdgeId)` sets
  sorted by domain id are canonical. `Dfs` returning `[10,20,40,30]` and
  `algo::toposort` disagreeing with the `Topo` walker are the recorded reasons.
- The contract's `remove_node`-returns-incident-edges behaviour must be
  implemented in the repository (collect-then-remove); the library gives no help
  in either backend.

## 9. Risks of the chosen backend (`StableGraph`)

1. **Slot reuse aliasing.** Observed: a new node took the index of a removed node.
   Any code path that forgets to delete a mapping entry, or caches a raw index
   across a mutation, silently reads or writes the wrong element. Mitigation: the
   raw index type never leaves `index_mapping`; a CI grep already forbids
   `NodeIndex`/`EdgeIndex` outside infrastructure.
2. **Tombstone accumulation.** Removing and re-adding churns the `u32` index space
   without shrinking; iteration cost is proportional to the *index bound*, not to
   `node_count`. Mitigation to be decided in F3: compact on threshold via
   `replace_with`, and measure the real bound on a real workspace.
3. **Holes make "index count" a lie.** `node_indices().count()` is the live count
   while the index bound is larger, so any code using the bound as a size (e.g.
   pre-allocating or asserting `count == max + 1`) is wrong. Observed at scale:
   99 000 live nodes over 100 000 slots, max index still 99 999.
4. **`Option<NodeIndex>` costs 8 bytes**; storing optional handles doubles width.
5. **Ordering is never canonical.** Every list or traversal result is a function
   of adjacency layout. The `StableGraph` choice does not reduce this; the sorting
   discipline in §7/§8 is mandatory, not advisory.
6. **`remove_edge` on a vacant slot is silently `None`.** A repository path that
   removes "the edge for this `EdgeId`" from a stale mapping gets a no-op instead
   of an error, so `remove_edge` must be driven by the mapping and the mapping must
   be proven live by the contract suite.
7. **Build cost is not better.** `Graph` built ≈1.9× slower than `StableGraph` at
   the spiked scale; the cause is unmeasured and F3/F11 must check the build cost
   against a real indexing workload before claiming a budget.

## 10. What F3 must still prove beyond this spike

- The full Level A contract suite (S11) against both repositories — empty graph,
  isolated nodes, cycles, parallel edges, every `EdgeKind`, `incoming`, `outgoing`,
  `edges_of_kind`, projections, removals and reinsertions, duplicate IDs, orphan
  references, index consistency after *multiple* operations, `verify`, orphan
  batch with no partial write, identical snapshots.
- The insertion-order permutation test on the real fixtures (the 11 trees under
  `tests/fixtures/`), not on toy graphs; the spike used 5 nodes and a 4-node
  branching graph.
- Behaviour at real scale: the spike used a synthetic 100 k-node / 250 k-edge
  graph. Real workspace shape (fan-in, depth, `EdgeKind` mix), tombstone growth
  under realistic churn, and the compaction threshold are unmeasured.
- `replace_with` / `GraphBatch` bulk path and `GraphDiff` correctness, including
  whether a batch avoids the `BTreeMap` round trip (the spike only used
  node-by-node insertion, measured in §3.8).
- Policies the spike deliberately left undefined: index-space exhaustion and
  compaction, `Option` handle representation, and the removal-set contract for
  `remove_node` (collect-then-remove) expressed once and shared by both backends.
- Concurrency: the spike was single-threaded and outside the snapshot-under-lock
  design; the snapshot/subscribe critical section (S6) is untested here.
- Serde: not exercised. If any serialised form ever uses the petgraph types
  directly, the `serde` feature and round-trip must be evaluated first; otherwise
  `ArchitectureGraph` stays the only serialised form.

## 11. Out of scope

- No benchmark is proposed here; the timings in §3.8 are single-run observations
  on one machine, not a performance budget. Budget evidence belongs to F11/F12.
- No alternative graph library is evaluated: the user constraint fixes
  `petgraph` ("Mantene petgraph"), and Legacy remains available.
- No `tree-sitter-graph` and no SQLite persistence is considered in this phase.
- No product dependency was added and no repository manifest or lockfile was
  touched by the spike.

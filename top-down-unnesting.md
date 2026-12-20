# Top-down unnesting in cod: findings

These notes collect what we learned on 20 December 2026 while planning to implement Neumann's 2025 top-down unnesting in `cod`.
They are input for the implementation plan and for the "Nesting deeper" chapter.

The 2025 paper's motivating problem (§2.3) is a cross product of two domains that the bottom-up algorithm builds when dependent joins are nested.
It doesn't appear in `cod` as it stands, because `cod` copies the domain $D$ instead of sharing it.
The problem appears once $D$ is shared and a later pass may not change a shared node's columns, which is the natural choice for an engine.
Each way the bottom-up order can avoid it has a cost: copying $D$ recomputes the left input many times, and widening a shared $D$ makes the rewriter revisit work it already finished.
The top-down order avoids the cross product and the revisiting together, because it builds the merged domain before anything shares it.
With substitution through equivalence classes, the top-down order is also cheaper on the book's query, because it sees the equalities from every level at once.

## Top-down unnesting in cod's terms

Neumann's formalization report (2024, §5) shows that the top-down algorithm does implicitly what the 2015 push-down rules do, plus one new law, applied from the outermost dependent join downwards:

$$D \bowtie_{dep} (R_1 \bowtie_{dep} R_2) \equiv (D \bowtie_{dep} R_1) \bowtie_{dep} R_2 \quad \text{(Lemma 4.18)}$$

When the outer $D$ reaches an inner dependent join, it goes into the inner join's left input only.
The inner join is then unnested with its own domain $D' = \Pi^{\mathrm{set}}(D \bowtie_{dep} R_1)$.
$D'$ contains the outer domain's columns as well as the inner ones.
That is what the paper calls merging with the parent unnesting (2025, Fig. 6, lines 28–32), and the reason it can say that it never pushes different $D$ sets across dependent joins (2025, §3.2).

Most of the paper's machinery maps onto what `cod` already has:

| 2025 paper | cod |
|---|---|
| `accessing(join)`, computed with lowest common ancestors | `F(T) ∩ A(D)`, computed by `free()` |
| `outerRefs` | the attributes of $D$ |
| `repr` and fresh column names | not needed: `cod` joins on matching names with the `natural` field; the paper renames because Umbra needs unique column names (2024, §5) |
| `simpleDJoinElimination` | `pull_up_predicates`, which looks through fewer operators |
| `cclasses` and substitution | not implemented; one hand-written test, `count_query_with_substitution` |

Substitution through equivalence classes is the part with new content.
It replaces the join with $D$ by a map $\chi$ when every column of $D$ is bound by an equality (2024, Lemma 4.2).
The top-down order has the equalities from every level at hand when it reaches the leaves.

## The first comparison: copied D

A prototype of about 40 lines added Lemma 4.18 and a top-down driver to `cod`'s existing `push_down`.
It compared the two orders on two queries:

- the book's "Nesting deeper" query: students with an exam on which nobody else did better;
- the 2025 paper's §2.3 example, on generated tables `t1(a, f)`, `t2(a, b)` and `t3(a, b, v)`.

The §2.3 tables have 12 values of `t1.a`, of which 6 pass `f = 123`, and 3 values of `t2.b` for each `t1.a`.
The query's thresholds are lowered to `1 < cnt` and `1 < t`, so that the small tables produce a result.

"Rows" below is the number of rows produced by every node of the decorrelated plan, added up.
It counts work, not time, and ignores that `cod` evaluates every join as a nested loop.

| Query | Both correct | Bottom-up: nodes, rows | Top-down: nodes, rows |
|---|---|---|---|
| Nesting deeper | yes | 25, 166 | 29, 196 |
| §2.3 | yes | 40, 2,502 | 40, 2,502 (identical plan) |

### Why the §2.3 problem didn't show

After the first pass, the inner domain is `Π_set[t2.b](σ[t2.a = t1.a](t2))`, which still has `t1.a` free.
In `cod` this domain is an ordinary `Π_set` node.
When the outer pass pushes its domain into it, the 2015 projection rule applies:

$$D \bowtie_{dep} \Pi_A(T) \equiv \Pi_{A \cup \mathcal{A}(D)}(D \bowtie_{dep} T)$$

The projection is widened to `Π_set[t1.a, t2.b]`: the pairs of values that actually occur together, 18 of them.
That is the domain of the join, not the cross product of the two domains.

The paper's figure for the second pass (2025, §2.3) shows a different shape:

```
Π_T1.a  ⋈[t3.a = t1.a]  ( Π_T2.b( σ[t2.a = t1.a]( Π_T1.a × T2 ) )  ⋈[t3.b = t2.b]  T3 )
```

Inside the inner domain, `t1.a` is bound and then projected away again, so the domain keeps only `t2.b`.
The outer domain is then joined in once more above it.
The group by above sees every `t1.a` combined with every `t2.b`, and only later joins remove the combinations that don't occur.

### Why top-down was worse on the book's query

When the outer pass runs bottom-up, the middle level is already a regular join, and simple unnesting can lift `e.sid = s.id` into the outer semi join.
The top-down order meets the middle level while it is still a dependent join, and `pull_up_predicates` doesn't look through dependent joins.

Lifting the filter anyway would be worse.
The inner domain would become `Π_set[e.course, s.id](D × e)`, a cross product.
The paper avoids this by recording the lifted equality in `cclasses` and substituting.
This issue is separate from the sharing question below.
Substitution resolves it without lifting the filter; see "Substitution with equivalence classes".

## The root cause: a shared D with fixed columns

An engine doesn't compute $D$ from a second copy of the left input.
The 2015 paper says so itself (§3.2, after the push-down rules):

> Thus, if (after decorrelating the subquery), the top-most join is a hash-join which stores T1 in a hash table, the memory consumption for that join is at most doubled by computing D. […] If we know that the values from T1 are duplicate free, for example because they contain a key, we can even avoid materializing D and read the join hash table instead, removing any overhead.

So $D$ is computed once and read from every place that needs it.
The question is what happens when the outer pass reaches a shared inner $D$.
All its consumers receive the same outer $D$, and the rewriter has two choices:

- **Widen it.**
  Rewrite inside the shared node to `Π_set[t1.a, t2.b](…)`, and give every consumer the same new node.
  Its columns change, so every consumer now also sees `t1.a`.
- **Keep its columns.**
  Bind `t1.a` inside the shared node, but project back to `t2.b`, because the consumers were built against that schema.
  The outer domain then has to be joined in again above the consumers.

Keeping the columns produces the figure's shape.

A second spike tested this.
It added a `Shared` node that caches its rows by the values of its free variables, and a rewriter with three ways to represent $D$.
"Rows" counts a shared node and everything below it once.

| Query, order | Copied D: rows, largest node | Shared, widened: rows, largest node | Shared, columns fixed: rows, largest node |
|---|---|---|---|
| Nesting deeper, bottom-up | 166, 24 | 127, 24 | 259, 72 |
| Nesting deeper, top-down | 196, 24 | 149, 24 | 149, 24 |
| §2.3, bottom-up | 2,502, 1,296 | 2,166, 1,296 | **9,150, 7,776** |
| §2.3, top-down | 2,502, 1,296 | 2,166, 1,296 | 2,166, 1,296 |

All twelve plans give the correct result.
Bottom-up with fixed columns produces this part of the §2.3 plan:

```
⋈[true]  (7776 rows)
  ⋈[true]  (108 rows)
    → shared#2  (6 rows)      the outer D, Π_set[t1.a]
    → shared#3  (18 rows)     the inner D, Π_set[t2.b] over Π_set[t1.a, t2.b](…)
  scan t3  (72 rows)
```

The outer domain is crossed with the inner one: 6 × 18 = 108 pairs, where only 18 occur together.
Everything above grows by the same factor, and the join with `t3` produces 7,776 rows instead of 1,296.
The factor grows with the data: with thousands of values in each domain, millions of combinations against thousands.

The top-down order never meets a shared domain that it would have to widen.
It builds `Π_set[t1.a, t2.b]` before anything shares it, so its plans are the same with and without fixed columns.

Whether Umbra or DuckDB actually keep the columns of a shared $D$ fixed is inferred from the shape of the paper's figure, not checked.
DuckDB shares $D$ through a "delim scan" before version 2.0 and a materialised CTE from 2.0 on, according to the user; both have a fixed schema, which fits the inference, but the source is still to be checked.
The spike shows that fixed columns produce that shape, not that these engines have them.

## The cost of avoiding it bottom-up

The bottom-up order has three ways to deal with the inner domain, and each one has a cost.

### Copying D: recomputing the left input

Copying is what `cod` does today.
$D = \Pi^{\mathrm{set}}(L)$ copies the whole left input $L$, and every copy is computed separately.
Two kinds of rule put $D$ in two places:

- the count-bug fix for a scalar aggregate, `D ⟕ Γ(D ⋈dep T)`;
- a join whose two sides both depend on $D$, and the set operations.

Nesting multiplies the copies: each copy of an inner domain contains its own copy of its left input, which contains copies of the outer domain.
In the copied §2.3 plan:

- the outer left input `σ[f = 123](scan t1)` is computed 5 times: once as the outer join's left input, and once for each of 4 copies of the outer domain;
- the outer domain is built 4 times: twice by the count-bug fix for `count(*)`, and twice more inside the 2 copies of the inner domain;
- the inner domain is built twice, by the count-bug fix for `sum`;
- `t2` is scanned 3 times.

Here the copies cost 336 rows (2,502 against 2,166), because each left input is a scan and a filter.
$L$ can be arbitrarily complex, such as a join of several tables, and the number of copies grows with the nesting depth.
I expect roughly a doubling for each level with a scalar aggregate; that is reasoning from the two rules above, measured only for two levels.
The paper's motivating query, `crash.sql`, has six nested dependent joins.

Asymptotically, copying still beats a dependent join: the number of copies depends on the query, not on the data.
In practice, recomputing a complex $L$ dozens of times can cost more than the unnesting saves.
No engine copies, and the 2015 paper doesn't propose it.

### Sharing D with fixed columns: the cross product

This is the §2.3 problem above.
Each domain is computed once, but the cross product of the domains grows with the data.

### Sharing D and widening it: revisiting finished work

Widening a shared domain avoids both costs on §2.3: 2,166 rows, the same as top-down.
It is hard to implement in a tree walk, because a widened node changes its schema under every consumer:

- **Consumers the walk has already finished.**
  A consumer and everything above it now receive a column they weren't built for.
  Projections, join conditions and column lists above it may need revisiting, so a subtree is never final when the walk leaves it.
- **Consumers outside the rewritten region.**
  A consumer outside the dependent join being unnested doesn't receive the outer domain.
  It needs the old, narrow node, so the walk has to keep both versions and the node is no longer shared.
  The walk can't know whether this happens until it has seen every consumer.

The spike avoided both problems for reasons that don't carry over to an engine.
`cod` builds new nodes instead of changing old ones, and computes `A(T)` on demand, so no parent stores a schema that could go stale.
A memo keyed by (shared node, $D$) gave every consumer the same rewritten node.
In the §2.3 query, every consumer of the inner domain lies inside the outer join's right side.
An engine whose plan nodes store their schemas or resolved column references gets none of this for free.
I believe DataFusion's `LogicalPlan` nodes carry their schemas, but that is from memory.

## Top-down unnesting with a shared D

The top-down order shares every domain, never changes a shared node's columns, and still builds no cross product.
It pushes the outer domain into the inner join's left input first (Lemma 4.18), and builds the inner domain from the result.
That domain already has the outer columns, so nothing shared ever needs widening.

| Representation of D | Cost |
|---|---|
| Copied | No cross product; the left input is recomputed for every copy, and the copies multiply with nesting depth |
| Shared, columns fixed, bottom-up | Each domain computed once; the cross product of the domains, which grows with the data |
| Shared, widened, bottom-up | Both avoided; the rewriter revisits finished subtrees and must track every consumer of a shared node |
| Shared, top-down | Both avoided; each subtree is final once the walk leaves it |

The 2025 paper presents the top-down order as a fix for performance.
That it also makes the rewriter simpler, because shared nodes are never revised, is our own observation; the paper doesn't say it.

## Substitution with equivalence classes

Substitution is an optional last step of pushing $D$ down.
Where the rules would produce $D \times T$, and a filter that stays higher up declares every column of $D$ equal to a column of $T$, the cross product is replaced by maps:

```
σ[e.sid = s.id]( Π_set[s.id](students) × e )   →   σ[e.sid = s.id]( χ[s.id: e.sid](e) )
```

The map produces a superset of the domain: it can produce `s.id` values that aren't in $D$.
That is allowed, because $D$ may be any duplicate-free superset of the bindings that are needed (2024, Theorem 4.1), and the join on $D$ at the top removes the extra values.
Lemma 4.2 of the 2024 report proves that the map gives the same rows as the cross product wherever the cross product has a row.
The filter has to stay: `cod`'s test `substitution_needs_the_filter_for_null` shows that without it, an exam with a NULL student id is matched to Dee, whose id is NULL, by the IS semantics of the join on $D$.

Equivalence classes find the equal columns.
The paper collects them on the way down in a union-find structure, `cclasses`, so that chains such as `a = b` and `b = c` are found too (2025, §3.2).
Where the walk would write $D \times T$, it looks for a column of $T$ in the class of each column of $D$.
`cod` doesn't need the paper's `repr` mapping, because a map can produce the column under $D$'s own name, and the natural join above still matches by name.

### The substitution spike

A third spike added equivalence classes and substitution to the second spike's rewriter, and compared all variants with and without substitution.
It uses equalities only from selections, inner join predicates and the dependent join's predicate.
The classes are reset below other join kinds, set operations, renames and shared nodes.
It always substitutes when it can, with no cost decision.
A third query was added: students with no exams (`count = 0`), where Dee's NULL id tests that the filter stays.

All 36 plans give the correct result.
Rows produced by all nodes, without and with substitution:

| Query | Order | Copied D | Shared, widened | Shared, columns fixed |
|---|---|---|---|---|
| Nesting deeper | bottom-up | 166 → 119 | 127 → 127 | 259 → 187 |
| | top-down | 196 → 118 | 149 → **101** | 149 → **101** |
| §2.3 | bottom-up | 2,502 → 828 | 2,166 → 870 | 9,150 → 1,626 |
| | top-down | 2,502 → 828 | 2,166 → 870 | 2,166 → 870 |
| Count = 0 | either | 77 → 51 | 73 → 55 | 73 → 55 |

The row count counts each shared node's wrapper as a node of its own.
That is why the shared plans with substitution show 42 rows more than the copied ones on §2.3; the plans are otherwise identical.

### Why top-down wins on the book's query

Top-down with substitution needs 101 rows, against 127 for the best bottom-up variant.
It still doesn't lift `e.sid = s.id` past the dependent join, and it doesn't need to.
The filter stays on the inner join's left input, so when $D$ reaches `scan e`, the equality is in its classes, and the walk writes `χ[s.id: e.sid](scan e)` instead of `D × e`:

```
⋈[true; natural e.course, s.id]  (5 rows)
  σ[e.sid = s.id]  (5 rows)
    χ[s.id: e.sid]  (6 rows)
      scan e  (6 rows)
  …
    shared#2  (4 rows)
      Π_set[e.course, s.id]  (4 rows)
        σ[e.sid = s.id]  (5 rows)
          χ[s.id: e.sid]  (6 rows)
            scan e  (6 rows)
```

The inner domain is built from exams alone, 4 pairs that occur together, and `students` is scanned only once, as the semi join's left input.

Bottom-up substitutes too, but loses the link between the levels.
The inner pass sees only `e2.course = e.course`, and substitutes `e.course` from `e2.course`.
`s.id` is still free at that point, and the only equality on it, `NOT e2.sid = s.id`, is negated and so unusable.
The outer pass then crosses its domain, `Π_set[s.id](scan s)`, with that.
The group by in the minimum works on every combination of student and course, 7 groups, where top-down has 2.
Substitution produces a superset of the domain, and in bottom-up that superset is again a cross product of two domains: a smaller version of the §2.3 problem.

### What substitution costs on §2.3

Substitution helps every variant on §2.3.
In top-down, $D$ disappears from the inner part entirely: `χ[t1.a: t3.a]` and `χ[t2.b: t3.b]` over `scan t3`, which is the paper's final plan (2025, §3.2).

It also loses selectivity.
`χ[t1.a: t2.a]` isn't limited to the 6 values of `t1.a` that pass `f = 123`, so the plan computes the sums for all 12 (36 groups, where 18 are needed).
It still wins here, because the tables are small and `f = 123` passes half the rows.
With a more selective filter, keeping the join with $D$ would win, which is the choice the paper's walkthrough makes for `σ f = 123` (2025, §3.2).
Whether to substitute is a cost decision, and the spike shows both sides of it.

Bottom-up with fixed columns still produces part of the cross product with substitution: 1,626 rows against 870.

## Consequences for cod and the book

Decided:

- `cod` keeps copying $D$, as a measured contrast that shows what not sharing costs and why sharing is needed at scale.
- `decorrelate` takes the representation of $D$ as an explicit parameter, for example an enum `Domains::Copied` or `Domains::Shared`, not a boolean.
- The cost count counts a shared node once; otherwise copying and sharing look equally expensive.
- The widened variant is a remark in the chapter, not a third mode.

Proposed, not yet decided:

- A `Shared` node in `cod`, like the spike's: it caches its rows by the values of its free variables, `explain` prints it once with references elsewhere, and rewrites keep it shared.
- Bottom-up `decorrelate` with shared domains keeps their columns fixed, so the 2015 algorithm shows the cost that the top-down order removes.
- `decorrelate_top_down`, with Lemma 4.18 as a new case in `push_down`, run against every existing whole-query test.
- The chapter shows three plans for one query: copied, shared bottom-up, shared top-down.
  The copied plan needs a query where the copies add up, with deeper nesting or a more expensive left input than the spike's.
- Substitution with equivalence classes in `push_down`, with an explicit policy parameter (always or never), since `cod` has no cost model.
  It is what makes top-down cheaper on the book's query.
- "General unnesting" and "Nesting deeper" currently print copied plans.
  With sharing as the default, they would print shared nodes, and the text should introduce sharing where $D$ first appears.

## Open questions

- How DuckDB represents $D$: according to the user (20 December 2026), DuckDB before 2.0 uses a special "delim scan", and 2.0 and later create a materialised CTE.
  Both read a shared result with a fixed schema.
  Still to check in DuckDB's source before the book describes it: the representation in each version, whether a later pass can change a shared domain's columns, and whether 2.0 also changed the order in which nested dependent joins are unnested.
- Which equalities may substitution use?
  The spike keeps equalities from above a group by; my argument that this is valid is that the equal column is then a grouping column, but it isn't proven.
  Equalities from outer, semi, anti and mark join predicates need the join kind taken into account (2025, §3.3, `rewriteColumnsForJoin`).
- Does substitution give correct results on `cod`'s other whole-query tests (Q1, Q2, mark and single joins, set operations)?
  The spike ran on three queries.

Answered by the substitution spike:

- Substitution makes top-down cheaper than bottom-up on the book's query (101 rows against 127).
- Top-down simple unnesting doesn't need to lift filters past a dependent join for that query: the filter is more useful where it is, as an equality for substitution.
- Out of scope unless decided otherwise: the 2025 paper's §4 constructs (correlated full outer join conditions, `WITH RECURSIVE`, CTEs shared within a query, `ORDER BY … LIMIT` and window functions), since `cod` has none of these operators.

## Sources and evidence

- Neumann, *Improving Unnesting of Complex Queries*, BTW 2025 (`sources/neumann2025.pdf`): the problem in §2.3, the algorithm in §3, the evaluation on Umbra only in §5.
- Neumann, *A Formalization of Top-Down Unnesting*, 2024 (`sources/neumann2024.pdf`): Theorem 4.1 (a domain may be a superset), Lemma 4.2 (substitution), Lemma 4.3 (projection), Lemma 4.18 (nested dependent joins), §5 (the algorithm as push-down rules).
- Neumann and Kemper, *Unnesting Arbitrary Queries*, BTW 2015 (`sources/neumann2015.pdf`): the projection rule and the passage on reading $D$ from the join's hash table, both in §3.2.
- The spikes are in the session scratchpad, which may be cleared: `/private/tmp/claude-501/-Users-pepijn-RustroverProjects-algebra/91dc4d4f-32d7-4884-b645-af1ebc6e0a29/scratchpad/spike/src/main.rs` (with substitution), and `main_sharing.rs.bak` in the same directory (the sharing spike before substitution).
  The fixed-column rule there is valid only because every shared node is a domain.
  All numbers in these notes come from that code; the inferences about Umbra, DuckDB and DataFusion are marked where they appear.

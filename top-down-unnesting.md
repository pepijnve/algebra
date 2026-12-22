# Top-down unnesting in cod: findings

These notes collect what we learned on 20 December 2026 while planning to implement Neumann's 2025 top-down unnesting in `cod`.
They are input for the implementation plan and for the "Nesting deeper" chapter.

The 2025 paper's motivating problem (§2.3) is a cross product of two domains that the bottom-up algorithm builds when dependent joins are nested.
It didn't appear in `cod` at first, because `cod` copied the domain $D$ instead of sharing it.
The problem appears once $D$ is materialised and a later pass may not change a materialised domain's columns.
Our hypothesis is that an engine gets there by materialising each domain as soon as it is built; see "Why an engine would keep a domain's columns".
Each way the bottom-up order can avoid it has a cost: copying $D$ recomputes the left input many times, and widening a shared $D$ makes the rewriter revisit work it already finished.
The top-down order avoids the cross product and the revisiting together, because it builds the merged domain before anything shares it.
With substitution through equivalence classes, the top-down order is also cheaper on the book's query, because it sees the equalities from every level at once.

On 21 December 2026 we added what we learned from DuckDB's source and from implementing the design in `cod`.
The new sections are "Why bottom-up has to change a finished domain", "How DuckDB does it", "Why an engine would keep a domain's columns" and "What cod implements".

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
| `cclasses` and substitution | `Equalities`, followed in chains, and `Substitute::Always`; see "What cod implements" |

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

Whether Umbra keeps the columns of a shared $D$ fixed is inferred from the shape of the paper's figure, not checked.
The spike shows that fixed columns produce that shape, not that Umbra has them.
DuckDB never meets this case, because it unnests outermost first and materialises its domains only after unnesting; see "How DuckDB does it".

## The cost of avoiding it bottom-up

The bottom-up order has three ways to deal with the inner domain, and each one has a cost.

### Copying D: recomputing the left input

Copying is what `cod` did before it had domain nodes.
A plan from `decorrelate_with` costs the same before `materialise` runs, because every place that reads a domain node evaluates it; see "What cod implements".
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

## Why bottom-up has to change a finished domain

Bottom-up knows from the start that the inner subquery reads the outer query.
What it can't do yet is get the values.
In §2.3, the inner dependent join's left side is the middle level, `σ[t2.a = t1.a](t2)`.
It produces `t2.b`, but it only reads `t1.a`: the values of `t1.a` come from `t1`, outside this join.
The inner pass therefore builds its domain from `t2.b` alone, `Π_set[t2.b](σ[t2.a = t1.a](t2))`, and leaves `t1.a` free, to be bound later.
It pushes that domain down to the leaves of the inner subquery with the free variable still in it.

The outer pass then pushes its own domain through the whole rewritten tree, and reaches the inner domain, which still reads `t1.a`.
Crossing with $D$ where the dependency ends, `D × T`, is normal in both orders; the problem is this one place.
The three ways out are the three variants above:

- copy the inner domain and rewrite every copy, which repeats work;
- widen the one shared domain to the pairs that occur, which means revisiting everything that reads it;
- keep its columns and cross it with the outer domain, which builds the cross product.

Top-down resolves the binding once, where the outer domain reaches the inner dependent join.
The outer domain goes into that join's left side only, where it meets `t2` like any leaf: `D × t2`, filtered by `t2.a = t1.a`.
The inner domain is built from that result, so it already has `t1.a`, and holds the pairs that occur, not every combination.
Free variables still occur in subtrees, but every domain is closed when it is built, so no later pass has to fill one in.

## How DuckDB does it

We read DuckDB's source on 21 December 2026, at commit `7a68f04` on `main`, and compared it with the tags v2.0.1 and v1.5.6.

- DuckDB unnests outermost first.
  It has done so since nested correlated subqueries were added in February 2019 (commit `9a1f79b`, "Support for nested subqueries"): "nested subqueries will only be planned AFTER the current subquery has been flattened entirely" (`plan_subquery.cpp` in v0.2.0).
  Neither the commit nor the code says why.
  PR #7528 (May 2023) extended the same order to nested LATERAL joins, "like in the case of subqueries".
- When the pushed domain reaches a nested `LOGICAL_DEPENDENT_JOIN`, `flatten_dependent_join.cpp` pushes it into that join's left side and unnests the join with the combined columns, which is Lemma 4.18 in practice.
  `AttachDomainToIndependentSubtree` is the `D × T` case: it decorrelates the subtree on its own and then crosses it with the domain.
- During unnesting, the domain is a delim join, which computes the distinct values of the correlated columns once, and `DelimGet` leaves that read them by table index.
  The domain has been shared like this since January 2019 (commit `3a63f29`).
- After unnesting, `DelimJoinCTERewriter` turns every delim join into a materialised CTE and every `DelimGet` into a reference to it (`RewriteDelimScanReferences`).
  The setting `delim_join_as_cte` controls this.
  It defaults to true in v2.0.1 and on `main`, and doesn't exist in v1.5.6.
  Because this happens after unnesting, a domain CTE never has free variables, and nothing is ever pushed into one.
- v1.5.6 throws "Nested lateral joins or lateral joins in correlated subqueries are not (yet) supported" when push-down reaches a `LOGICAL_DELIM_JOIN`.
  There is no rule to push a domain into one that is already built.
- A CTE that the user writes is treated like a base table when its definition doesn't read the domain (`PushDownCTE`).
  When its definition does read the domain, DuckDB widens it: it pushes the domain into the definition, adds the correlated columns (`cte.column_count += correlated_columns.size()`), and patches every reader (`PatchAccessingOperators`).
  A DuckDB CTE node holds its readers in its body, so none of them lies outside the rewritten region.
- $D$ is computed from the join's outer input once that input is materialised.
  In a `LEFT_DELIM_JOIN`, the outer side is the probe side: DuckDB buffers it in a `ColumnDataCollection`, feeds it through a `DISTINCT` aggregate to get $D$, and probes by scanning the buffer.
  In a `RIGHT_DELIM_JOIN`, the duplicate-eliminated side is the build side, and DuckDB sends it into the join's hash table and the `DISTINCT` at once, which is the case the 2015 paper describes.
  We read the operators' setup code, not the full execution path.

DuckDB doesn't document why it unnests outermost first.
The code fits the revisiting problem: unnesting innermost first would need a rule to push a domain into a delim join that is already built, and the flattener has none.
That is our inference.

## Why an engine would keep a domain's columns

The 2025 paper's figure for the second pass keeps the inner domain as `Π_T2.b(…)` and joins the outer domain in above it (§2.3).
The 2015 projection rule would widen it to `Π_{T1.a, T2.b}`, which gives no cross product; that is what `cod`'s copied variant does, and why the problem didn't show at first.
The paper doesn't say why its engine keeps the columns.

Our hypothesis is that the engine materialises each domain as soon as its dependent join is unnested.
Several reasonable choices lead there.
Each is our inference, not checked in Umbra or HyPer:

- The 2015 paper recommends computing $D$ once and, where possible, reading it from the join's hash table (§3.2, quoted above).
  That turns $D$ from an expression into an object tied to a physical join and its materialised input.
  The paper's case is conditional: it needs the join to build on the outer side, while a left outer join naturally probes with it, as DuckDB's two delim joins show.
- Translating SQL recursively finishes the innermost subquery first, so bottom-up is the natural order for a translator.
- Plan nodes that store resolved column references make adding a column to a finished, shared node an awkward rewrite, so crossing it with $D$ is the easy, correct option.
- If plan nodes can't be shared, as in DuckDB (see "What cod implements"), the only way for several places to read one $D$ during a bottom-up rewrite is a reference to a materialised producer with a fixed schema.
  That is early materialisation.
  We don't know how Umbra represents its plans.

Each choice is reasonable on its own, and together they give the cross product.
DuckDB shares $D$ too, but materialises it only once unnesting is complete, and unnests outermost first.

A possible takeaway for the book: the algebra proves that the rewrites give the right result, but it says nothing about whether the representation of $D$ and the order of the passes keep them cheap.
The problem sits in the interaction between the 2015 rules and sensible implementation choices.
It surfaced with a new workload: SQL generated from user-defined functions, nested six deep in `crash.sql`, which hand-written benchmark queries rarely reach.
The fix came from the author of the original algorithm.
The 2025 paper credits Sam Arch with reporting the problem ([Fr24]: Franz, Arch, Hirn, Grust, Mowry, Pavlo).
He is probably the Sam Arch who co-wrote DuckDB's nested LATERAL PR (`SamArch27`), but we haven't confirmed that.

## What cod implements

We built this on 21 December 2026. It is on `main`; this section describes `cod` at commit `175c388`.

- `domain(Π_set)` marks a set projection as a domain.
  The rules that need $D$ in two places give both places the same node, and the rewrites rewrite it once for all of them.
  Each place still evaluates it.
- `materialise(plan)` is an explicit pass that replaces each domain node by one `Materialised` node.
  `Materialised` is a materialised common table expression: it computes its input once per binding of its free variables.
  The pass models DuckDB's `DelimJoinCTERewriter`.
- `decorrelate_with(rel, Order, Materialise, Substitute)` chooses the order, when domains are materialised, and whether to substitute:
  - `Order::BottomUp` or `Order::TopDown`; top-down relies on Lemma 4.18 in `push_down`.
  - `Materialise::Afterwards`: domains stay `Domain` nodes until the caller runs `materialise`, and a later pass widens a domain like any set projection.
  - `Materialise::Immediately`: each domain is materialised as soon as it is built, and a later pass keeps a materialised domain's columns and crosses it with the outer $D$.
    This models the hypothesis above, and we keep it as an instrument to compare implementation choices.
  - `Substitute::Always`: where $D$ reaches a subtree $T$ that doesn't read it, and the equalities collected on the way down give every column of $D$ an equal column of $T$, build maps instead of $D \times T$.
    The equalities come from the `col = col` conjuncts of selections, inner joins and inner dependent joins, with chains followed.
    Equalities from above go into the left side of every kind of join, regular or dependent, except a single join, and into the right side of an inner join only.
    They pass maps, and they pass projections and group bys except those that name an attribute the projection or group by drops.
    They stop at renames, set operations, domains and materialised nodes.
- `decorrelate_with`, `unnest_dependent_join` and `push_down` reject a query in which a node in a dependent join's right side produces an attribute that the join's left side produces too.
  The rewrites look attributes up by name, and such a node gives one name two meanings.
  The papers avoid this by giving every relation its own name; `cod` checks only the right sides of dependent joins, so the inputs of a set operation may still share names.
    `cod` substitutes wherever it can, with no cost decision.
- `decorrelate(rel)` means bottom-up, materialised afterwards, without substitution.
- The test helper `cost` adds up the rows every node produces, counting a materialised node once and a domain node's own rows not at all.

Rows, measured with `cod`'s `cost` on the test queries `paper_2025_example` (§2.3) and `two_levels_query` (Nesting deeper), at commit `175c388`:

| Query | Order | Copies | Materialised afterwards | Materialised immediately |
|---|---|---|---|---|
| §2.3 | bottom-up | 2,502 | 2,166 | 9,132 |
| | top-down | 2,502 | 2,166 | 2,166 |
| Nesting deeper | bottom-up | 166 | 127 | 255 |
| | top-down | 196 | 149 | 149 |
| §2.3, substitution | bottom-up | 828 | 870 | 1,590 |
| | top-down | 828 | 870 | 870 |
| Nesting deeper, substitution | bottom-up | 119 | 127 | 183 |
| | top-down | 118 | 101 | 101 |

The copies and "materialised afterwards" match the spike's "copied" and "shared, widened" columns.
Bottom-up materialised immediately is 18 rows below the spike's fixed-column figure on §2.3, and 4 below on Nesting deeper.
`cod` projects $D \bowtie_{dep} T$ to the domain's columns directly, where the spike projected the widened domain once more.
Top-down gives the same plan with either choice, once it is materialised.
Bottom-up materialised afterwards is cheaper than top-down on Nesting deeper without substitution, 127 rows against 149.
With substitution, top-down needs 101, the same as the spike, and produces the paper's final plan on §2.3: `χ[t1.a: t3.a]` and `χ[t2.b: t3.b]` over `scan t3`.

A domain in `cod` has no id of its own: its identity is its node.
DuckDB needs a name, a table index, because its plan is a tree in which every operator owns its children (`unique_ptr<LogicalOperator>`), so two parents can't hold one subtree.
Copying the domain's expression instead would copy the work as well.
So the delim join owns the definition, and every `DelimGet` is a leaf that refers to it by table index, like any other column binding.
`cod`'s plans are `Rc` trees, which share subtrees with reference counting, so a second name would only repeat what the pointer already says.

Every plan computes the left input of a dependent join twice: once as the join's left side, and once to compute $D$, even when $D$ is materialised.
That is intrinsic to the algorithm, and `cod` shows it as it is.
Avoiding the second pass is an implementation technique: DuckDB's delim join buffers the outer input once and derives both $D$ and the join's input from it, and the 2015 paper suggests reading $D$ from the join's hash table.
`cod` doesn't model these techniques.

In `cod`, widening costs nothing extra, because every rewrite builds new nodes anyway.
The revisiting cost of widening in an engine, described above, therefore doesn't show in `cod`'s numbers, and the book has to explain it.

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

### Equalities above a group by

Lemma 4.2 of the 2024 report proves substitution only for a filter directly above the cross product.
`cod`, the spike and the 2025 paper's pseudocode (`unnest(groupby, …)` recurses with the same `cclasses`) also use equalities from filters higher up, across group bys.
Below is our own proof that this is correct.
It isn't in either paper, and nobody else has checked it.
The test `substitution_through_a_group_by` checks it on the example tables.
`substitution_lemma_on_every_small_table` checks the claim below for every $R$ of at most three rows and every $D$ over the values 1, 2 and NULL.
`decorrelation_on_every_small_table` runs every variant of `decorrelate_with` on two queries that substitute, for every small `students` and `exams`.
That is evidence, not a proof: a machine-checked proof, for example in Lean, is a possible later step.

**Setting.**
$D$ is duplicate free with $A(D) = \{d\}$.
$R$ has an attribute $c$, and $d \notin A(R)$.
$S$ is a chain of row-wise operators that keep $d$ and $c$ and don't define them: selections, maps, bag projections, and inner joins with expressions that don't read $d$.
$\Gamma = \Gamma_{G; f}$ groups by $G \ni d, c$, which the push-down rules guarantee for $d$; for $c$, see the condition below.
$p$ is the conjunction of the predicates above $\Gamma$, and it implies $d = c$: every tuple for which $p$ is true has $d = c$, with neither NULL.
Compare
$$T_1 = \sigma_p(\Gamma(S(D \times R))) \qquad T_2 = \sigma_p(\Gamma(S(\chi_{d:c}(R))))$$

**Claim.** $T_2 = T_1 \uplus E$, where every tuple of $E$ has a value of $d$ that isn't in $D$.
The join on $D$ further up removes $E$ (2024, Theorem 4.1).

**Condition.** $c \in G$.
It holds whenever $p$ mentions $c$, because a predicate above $\Gamma$ can only read $\Gamma$'s output, which is $G$ and the aggregates.
If $p$ reaches $c$ only through a chain, such as $d = m \land m = c$, then $c$ is still read above $\Gamma$, so the same holds.
An aggregate output can be a link in such a chain, but never the $c$ that substitution uses, because it isn't an attribute of $R$.
This assumes that $p$'s $c$ is the attribute of $R$.
A predicate above $\Gamma$ can also read an attribute bound further out that has the same name as an attribute of $R$ that $\Gamma$ drops.
`cod` drops such equalities where they pass a projection or a group by, and rejects such a query before unnesting.

**Step 1: the filter $d = c$ can move below $\Gamma$.**
Because $p$ implies $d = c$, $\sigma_p = \sigma_p \circ \sigma_{d = c}$.
$\Gamma$ outputs one tuple $k \circ f(U_k)$ for each key $k \in \Pi_G(U)$, where $U_k$ is the bag of input tuples $u$ with $u|_G = k$.
The predicate $d = c$ reads only attributes of $G$, so it has the same value, true, false or unknown, for $k$ and for every tuple of $U_k$.
Filtering the input first removes exactly the groups whose key fails it, and leaves $U_k$ unchanged for the others.
$G$ isn't empty, so neither side produces a row for an empty input.
Therefore $\sigma_{d=c}(\Gamma(U)) = \Gamma(\sigma_{d=c}(U))$.

**Step 2: it can move below $S$.**
Each operator of $S$ maps each input tuple to output tuples on its own, keeps $d$ and $c$, and doesn't change them.
A tuple passes $d = c$ before the operator exactly when the tuples it produces pass it after.
Therefore $\sigma_{d=c}(S(U)) = S(\sigma_{d=c}(U))$, and
$$T_i = \sigma_p(\Gamma(S(\sigma_{d=c}(V_i)))) \qquad V_1 = D \times R, \quad V_2 = \chi_{d:c}(R)$$

**Step 3: Lemma 4.2, with the extra tuples named.**
For every tuple $x$, with $\mathbb{1}$ being 0 when $x.d$ or $x.c$ is NULL, as SQL's $=$ is:
$$m_{\sigma_{d=c}(D \times R)}(x) = m_D(x.d) \cdot m_R(x|_{A(R)}) \cdot \mathbb{1}_{x.d = x.c} \qquad m_{\sigma_{d=c}(\chi_{d:c}(R))}(x) = m_R(x|_{A(R)}) \cdot \mathbb{1}_{x.d = x.c}$$
The second is the computation in the proof of Lemma 4.2.
When $x.d \in D$, $m_D(x.d) = 1$ and the two are equal.
When $x.d \notin D$, the first is 0.
Therefore $\sigma_{d=c}(V_2) = \sigma_{d=c}(V_1) \uplus E_0$, where every tuple of $E_0$ has $d \notin D$, and every tuple of $\sigma_{d=c}(V_1)$ has $d \in D$.

**Step 4: the split survives $S$, $\Gamma$ and $\sigma_p$.**
$S$ works tuple by tuple, so $S(A \uplus E_0) = S(A) \uplus S(E_0)$, and $S$ keeps $d$.
$d \in G$, so every group of $\Gamma(S(A \uplus E_0))$ has its rows either all from $S(A)$, with $d \in D$, or all from $S(E_0)$, with $d \notin D$.
No group mixes the two, so $\Gamma(S(A \uplus E_0)) = \Gamma(S(A)) \uplus \Gamma(S(E_0))$.
$\sigma_p$ also works tuple by tuple.
With step 2, $T_2 = T_1 \uplus E$, where $E = \sigma_p(\Gamma(S(E_0)))$ has only tuples with $d \notin D$. $\square$

**What it doesn't cover.**
Several attributes of $D$: the steps work attribute by attribute, with $p$ implying each $d_i = c_i$, but we haven't written that out.
Operators between $\Gamma$ and the join on $D$ further up: the push-down rules keep $d$ in every one of them, so the same argument as step 4 applies, which is what Theorem 4.1 relies on as well.
Other join kinds between the filter and $R$, with $R$ in their left side: `cod` passes equalities into the left side of every kind of join except a single join.
Semi, anti, left outer and mark joins treat each left tuple on its own and keep $d$ and $c$, so we expect steps 2 and 4 to carry over, but we haven't written that out.
A single join is a real exception, because a tuple of $E_0$ can have two matches where no tuple of the plain version has, and then the whole query fails.
`cod` got this wrong until commit `175c388`; the test `substitution_skips_the_left_side_of_a_single_join` checks it.
A static $\Gamma_\emptyset$: after the push-down rules it groups by $A(D)$ only, so no predicate above it can read an attribute of $R$.

## Consequences for cod and the book

Decided, and implemented on 21 December 2026 (see "What cod implements"):

- A domain's identity is separate from its materialisation: `Domain` nodes, whose identity is the node, and an explicit `materialise` pass.
- Copies stay as a measured contrast that shows what not materialising costs.
- `decorrelate_with` takes the order and the time of materialisation as explicit parameters, `Order` and `Materialise`, not booleans.
- `Materialise::Immediately` stays as an instrument that reproduces the 2025 paper's §2.3 shape.
- Substitution through equivalence classes, with an explicit policy, `Substitute::Never` or `Substitute::Always`, since `cod` has no cost model.
- The cost count counts a materialised node once; otherwise copying and materialising look equally expensive.
- "General unnesting" and "Nesting deeper" print the plans with `domain#1` nodes, as `decorrelate` does, and "General unnesting" says that `materialise` computes $D$ once (commit `2f187f0`).

Proposed, not yet decided:

- The chapter shows plans for one query: copies, bottom-up materialised immediately, and top-down.
  The copies need a query where they add up, with deeper nesting or a more expensive left input than the spike's.

## Open questions

- Is materialising each domain as soon as it is built why Umbra keeps the inner domain's columns?
  It is our hypothesis; only the paper's author or Umbra's code could confirm it.
- Why did DuckDB choose to unnest outermost first in 2019?
  The commit doesn't say; Mark Raasveldt wrote it.
- Which equalities from join predicates may substitution use?
  `cod` drops the equalities of outer, semi, anti, single and mark join predicates; using them needs the join kind taken into account (2025, §3.3, `rewriteColumnsForJoin`).

Answered by DuckDB's source (21 December 2026; see "How DuckDB does it"):

- How DuckDB represents $D$: as a delim join with `DelimGet` readers during unnesting, rewritten into a materialised CTE afterwards from version 2.0 on.
- Whether a later pass can change a shared domain's columns: DuckDB never pushes a domain into a finished one, and widens a user's CTE that reads the domain.
- Whether 2.0 changed the order: no, DuckDB has unnested outermost first since 2019.

Answered by `cod`'s tests (21 December 2026):

- Substitution may use equalities from above a group by: see "Equalities above a group by" for the proof, and `substitution_through_a_group_by` for the test.
- Substitution gives correct results on every whole-query test (Q1, Q2, the count bug, two levels of nesting, single and mark joins, set operations, renames), in both orders, with domains materialised immediately and afterwards.
  Two cases outside those tests were wrong: equalities on an attribute that a projection or group by hides, fixed in `29fe097`, and a subquery with $R$ in the left side of a single join, fixed in `175c388` (see "Equalities above a group by").

Answered by the substitution spike:

- Substitution makes top-down cheaper than bottom-up on the book's query (101 rows against 127).
- Top-down simple unnesting doesn't need to lift filters past a dependent join for that query: the filter is more useful where it is, as an equality for substitution.
- Out of scope unless decided otherwise: the 2025 paper's §4 constructs (correlated full outer join conditions, `WITH RECURSIVE`, CTEs shared within a query, `ORDER BY … LIMIT` and window functions), since `cod` has none of these operators.

## Sources and evidence

- Neumann, *Improving Unnesting of Complex Queries*, BTW 2025 (`sources/neumann-2025-improving-unnesting-of-complex-queries.pdf`): the problem in §2.3, the algorithm in §3, the evaluation on Umbra only in §5.
- Neumann, *A Formalization of Top-Down Unnesting*, 2024 (`sources/neumann-2024-formalization-of-top-down-unnesting.pdf`): Theorem 4.1 (a domain may be a superset), Lemma 4.2 (substitution), Lemma 4.3 (projection), Lemma 4.18 (nested dependent joins), §5 (the algorithm as push-down rules).
- Neumann and Kemper, *Unnesting Arbitrary Queries*, BTW 2015 (`sources/neumann-kemper-2015-unnesting-arbitrary-queries.pdf`): the projection rule and the passage on reading $D$ from the join's hash table, both in §3.2.
- The spikes are in the session scratchpad, which may be cleared: `/private/tmp/claude-501/-Users-pepijn-RustroverProjects-algebra/91dc4d4f-32d7-4884-b645-af1ebc6e0a29/scratchpad/spike/src/main.rs` (with substitution), and `main_sharing.rs.bak` in the same directory (the sharing spike before substitution).
  The fixed-column rule there is valid only because every shared node is a domain.
  The numbers in these notes up to "Top-down unnesting with a shared D", and in the substitution sections, come from that code.
  The numbers in "What cod implements" come from `cod` at commit `175c388`.
  The inferences about Umbra, DuckDB and DataFusion are marked where they appear.
- DuckDB's source on GitHub, read 21 December 2026: `main` at commit `7a68f04`, and the tags v2.0.1, v1.5.6 and v0.2.0.
  The files: `src/planner/subquery/flatten_dependent_join.cpp`, `src/planner/subquery/delim_join_cte_rewriter.cpp`, `src/planner/binder/query_node/plan_subquery.cpp`, `src/include/duckdb/planner/subquery/recursive_dependent_join_planner.hpp`, `src/execution/operator/join/physical_left_delim_join.cpp`, `src/execution/operator/join/physical_right_delim_join.cpp`, `src/execution/physical_plan/plan_delim_join.cpp` and `src/common/settings.json`.
  The history: commits `3a63f29` (January 2019, the delim join) and `9a1f79b` (February 2019, nested subqueries), and PR #7528 (May 2023, nested LATERAL joins).

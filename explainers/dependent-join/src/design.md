# Decorrelating subqueries with a private dependent join node

Status: draft for discussion, 26 December 2026. Updated with what the implementation in [#28761](https://github.com/apache/datafusion/pull/28761) showed.
Part of [apache/datafusion#5492](https://github.com/apache/datafusion/issues/5492), as input to the design write-up in [#28666](https://github.com/apache/datafusion/issues/28666).

This document proposes how DataFusion could represent the dependent join while it decorrelates subqueries.
The proposal is a logical plan node that exists only inside one optimizer rule.
The rule creates the nodes when it starts, removes all of them before it returns, and never hands one to another rule.
DataFusion's public API doesn't change for the node itself.

The document assumes you know DataFusion's logical plans and SQL subqueries.
It doesn't assume you have read the papers it draws on.
It introduces their terms where it first needs them.

The [roadmap](roadmap.md) lists what the rule would still need to cover what [#28313](https://github.com/apache/datafusion/issues/28313) covers.

## Subqueries in DataFusion today

DataFusion's SQL planner keeps a subquery inside the expression that uses it.
`Expr::Exists`, `Expr::InSubquery`, `Expr::ScalarSubquery` and `Expr::SetComparison` each hold the subquery's logical plan.
A subquery that reads a column of the outer query is _correlated_.
Inside the subquery's plan, such a column appears as `Expr::OuterReferenceColumn`.
The `Subquery` node also lists these columns in `outer_ref_columns`.

A correlated `LATERAL` join is represented differently.
It's an ordinary `Join` whose right input is a `LogicalPlan::Subquery` with outer references.
The rule `DecorrelateLateralJoin` looks for that shape.

Three optimizer rules turn subqueries into joins: `DecorrelatePredicateSubquery`, `ScalarSubqueryToJoin` and `DecorrelateLateralJoin`.
All three use `PullUpCorrelatedExpr` in `optimizer/src/decorrelate.rs`.
That helper moves the correlated filters of the subquery up through the subquery's plan, until they can become the condition of a join with the outer query.
Each operator a filter passes needs its own check that the move keeps the result correct.
When the move isn't safe, for example through a `Limit`, a `Union` or some aggregates, the helper gives up and the subquery stays in the expression.
A query whose correlated `EXISTS` or `IN` stays there fails at physical planning, with "Physical plan does not support logical expression".

Pulling filters up fails in two ways.
A missing check makes a query fail with "not supported".
An incorrect check returns incorrect rows.
In October 2026, jayzhan211 counted 36 open decorrelation issues in [#5492](https://github.com/apache/datafusion/issues/5492), 17 of which return incorrect rows.
Since then, alamb has asked for no new shape-by-shape fixes, and for incorrect results to become errors.
A query that returns correct rows in a release must keep working.

The code details in this section were read from the `datafusion-optimizer` and `datafusion-expr` 56.0.0 crates.

## Dependent joins

Thomas Neumann and Alfons Kemper's paper "Unnesting Arbitrary Queries" (BTW 2015) decorrelates without moving filters up.
Its approach rests on one operator, the _dependent join_.

A dependent join $L \bowtie^{dep} R$ evaluates its right input $R$ once for every row of its left input $L$.
$R$ may read the columns of the current row of $L$.
A correlated subquery is a dependent join: the outer query is $L$, and the subquery is $R$.
The columns of $L$ that $R$ reads are $R$'s _free variables_, the papers' $F(R)$.

A dependent join is expensive to evaluate as defined, because it runs $R$ once per row of $L$.
Decorrelation is the work of rewriting a plan until it contains no dependent joins.
When $R$ no longer reads any column of $L$, the dependent join is an ordinary join (Neumann 2025, §2.1).

## Join kinds

A subquery is used in different ways, and each use needs a different join.
Neumann, Leis and Kemper describe the set HyPer uses in "The Complete Story of Joins (in HyPer)" (BTW 2017, §3).

- `EXISTS` in a `WHERE` conjunct needs a _semi join_: keep each row of $L$ that has at least one match in $R$.
- `NOT EXISTS` in a `WHERE` conjunct needs an _anti join_: keep each row of $L$ that has no match.
- `EXISTS` elsewhere, such as under `OR` or in a projection, needs a _mark join_. A mark join keeps every row of $L$ and adds a column, the mark, which says whether the row has a match. For `IN` and quantified comparisons the mark can be NULL, because the comparison can be unknown (§3.3).
- A scalar subquery needs a _single join_: keep every row of $L$ and add the one value $R$ returns for it. If $R$ returns more than one row, the single join raises an error (§3.2).
- `LATERAL` needs an inner or left join.

In HyPer's translation of SQL, each subquery becomes a dependent join of one of these kinds (§3.4).
The expression that used the subquery reads the mark or the value column instead.
After that step no subquery is left inside an expression.

DataFusion has semi, anti and mark joins (`LeftSemi`, `LeftAnti`, `LeftMark`).
It has no single join.
[#28577](https://github.com/apache/datafusion/pull/28577) proposes adding `LeftSingle` and `RightSingle`.

## The binding domain D

Neumann and Kemper's paper removes a dependent join in two steps (§3.2).
The first step computes the _binding domain_

$$D := \Pi^{set}_{F(R) \cap A(L)}(L)$$

that is, the distinct values of the columns of $L$ that $R$ reads.
It then evaluates $R$ once per row of $D$ instead of once per row of $L$.
A join on those columns matches the results back to the rows of $L$:

$$L \bowtie^{dep} R \equiv L \bowtie_{L =_{A(D)} D} (D \bowtie^{dep} R)$$

The equivalence holds because the result of $R$ for a row of $L$ depends only on the columns of $L$ that $R$ reads.
Two rows of $L$ with the same values in those columns get the same result.

The second step pushes $D \bowtie^{dep} \cdot$ down into $R$, one operator at a time.
For a filter, the dependent join moves below it.
For an aggregate, the aggregate groups by the columns of $D$ as well.
A `LIMIT` becomes a `ROW_NUMBER()` filter partitioned by the columns of $D$ (Neumann 2025, §4.4).
When the push-down reaches a part of $R$ that reads no column of $L$, the dependent join over that part becomes a cross join with $D$.

Thomas Neumann's 2025 paper, "Improving Unnesting of Complex Queries", processes the dependent joins of a query from the top down (§3.2).
It removes nested dependent joins while it removes the outer one.
It never pushes two different binding domains across each other.
Its first step is a generalisation of the 2015 paper's predicate pull-up: a filter that compares a column of $R$ with a column of $L$ moves into the join condition when the path to the join allows it (Fig. 3).
That pull-up is close to what `PullUpCorrelatedExpr` does today.

## Earlier and current work

Four implementations exist or have been attempted.
Each represents the dependent join differently.

| Work                                                                                                                                                                                                                  | Status                                           | Dependent join                                                                              | Binding relation D                                                                      |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------ | ------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------- |
| [#16016](https://github.com/apache/datafusion/pull/16016), [#19577](https://github.com/apache/datafusion/pull/19577), [#21555](https://github.com/apache/datafusion/pull/21555) (duongcongtoai, irenjj; 2025 to 2026) | Closed as stale; [#21555](https://github.com/apache/datafusion/issues/21555) had no review            | Public `LogicalPlan::DependentJoin` variant, with arms in Proto, Substrait and the unparser | Planned as DuckDB-style delim scans                                                     |
| jayzhan211's prototype ([branch](https://github.com/jayzhan211/datafusion/tree/poc/general-decorrelation), October 2026)                                                                                              | Not submitted; branch unchanged since 25 October | No node: the state of the recursive rewriter                                                | The outer plan, evaluated a second time; the rule refuses non-deterministic outer plans |
| [#28313](https://github.com/apache/datafusion/pull/28313) (corasaurus-hex, December 2026)                                                                                                                             | Open draft, opt-in analyzer pass                 | No node: a side index (`BindingIndex`) built from the plan                                  | Two `MaterializedCte`s: one for the outer input, one for D                              |
| DuckDB 1.5.5                                                                                                                                                                                                          | Released                                         | `LogicalDependentJoin`, which exists only between the binder and the end of planning        | `DELIM_JOIN` with `DelimGet` leaves                                                     |

jayzhan211's prototype suggests that the top-down approach fits DataFusion.
jayzhan211 reported that on 15,000 random correlated queries it returned 14,959 correct results, against 4,660 on `main`.

[#28313](https://github.com/apache/datafusion/issues/28313) aims to cover many more shapes, including `ROLLUP`, recursive CTEs and lateral ASOF joins.
It also shows what it costs to recover the dependency from a plan that doesn't contain it.
The pass is about 9,300 lines.
DuckDB's subquery planning, flattening and `Deliminator` together are about 2,400 lines.
The two don't cover the same cases, so the comparison is rough.
Some of [#28313](https://github.com/apache/datafusion/issues/28313)'s handling also continues past the analyzer: a `ScalarCapture` extension node and a `__datafusion_dependent_scalar` function reach the physical planner, which has a `ScalarCaptureExec` for them.

None of the earlier attempts was rejected for its design.
[#21555](https://github.com/apache/datafusion/issues/21555) had one comment, asking two maintainers to review it, and was closed as stale.
alamb asked for a clear explanation of the algorithm before reviewing such work.

## The proposed rule and node

The proposal adds one optimizer rule and one private logical node.
The rule translates every correlated subquery it supports into a `DependentJoin` node, removes all `DependentJoin` nodes, and returns the result.
If any node remains, the rule returns its input plan unchanged.

The node is a `LogicalPlan::Extension` whose type implements `UserDefinedLogicalNodeCore`.
The type is private to the optimizer crate.
No other crate can construct it.
No other rule or serializer sees it, because the rule never returns a plan that contains one.

This section describes what the rule does and why.
How the code does it is described in the module docs of [`from_subqueries.rs`](https://github.com/pepijnve/datafusion/blob/dependent-join/datafusion/optimizer/src/dependent_join/from_subqueries.rs) (creating the nodes) and [`to_joins.rs`](https://github.com/pepijnve/datafusion/blob/dependent-join/datafusion/optimizer/src/dependent_join/to_joins.rs) (removing them), in `datafusion/optimizer/src/dependent_join/` of [#28761](https://github.com/apache/datafusion/pull/28761).

### Fields of the node

| Field       | Meaning                                                                                                                                      |
| ----------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| `left`      | $L$, the plan that provides the outer rows                                                                                                   |
| `right`     | $R$, the plan that reads columns of $L$                                                                                                      |
| `kind`      | inner, left, semi, anti, mark or single                                                                                                      |
| `bindings`  | the columns of $L$ that $R$ reads, as the outer references in $R$ name them                                                                  |
| `condition` | the join condition: `probe = value` for `IN`, the `ON` condition for `LATERAL`; it reads the columns of $L$ as outer references, as $R$ does |
| `guard`     | optional; a predicate on $L$ that says for which rows $R$ must be evaluated (see "Subqueries in conditional branches")                       |
| `schema`    | the output schema: $L$'s columns, plus $R$'s for inner and left, plus the mark or value column for mark and single                           |

`expressions()` returns the bindings, the condition and the guard.
Generic utilities that collect the columns a node reads then see the columns the right side depends on, without the special case that `push_down_filter.rs` needs today for `outer_ref_columns`.

### Creating the nodes

The rule first walks the plan, innermost subqueries first, and replaces each supported subquery expression with a reference to a new column.
It puts a `DependentJoin` below the operator that used the expression:

```text
Filter: EXISTS (<subquery>) OR t.flag
  Scan: t
```

becomes

```text
Filter: __dj_mark_1 OR t.flag
  DependentJoin: kind=mark, bindings=[t.k]
    Scan: t
    <subquery plan>
```

The rule creates dependent joins for subqueries in filters, projections and the arguments, `FILTER` and `ORDER BY` of aggregate functions, and for correlated `LATERAL` joins, which become dependent joins of kind inner or left.
A small analyzer rule, active only when the option is on, moves subqueries out of `ORDER BY` into a projection, because the analyzer rejects them before any optimizer rule runs.
Subqueries in `Join` conditions are not supported yet, and uncorrelated scalar subqueries are left to the physical planner, as on `main`.

When the rule replaces the subqueries of a `Filter`, the conjuncts without subqueries go below the dependent joins, as a filter of their left input.
The rule runs before `push_down_filter`, and a comma-separated `FROM` is a cross join below the filter until `push_down_filter` turns it into joins; with the conjuncts above, $L$ would be the bare cross join, and materializing it would keep the join condition out.

### Removing the nodes

The rule then removes the nodes from the top down, following Neumann 2025, §3.2.
For each node, it first tries the predicate pull-up.
If every expression of `right` that reads a binding is a conjunct of a filter or of an inner join's condition, and the path from it to the top of `right` passes only through filters, projections, aliases and inner joins, the rule moves those conjuncts into the join condition, and the node becomes an ordinary `Join`.
An inner join returns the same rows when a conjunct of its condition, or of a filter of one of its inputs, is evaluated above it instead, so the pull-up passes inner joins too.
Without that, a subquery such as `EXISTS (SELECT 1 FROM t1 JOIN t2 ON t1.id = t2.id AND t1.name = t0.name)` went through $D$, with a second scan of $L$, an aggregate and an extra semi join, where `main` builds one semi join.
If anything else reads a binding, the rule takes the path through $D$ with the original `right`; it doesn't keep a partial pull-up.
With `exclusive`, this gives TPC-H Q4, Q21 and Q22 the same plans as `main`, apart from the alias names.

Otherwise the rule builds $D$, replaces the node with a join of $L$ and $D \bowtie^{dep} R$, and pushes $D \bowtie^{dep} \cdot$ down `right` with one local rewrite per operator kind:

```text
DependentJoin(D, Filter(p, R))       =>  Filter(p', DependentJoin(D, R))
DependentJoin(D, Projection(e, R))   =>  Projection(e' + A(D), DependentJoin(D, R))
DependentJoin(D, Union(R1, R2))      =>  Union(DependentJoin(D, R1), DependentJoin(D, R2))
DependentJoin(D, Aggregate(g, a, R)) =>  Aggregate(g + A(D), a, DependentJoin(D, R)), plus the empty-group fix
DependentJoin(D, Limit(n, R))        =>  Filter(rn <= n, Window(row_number() partitioned by A(D), DependentJoin(D, R)))
DependentJoin(D, Sort(o, R))         =>  Sort(o', DependentJoin(D, R))    without a fetch; with one, as a limit
DependentJoin(D, Window(w, R))       =>  Window(w' partitioned by A(D) as well, DependentJoin(D, R))
DependentJoin(D, Join(R1, R2))       =>  Join(DependentJoin(D, R1), R2), or into R2, or into both
DependentJoin(D, R)                  =>  CrossJoin(R, D)    when R reads no binding
```

$p'$ and $e'$ replace each outer reference with the matching column of $D$.
Every rewrite returns the columns of $R$ followed by the columns of $D$, which keeps the inputs of a `Union` alike.
Aliases, grouping sets and the dependent joins of nested subqueries have rewrites too.
In this implementation, the filter, projection, union and cross join cases are 6 to 14 lines each.

The empty-group fix handles an aggregate without `GROUP BY`, which returns one row on empty input: grouped by the columns of $D$, it returns no row for a binding without input rows.
Without the fix, `SELECT (SELECT count(*) FROM e WHERE e.k = t.k) FROM t` returns NULL instead of 0 for a row of `t` with no match: the count bug.
The same fix covers the empty grouping sets of `ROLLUP`, `CUBE` and `GROUPING SETS`, most of which `main` declines on purpose ([#25519](https://github.com/apache/datafusion/issues/25519)), because its pull-up would put the correlated column in every set and lose the empty set's row.
The limit rewrite looks up `row_number` in the session's function registry, as `ReplaceFilterTop1` does for `first_value`, because the optimizer crate doesn't depend on the crate that defines it.

The rule declines the query when the push-down reaches an operator that reads a binding and has no rewrite, when `right` contains a correlated subquery expression that the rule didn't replace (one in a position it doesn't support, such as a join condition), or when an outer reference is a column of no enclosing query (see "Placement and fallback").

### Sharing L and D

The rule reads $L$ twice: once to build $D$, and once for the final join.
$D$ is read wherever the push-down ends, which can be several places, such as both inputs of a `Union`.

The rule materializes $D$ once, with the `MaterializedCte` node that `main` already has for `WITH ... AS MATERIALIZED`.
The final join compares NULL as equal to NULL, because a row of $D$ stands for one combination of binding values, including combinations that contain NULL.

There are two ways to share $L$:

- **Materialize $L$**, also with a `MaterializedCte`. This works for every $L$. $L$ is evaluated once, but buffered in full; `MaterializedCteExec` spills the buffer to disk when the memory pool refuses a reservation. A `MaterializedCteScan` is a leaf, so a filter above the final join can't be pushed into $L$'s body.
- **Evaluate $L$ twice.** This is correct only if $L$ is deterministic: a volatile function, a `LIMIT` without a total order or a window function over an order that isn't total can give different rows each time. The evaluation for $D$ reads only the binding columns, and the final join streams the second evaluation as its probe side, without a buffer. Filters can be pushed into both.

Neither way avoids waiting for one full pass over $L$: $D$ is a `DISTINCT` over all of $L$, so the build side of the final join is complete only after that pass.
Evaluating twice wins when $L$ is cheap to evaluate again, such as a scan with filters and projections; materializing wins when $L$ is expensive, such as a join or an aggregate.
The first version decides by the shape of $L$: it evaluates $L$ twice when $L$ consists only of scans, filters, projections and aliases, with no volatile expression, no subquery expression and no scan with a `fetch`; it materializes any other $L$.

$D$ doesn't have to be exact.
Neumann and Kemper (2015, §3.3) note that a $D$ with more bindings than $L$ has doesn't change the result, because the final join drops the results for bindings that no row of $L$ has.
$D$ could therefore come from a cheaper plan whose binding values contain those of $L$, such as $L$ without some of its joins.
That is safe only if $R$ can't raise an error: otherwise $R$ can fail for a binding that the original query never evaluates, the same problem that the `guard` field solves for conditional branches.

[#28313](https://github.com/apache/datafusion/issues/28313) materializes both $L$ and $D$.

The 2025 paper removes a nested dependent join while it pushes the outer one down (§3.2).
The rule does the same: when the push-down reaches the dependent join of a nested subquery, it pushes $D$ into that join's left input and removes the nested join right away, so two binding domains are never pushed across each other.

### Binding names

When the rule builds $D$, it gives each binding a column with a fresh name, such as `__dj_binding_2`, which no column of $R$ has.
The push-down replaces the outer references to a binding with that column as it moves past each operator.
The parts of $R$ that the push-down hasn't reached keep their outer references.
Replacing every outer reference when the node is created would leave those parts reading a column that their input doesn't have, so a `Projection` among them couldn't compute its schema.

The rule takes its names from a generator of its own, not from the optimizer's shared `AliasGenerator`.
It takes names before it knows whether it will decline.
Names taken from the shared generator would change the aliases that the existing rules give when they succeed in a later optimizer pass, and so change plans that `main` already handles.

An outer reference doesn't record which enclosing query it belongs to: `outer_ref(t.a)` in a subquery two levels deep can mean the `t` of either enclosing query.
The rule resolves it as SQL does, to the nearest enclosing query whose input has the column, and declines only when no enclosing query has it.
The resolution depends on the shape of the plan when the rule runs; a rewrite that moves an operator out of its scope can break it, as [#28407](https://github.com/apache/datafusion/issues/28407) shows for `push_down_filter`.
Making the scope explicit in the SQL planner ([#15558](https://github.com/apache/datafusion/issues/15558)) would remove that dependence, but the rule doesn't need it.
The `outer_ref_columns` of a subquery leave out the outer references of subqueries nested inside it, so the rule can't take the bindings from them alone.

### Join kinds and NULL handling

The rule emits the join whose meaning is exactly what the subquery needs, and leaves choosing a cheaper equivalent to other rules and the physical planner.

`EXISTS` and `NOT EXISTS` in a `WHERE` conjunct become semi and anti joins, and an `IN` conjunct becomes a semi join on `probe = value`: `WHERE` drops a NULL result as it drops FALSE.
Elsewhere, `EXISTS` and `IN` become dependent joins of kind mark, whose column the expression reads; `NOT IN` in a `WHERE` conjunct is `NOT mark`.
A mark kind names its column (`__dj_mark_N`), because `LeftMark` names its column `mark`, which two mark joins over the same table would both add.

`IN` keeps the three-valued result: the mark is TRUE if `probe = value` is TRUE for a row of the right input, otherwise NULL if it is NULL for a row, and FALSE otherwise.
That is the contract of a null-aware `LeftMark` join, so the rule removes such a node as one.
`EXISTS` has no condition and becomes a plain `LeftMark`.
In the $D$ path the bindings must compare NULL as equal to NULL, but a null-aware hash join compares its keys after the `IN` value with NULL equal to nothing, so the rule puts the bindings in the join filter as `IS NOT DISTINCT FROM`.
`main` builds the same join for `o.p IN (SELECT i.v FROM i WHERE i.k IS NOT DISTINCT FROM o.k)`.
Where the null-aware join would read the wrong key as the `IN` value (a comparison that repeats a correlation, or a constant probe), the rule handles the case as `DecorrelatePredicateSubquery` does, duplicating its logic for now, and declines if the comparison still can't be the first key.

Choosing a cheaper join is work for other rules, not done in the spike:

- `Filter: NOT mark` over a null-aware mark join is a null-aware anti join, which `main` uses for `NOT IN` in `WHERE`.
- A mark join whose condition can't be NULL needs no null-aware join. The rule makes that choice only where the condition can't be NULL in the scope of an outer row, because there the null-aware join gives wrong results.
- In the $D$ path the bindings are compared in the filter, not as hash keys, so each row of $L$ is compared with every row of $R$ that has the same `IN` value. Hash keys on the bindings need the null-aware join to compare them with NULL equal to NULL.

In the tested case, `> ALL` reaches the optimizer as an `EXISTS` inside an expression, and goes through the mark join.

A scalar subquery needs single-join semantics: a left join that fails when an outer row finds a second match.
The rule emits a single join for every scalar subquery, once DataFusion has one: the `LeftSingle` join type of [#28577](https://github.com/apache/datafusion/issues/28577), or one of the representations in [#24784](https://github.com/apache/datafusion/issues/24784) and [#27228](https://github.com/apache/datafusion/issues/27228), which are still being decided.
The rule doesn't check whether a plain left join would give the same rows.
That depends on whether the right input is unique on the join keys, a property of the plan rather than of decorrelation, so a separate rule should relax a single join to a left join, for every producer of single joins.
Until that relaxation rule exists, single joins make plans worse than `main`'s for aggregated scalar subqueries: a single join doesn't spill, never runs as a sort-merge join, and keeps filters above it.
Scalar subqueries should therefore not move ahead of `ScalarSubqueryToJoin` in the rollout before the relaxation rule exists.

Until a single join exists, the rule accepts only scalar subqueries that return at most one row per binding, and joins them with a left join: those whose right input ends in an aggregate without `GROUP BY` or grouped only by columns that a correlation equality fixes (`WHERE t2.a = t1.a GROUP BY t2.a`, decided by `main`'s `is_partitionable_equality`), or in a limit of one row.
It declines the others.
That check is a temporary limit, not a choice of join type, and goes away with the single join.
A left join with an aggregate that raises an error on a second value, as jayzhan211's prototype does, would avoid the limit without a new join type, but the single join makes it unnecessary.

### Subqueries in conditional branches

SQL evaluates a subquery only where the expression that contains it is evaluated.
A scalar subquery in a `CASE` branch that no row takes must not raise its "more than one row" error.
A subquery that divides by zero for some binding must not raise an error for a row that doesn't evaluate it.

A dependent join placed below the `CASE` evaluates $R$ for every row of $L$.
The `guard` field restricts it.
For `CASE WHEN c THEN (subquery) ... END`, the guard is `c IS TRUE`.
The rule then builds

$$D := \Pi^{set}_{F(R) \cap A(L)}(\sigma_{c}(L))$$

A binding is in $D$ only if at least one row that takes the branch needs it, so $R$ raises an error only when the original query would.
Rows whose guard is false get NULL from the final left join.
The `CASE` never reads that NULL, because those rows don't take the branch.

A volatile guard must be evaluated once, into a column, before $D$ is built.
Otherwise the guard used for $D$ and the guard used in the `CASE` can disagree.
The first version declines a volatile guard.

`CASE` takes the first branch whose condition is true, and a condition that is NULL counts as false.
So the guard of the subquery in the $i$-th `THEN` is "condition $i$ is true and no earlier condition is true", the guard of a subquery in `ELSE` is "no condition is true", and a subquery in the $i$-th `WHEN` gets "no earlier condition is true".
A subquery in a nested `CASE` gets its own guard and the outer one.
The guard is a `CASE` itself, `CASE WHEN c1 THEN false WHEN c2 THEN true ELSE false END`, not a conjunction.
It then evaluates each condition only where the original `CASE` does, so a condition that can fail, such as `10 / a > 6` after `WHEN a = 0`, doesn't fail for the rows that an earlier condition takes.
A conjunction would protect its later conjuncts only as long as they stay together: in the spike, `push_down_filter` copied one conjunct of such a guard through a join key into the right input, without the conjunct before it, and the query failed.
The simplifier lowers a boolean `CASE` to `AND` and `OR` only when its conditions and results are columns and literals, so it keeps a guard that can fail as a `CASE`.
Each subquery gets a dependent join and a $D$ of its own, even when the same subquery appears in two branches, so leaving a binding out of one branch's $D$ doesn't take it away from another branch.
If identical subqueries ever share a dependent join, its guard must be the disjunction of their guards.
The first version handles `CASE` and the `FILTER` of an aggregate function, whose condition is the guard of the subqueries in the function's arguments and `ORDER BY`; `COALESCE`, `NULLIF`, `AND` and `OR` evaluate their arguments conditionally too, and are left for later.

When the predicate pull-up removes the dependent join without $D$, $R$ isn't restricted to the bindings of $L$ at all, so the guard can't restrict it either; it goes into the join condition instead, as its first conjunct.
DataFusion evaluates a conjunct of an `AND` that fails again on only the rows that the conjuncts before it leave undecided (`evaluate_conjunction`, [#25035](https://github.com/apache/datafusion/issues/25035)), so a pulled-up predicate such as `10 / t.a > 1` doesn't fail for the rows the guard excludes.
A join key is evaluated for every row of its input, though, and `ExtractEquijoinPredicate` takes the keys from the equalities of the join filter.
So in the final join, on both paths, each part of the condition and of the pulled-up predicates that reads only columns of $L$, apart from a bare column, becomes `CASE WHEN guard THEN part END`, which is NULL for the rows the guard excludes and still an equality that can be a join key.
That $R$ runs over rows that no binding selects is a property of the pull-up, with or without a guard: `(SELECT max(1 / u.v) FROM u WHERE u.k = t.a)` raises an error after the pull-up when a row of `u` with `v = 0` matches no row of `t`, and the existing rules behave the same way (see open question 7).

### Placement and fallback

The rule runs after `DecorrelatePredicateSubquery`, `ExistenceJoinToAggregate` (off by default), `ScalarSubqueryToJoin` and `DecorrelateLateralJoin`, and after the simplification rules that follow them up to `EliminateOuterJoin`, directly before `PushDownLimit` and `PushDownFilter`.
It runs after `EliminateOuterJoin` so that it sees an outer join that a NULL-rejecting filter makes an inner join as an inner join, which the predicate pull-up goes through (see open question 6).
It runs before `PushDownFilter` so that it decorrelates a subquery before that rule moves the filter that holds it.
In each optimizer pass, it only sees the correlated subqueries those rules leave in the plan.
Plans that the existing rules handle in the first pass don't change, including the alias numbers they give (see "Binding names").
Some subqueries the existing rules decorrelate only in a later pass, after `push_down_filter` has moved a predicate; the new rule takes those in the first pass.
In the spike, `support_join_correlated_columns` in `subquery.slt` is such a case: `DecorrelatePredicateSubquery` handles it in the second pass, and the new rule's plan is the same apart from the alias name.
So alamb's condition for [#5492](https://github.com/apache/datafusion/issues/5492), that no query that returns correct rows today changes, holds by construction only for subqueries the existing rules decorrelate in the first pass. For those decorrelated in a later pass, the plan can change, and tests have to show that the plan is no worse.

A config option enables the rule. It's off by default.
A second value of the option disables the three existing rules, so that tests can run every subquery through the new rule and compare.
Once the new rule handles a subquery kind as well as the old rule does, that kind can move ahead of the old rules, following the rollout jayzhan211 described in [#5492](https://github.com/apache/datafusion/issues/5492).

When the rule declines a query, it logs at debug level which subquery and which operator stopped it.
A test can then check which queries the new rule handled.

When every decorrelation rule declines a subquery in the first optimizer pass, `push_down_filter` can move the filter that holds the subquery below a `SubqueryAlias` or below a `Projection` that renames columns.
The outer references in the subquery then name columns that the filter's input doesn't have.
A rule that decorrelates the subquery in a later pass reads those references, and planning fails with "No field named".
[#28407](https://github.com/apache/datafusion/issues/28407) describes the `SubqueryAlias` case; the `Projection` case fails the same way on `main`.
The new rule declines when an outer reference resolves to no enclosing query, so such a query fails as it does today.
The problem doesn't arise when a rule decorrelates the subquery in the first pass, which is what general decorrelation aims for.
The spike doesn't fix `push_down_filter`.

## Public API

The node is private, so nothing changes in `LogicalPlan`, `Expr`, Proto, Substrait or the unparser.
The config option is new, and it's off by default.
If the single join becomes a join type, that's [#28577](https://github.com/apache/datafusion/issues/28577)'s change, not this proposal's.

## Alternatives

**A public `LogicalPlan::DependentJoin` variant**, as in [#21555](https://github.com/apache/datafusion/issues/21555).
Every exhaustive `match` on `LogicalPlan`, inside and outside DataFusion, needs a new arm.
Every rule needs a decision about the variant.
The private node gives the decorrelation rule the same structure without that change.
The variant can still come later, once the node's fields have been tested.

**A side index**, as in [#28313](https://github.com/apache/datafusion/issues/28313).
It needs no new node.
The index has to stay consistent with the plan while the plan is rewritten, which [#28313](https://github.com/apache/datafusion/issues/28313) checks with `OutputMap::checked` after rewrites and with internal errors for unprocessed dependencies.
The node keeps that information in the plan itself.

**Recursion state only**, as in jayzhan211's prototype.
It's the smallest change.
It computes $D$ by evaluating the outer plan again.
It has to refuse outer plans that aren't deterministic, and it repeats the outer plan's work.

**A `Join` with outer references on the right**, the shape `LATERAL` uses today.
Every rule that matches `LogicalPlan::Join` also matches it.
Such a rule may treat it as an ordinary join, for example by swapping its inputs.
A private extension node is opaque to other rules.

**Decorrelating in the SQL planner**, as DuckDB does.
Plans from the DataFrame API and Substrait don't go through the SQL planner, so they would keep today's behaviour.

## Open questions

1. **Analyzer or optimizer.** alamb's sketch in [#5492](https://github.com/apache/datafusion/issues/5492) puts the translation in an analyzer pass, and [#28313](https://github.com/apache/datafusion/issues/28313) is an analyzer pass. This proposal uses an optimizer rule, so that it runs after type coercion and the existing rules. The question is whether any optimizer rule that runs earlier makes the translation harder.
2. **Sharing $L$.** When to materialize $L$ and when to evaluate it twice, and whether a shape-based rule is enough or the choice needs statistics, which only physical plans have. `MaterializedCte` spills a large $L$ to disk (`cte_materialized.slt` tests it), but its cost against evaluating $L$ twice is unmeasured. DuckDB's `DELIM_JOIN` computes $D$ while it builds the hash table for $L$. A related question is when $D$ may be a superset of the bindings of $L$.
3. **Single join.** Whether to wait for [#28577](https://github.com/apache/datafusion/issues/28577) or use an aggregate that raises an error.
4. **Promotion.** Whether the node becomes a public variant later. That would be a separate decision. Column identity ([#26842](https://github.com/apache/datafusion/pull/26842)) would make the binding names unnecessary.
5. **One rule or two.** alamb suggested translating subqueries and removing dependent joins in two passes. In this proposal both happen in one rule, so the node never leaves it. Two passes would let the node live in the plan between them, where other rules would see an extension node they can't look into.
6. **Order of the optimizer rules.** The plan that decorrelation produces depends on how far other rules have simplified the subquery when a decorrelation rule first matches it. In the spike, `EXISTS (SELECT 1 FROM oj_a LEFT JOIN (SELECT * FROM oj_b WHERE oj_b.y = oj_outer.k) AS b ON oj_a.id = b.id WHERE b.y > 0)` (`subquery.slt`) shows this. On `main`, `EliminateOuterJoin` turns the left join into an inner join in the first pass, and `DecorrelatePredicateSubquery` builds a semi join in the second. With the new rule placed directly after `DecorrelateLateralJoin`, as first planned, it took the subquery in the first pass while the join was still a left join, and went through $D$. The rows were the same, but the plan did more work. No later rule removes $D$ once the rule has built it, so deciding early locks in the plan; the existing rules decide late by declining and retrying in a later pass, and [#28407](https://github.com/apache/datafusion/issues/28407) is the price of that. Moving the rule to directly after `EliminateOuterJoin`, still before `PushDownFilter`, gave this query `main`'s plan, made two more subqueries in a join's `ON` work, and changed no other plan in the tests or in TPC-H. That makes the order less sensitive than feared for the cases tested, but doesn't remove the dependence. The question is where decorrelation belongs: in the general pass loop, or in a phase of its own that runs once the simplification rules have reached a fixed point and before filter push-down. A rule that removes $D$ when equality predicates give its columns from $R$ (Neumann and Kemper 2015) would make an early decision cheaper to get wrong, but wouldn't help this query.

7. **Errors in $R$ after the predicate pull-up.** After the pull-up, $R$ is evaluated for all of its rows, not only those that some binding selects, so an expression in $R$ can raise an error that the original query doesn't raise (see "Subqueries in conditional branches"). The existing rules do the same. Whether that is acceptable, or whether the pull-up must leave alone expressions that can raise errors, as some systems do, is open.
8. **Sharing $D$ between dependent joins over the same input.** Each dependent join computes its own $D$, so several subqueries over one $L$, as in a projection with two correlated scalar subqueries, compute several `DISTINCT`s over the same values, and every dependent join after the first one gets an $L$ that isn't a plain scan, which the rule materializes. When the dependent joins read the same bindings, one aggregate can give all their domains: group $L$ by the bindings with `bool_or` of each guard, materialize that once, and take each $D_i$ as a filter on its flag; without guards it is one shared `DISTINCT`. A guard that reads the value of an earlier subquery makes it a chain, and different bindings need a projection and `DISTINCT` per domain on top. The rule removes dependent joins one at a time from the top down, so it would have to find dependent joins over the same input first.

## References

- Thomas Neumann and Alfons Kemper. "Unnesting Arbitrary Queries." BTW 2015, pp. 383–402. §3.1 simple unnesting, §3.2 general unnesting.
- Thomas Neumann, Viktor Leis and Alfons Kemper. "The Complete Story of Joins (in HyPer)." BTW 2017. §3.3 mark join, §3.4 translating SQL.
- Thomas Neumann. "Improving Unnesting of Complex Queries." BTW 2025, pp. 25–47. §2.1 problem statement, §3.2 eliminating dependent joins, §4.4 `ORDER BY LIMIT`.
- apache/datafusion: [#5492](https://github.com/apache/datafusion/issues/5492), [#21555](https://github.com/apache/datafusion/pull/21555), [#28313](https://github.com/apache/datafusion/pull/28313), [#28577](https://github.com/apache/datafusion/pull/28577), [#28666](https://github.com/apache/datafusion/issues/28666).
- DuckDB 1.5.5: `src/planner/subquery/flatten_dependent_join.cpp`, `src/planner/binder/query_node/plan_subquery.cpp`, `src/optimizer/deliminator.cpp`.

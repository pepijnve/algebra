# Decorrelating subqueries with a private dependent join node

Status: draft for discussion, updated 28 December 2026 to match [#28761](https://github.com/apache/datafusion/pull/28761) at commit `366f266b6f`.
Part of [apache/datafusion#5492](https://github.com/apache/datafusion/issues/5492), as input to the design write-up in [#28666](https://github.com/apache/datafusion/issues/28666).

This document proposes how DataFusion could represent the dependent join while it decorrelates subqueries.
The proposal is a logical plan node that exists only inside one optimizer rule.
The rule creates the nodes when it starts, removes all of them before it returns, and never hands one to another rule.
DataFusion's public API doesn't change for the node itself.

The document assumes you know DataFusion's logical plans and SQL subqueries.
It doesn't assume you have read the papers it draws on.
It introduces their terms where it first needs them.
It describes the design and the reasons for it; the module docs of `from_subqueries.rs` and `to_joins.rs` in [#28761](https://github.com/apache/datafusion/pull/28761) describe the code, with example plans.

The [roadmap](roadmap.md) lists what the rule would still need to cover what [#28313](https://github.com/apache/datafusion/pull/28313) covers.

## Subqueries in DataFusion today

[#28663](https://github.com/apache/datafusion/pull/28663) documents how DataFusion represents subqueries, and jayzhan211's review comments on it correct some details.
This section summarizes the parts the design depends on.

A subquery in an expression is stored in the expression.
`Expr::Exists`, `Expr::InSubquery`, `Expr::ScalarSubquery` and `Expr::SetComparison` each hold a `Subquery` struct with the subquery's logical plan.
That plan is not an input of the operator that holds the expression: `LogicalPlan::inputs` doesn't reach it, and `LogicalPlan::apply_with_subqueries` does.

A subquery in `FROM` is usually not a subquery in the plan at all.
The SQL planner puts the inner plan directly under a `SubqueryAlias`.
It wraps the inner plan in `LogicalPlan::Subquery` only when the inner plan reads columns of the outer scope, which is the case for a correlated `LATERAL` join.
Such a join is an ordinary `Join` whose right input is that `LogicalPlan::Subquery`.

A subquery that reads a column of an enclosing query is _correlated_.
Inside the subquery's plan, such a column appears as `Expr::OuterReferenceColumn`.
The `Subquery` also lists these columns in `outer_ref_columns`, but the list is not an exact test for correlation.
It leaves out the outer references of subqueries nested in the subquery's expressions, and it includes those of a nested `LATERAL` subquery, even when they resolve to a relation inside the subquery.
An outer reference also doesn't record which enclosing query it belongs to ([#15558](https://github.com/apache/datafusion/issues/15558)): `outer_ref(t.a)` in a subquery two levels deep can mean the `t` of either enclosing query.

Three optimizer rules turn subqueries into joins: `DecorrelatePredicateSubquery`, `ScalarSubqueryToJoin` and `DecorrelateLateralJoin`.
All three use `PullUpCorrelatedExpr` in `optimizer/src/decorrelate.rs`.
That helper moves the correlated filters of the subquery up through the subquery's plan, until they can become the condition of a join with the outer query.
Each operator a filter passes needs its own check that the move keeps the result correct.
When the move isn't safe, for example through a `Limit`, a `Union` or some aggregates, the helper gives up and the subquery stays in the expression.
A query whose correlated subquery stays there fails at physical planning, with "Physical plan does not support logical expression".

Pulling filters up fails in two ways.
A missing check makes a query fail with "not supported".
An incorrect check returns incorrect rows.
In October 2026, jayzhan211 counted 36 open decorrelation issues in [#5492](https://github.com/apache/datafusion/issues/5492), 17 of which return incorrect rows.
Since then, alamb has asked for no new shape-by-shape fixes, and for incorrect results to become errors.
A query that returns correct rows in a release must keep working.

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

## The binding relation D

Neumann and Kemper's paper removes a dependent join in two steps (§3.2).
The first step computes the _binding relation_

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
It never pushes two different binding relations across each other.
Its first step is a generalisation of the 2015 paper's predicate pull-up: a filter that compares a column of $R$ with a column of $L$ moves into the join condition when the path to the join allows it (Fig. 3).
That pull-up is close to what `PullUpCorrelatedExpr` does today.

## Earlier and current work

Four implementations exist or have been attempted.
Each represents the dependent join differently.

| Work                                                                                                                                                                                                                  | Status                                                                                   | Dependent join                                                                              | Binding relation D                                                                      |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------- |
| [#16016](https://github.com/apache/datafusion/pull/16016), [#19577](https://github.com/apache/datafusion/pull/19577), [#21555](https://github.com/apache/datafusion/pull/21555) (duongcongtoai, irenjj; 2025 to 2026) | Closed as stale; [#21555](https://github.com/apache/datafusion/pull/21555) had no review | Public `LogicalPlan::DependentJoin` variant, with arms in Proto, Substrait and the unparser | Planned as DuckDB-style delim scans                                                     |
| jayzhan211's prototype ([branch](https://github.com/jayzhan211/datafusion/tree/poc/general-decorrelation), October 2026)                                                                                              | Not submitted; branch unchanged since 25 October                                         | No node: the state of the recursive rewriter                                                | The outer plan, evaluated a second time; the rule refuses non-deterministic outer plans |
| [#28313](https://github.com/apache/datafusion/pull/28313) (corasaurus-hex, December 2026)                                                                                                                             | Open draft, opt-in analyzer pass                                                         | No node: a side index (`BindingIndex`) built from the plan                                  | Two `MaterializedCte`s: one for the outer input, one for D                              |
| DuckDB 1.5.5                                                                                                                                                                                                          | Released                                                                                 | `LogicalDependentJoin`, which exists only between the binder and the end of planning        | `DELIM_JOIN` with `DelimGet` leaves                                                     |

jayzhan211's prototype suggests that the top-down approach fits DataFusion.
jayzhan211 reported that on 15,000 random correlated queries it returned 14,959 correct results, against 4,660 on `main`.

[#28313](https://github.com/apache/datafusion/pull/28313) aims to cover many more shapes, including `ROLLUP`, recursive CTEs and lateral ASOF joins.
It also shows what it costs to recover the dependency from a plan that doesn't contain it.
The pass is about 9,300 lines.
DuckDB's subquery planning, flattening and `Deliminator` together are about 2,400 lines.
The two don't cover the same cases, so the comparison is rough.
Some of [#28313](https://github.com/apache/datafusion/pull/28313)'s handling also continues past the analyzer: a `ScalarCapture` extension node and a `__datafusion_dependent_scalar` function reach the physical planner, which has a `ScalarCaptureExec` for them.

None of the earlier attempts was rejected for its design.
[#21555](https://github.com/apache/datafusion/pull/21555) had one comment, asking two maintainers to review it, and was closed as stale.
alamb asked for a clear explanation of the algorithm before reviewing such work.

## The proposal

The proposal adds one optimizer rule, `DecorrelateDependentJoins`, and one logical node, `DependentJoin`, that is private to the optimizer crate.
The rule works in two phases.

1. **Create.** It walks the plan, innermost subqueries first, and replaces each subquery it supports with a `DependentJoin` below the operator that used it. The expression reads a new column instead: the mark of a mark join, or the value of a scalar subquery.
2. **Remove.** It walks the plan from the top down and replaces each `DependentJoin` with ordinary joins. If it can't remove one, it returns its input plan unchanged.

For example, phase 1 turns

```text
Filter: EXISTS (<subquery>) OR t.flag
  TableScan: t
```

into

```text
Filter: __dj_mark_2 OR t.flag
  DependentJoin: kind=mark, bindings=[t.k]
    TableScan: t
    <subquery plan>
```

and phase 2 turns the `DependentJoin` into a `LeftMark` join.

### The node

| Field         | Meaning                                                                                                                                |
| ------------- | -------------------------------------------------------------------------------------------------------------------------------------- |
| `left`        | $L$, the plan that provides the outer rows                                                                                             |
| `right`       | $R$, the subquery's plan, which reads columns of $L$ as outer references                                                               |
| `kind`        | semi, anti, mark, single, inner or left                                                                                                |
| `bindings`    | the columns of $L$ that $R$ reads                                                                                                      |
| `condition`   | the join condition, for `IN` and for `LATERAL ... ON`; it reads the columns of $L$ by their names and those of $R$ under `right_alias` |
| `right_alias` | a fresh name for $R$, so the condition can tell the two inputs apart even when they share a table                                      |
| `guard`       | optional; a predicate on $L$ that says for which rows $R$ must be evaluated (see "Conditional evaluation")                             |

`expressions()` returns the bindings, the condition and the guard.
Generic utilities that collect the columns a node reads then see the columns the right side depends on.

### Which subqueries it handles

Phase 1 replaces subqueries in four places:

- in a `Filter`'s predicate;
- in a `Projection`'s expressions;
- in the arguments, `FILTER` and `ORDER BY` of an aggregate function;
- as the right input of an inner or left `LATERAL` join.

A small analyzer rule moves subqueries out of a `Sort` into a projection below it, so they are in the second place.
Subqueries elsewhere, such as in a join's `ON`, in `GROUP BY` or in an `Unnest` expression, stay where they are.

### How phase 2 removes a dependent join

For each dependent join, phase 2 tries three things in order.

1. **Shortcuts for existence.** For `EXISTS` and `NOT EXISTS`, it removes limits that can't change whether $R$ returns a row, and when $R$ always returns a row, such as an aggregate without `GROUP BY`, it answers without a join.
2. **Predicate pull-up.** If every expression in $R$ that reads a binding is a filter conjunct that can be moved up to the top of $R$, it moves those conjuncts into the join condition and builds an ordinary join. This is the fast path of Neumann 2025, and it gives the plans that `main` builds for the subqueries `main` handles.
3. **The binding relation.** Otherwise it builds $D$, pushes $D \bowtie^{dep} \cdot$ down $R$ with one rewrite per operator, and joins $L$ with the result on the bindings.

The pull-up is all or nothing: if any binding is read where the pull-up can't move it, phase 2 takes the path through $D$ with the original $R$.
Each path passes only through the operators it knows:

| Operator in $R$                                     | Pull-up passes it                                                                                    | Push-down rewrites it                                                |
| --------------------------------------------------- | ---------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------- |
| Filter, projection, subquery alias                  | yes                                                                                                  | yes                                                                  |
| Inner join                                          | yes, also moving conjuncts of its condition                                                          | yes                                                                  |
| Outer join                                          | through the inputs it preserves                                                                      | yes                                                                  |
| ASOF join                                           | through its left input                                                                               | yes                                                                  |
| Aggregate with `GROUP BY`                           | for conjuncts on grouped columns, without grouping sets                                              | yes, grouping by the columns of $D$ as well, including grouping sets |
| Aggregate without `GROUP BY`                        | when each conjunct below it fixes a column; then groups by it and fills in the values on empty input | yes, with the same fill-in for bindings without rows (the count bug) |
| `DISTINCT` (an aggregate by the time the rule runs) | for any conjunct, under `EXISTS` and `IN`                                                            | yes, as an aggregate                                                 |
| Window                                              | for conjuncts on partition columns                                                                   | yes, partitioning by the columns of $D$ as well                      |
| Limit, sort with fetch                              | no                                                                                                   | yes, as a `row_number()` filter per binding                          |
| Union                                               | no                                                                                                   | yes, into each input                                                 |
| Unnest                                              | for conjuncts that don't read the unnested column                                                    | yes                                                                  |
| Materialized CTE                                    | through its continuation                                                                             | yes                                                                  |
| Nested dependent join                               | through its left input, when its right input reads no binding                                        | yes, removing it on the way (see "Nested subqueries")                |

When the push-down reaches an operator that reads a binding and isn't in this table, the rule declines the query.
The push-down stops as soon as a subtree reads no binding; that subtree becomes a cross join with $D$ and is otherwise unchanged.

## Design decisions

### A private node inside one rule

The node is a `LogicalPlan::Extension` whose type is private to the optimizer crate.
No other rule or serializer sees it, because the rule never returns a plan that contains one.
That keeps the change out of `LogicalPlan`, Proto, Substrait and the unparser, and lets the node's fields change while the design settles.

The cost is that the whole translation must happen in one rule.
Other optimizer rules can't simplify the plan between creating and removing the dependent joins.
A public variant can still come later, once the node's fields have been tested (see "Alternatives").

### Pull-up first, binding relation when needed

The path through $D$ handles every operator in the table above, but it reads $L$ twice and adds a `DISTINCT` and a join.
The pull-up avoids that whenever the correlation is a set of filters it can move.
For example, with `exclusive`, all 22 TPC-H queries get the join structure of `main`'s plans.

The rule doesn't keep a partial pull-up, where some conjuncts move up and $D$ handles the rest.
That keeps the two paths separate, at the cost of using $D$ for a subquery where one binding blocks the pull-up and the others don't.

### Sharing L and D

The path through $D$ reads $L$ twice, once to build $D$ and once for the final join.
$D$ is materialized once with the `MaterializedCte` node that `main` has for `WITH ... AS MATERIALIZED`, and read wherever the push-down ends.

$L$ is either evaluated twice or materialized as well.
Evaluating it twice is correct only if $L$ returns the same rows each time, and cheap only if $L$ is cheap.
The rule evaluates $L$ twice when it consists only of scans, filters, projections and aliases without volatile expressions, subquery expressions or a scan with a `fetch`, and materializes it otherwise.
Materializing buffers all of $L$; `MaterializedCteExec` spills the buffer to disk only when the memory pool refuses a reservation.
The final join compares bindings with NULL equal to NULL, because a row of $D$ stands for one combination of binding values, including those with NULL.

$D$ doesn't have to be exact.
A $D$ with more bindings than $L$ has doesn't change the result, because the final join drops the results for bindings that no row of $L$ has (Neumann and Kemper 2015, §3.3).
That is safe only if $R$ can't raise an error, the same problem the guard solves for conditional evaluation.

### Nested subqueries: top down

The rule follows Neumann 2025 and removes nested dependent joins while it pushes the outer one down.
Phase 1 creates the dependent joins of nested subqueries first, so the right input of a dependent join holds those of the subqueries nested in it.
When the push-down reaches a nested dependent join, it pushes $D$ into that join's left input and removes the nested join right away, so two binding relations are never pushed across each other.
A nested dependent join that the outer one doesn't reach, because the pull-up removed the outer one, is removed on its own afterwards.

A reference in a nested subquery can skip a level, such as `outer_ref(t0.g)` in a subquery two levels below `t0`.
Since an outer reference doesn't record its scope, the rule resolves it as SQL does, to the nearest enclosing query whose input has the column, and treats it as a binding of the dependent join for that query.
This resolution depends on the plan's shape when the rule runs; a rewrite that moves an operator out of its scope can break it, as [#28407](https://github.com/apache/datafusion/issues/28407) shows for `push_down_filter`.
The rule declines a query in which an outer reference resolves to no enclosing query.

### The exact join, not a cheaper one

The rule emits the join whose meaning is exactly what the subquery needs, and leaves choosing a cheaper equivalent to other rules and the physical planner:

- semi and anti joins for `EXISTS`, `NOT EXISTS`, `IN` and `NOT IN` conjuncts of a filter, with a null-aware anti join for `NOT IN`, as `main` builds;
- a mark join for `EXISTS` and `IN` elsewhere, null-aware for `IN`, so that the mark is NULL when the comparison is unknown;
- inner and left joins for `LATERAL`;
- a single join for scalar subqueries, once DataFusion has one.

Until DataFusion has a single join, the rule accepts a scalar subquery only when it can show that the subquery returns at most one row per binding, and then uses a left join.
It can show that for a subquery that ends in an aggregate without `GROUP BY`, an aggregate grouped only by columns a correlation equality fixes, a limit of one row, or a filter that fixes a unique key.
It declines the others.
This check is a temporary limit, and goes away with the single join.

Once a single join exists, the rule emits it for every scalar subquery and doesn't check whether a left join would give the same rows.
That depends on whether $R$ is unique on the join keys, which is a property of the plan rather than of decorrelation, so a separate rule should relax a single join to a left join for every producer of single joins.
Until that rule exists, single joins would make plans worse than `main`'s for aggregated scalar subqueries, so scalar subqueries shouldn't move ahead of `ScalarSubqueryToJoin` before then.

### Conditional evaluation

SQL evaluates a subquery only where the expression that contains it is evaluated.
A scalar subquery in a `CASE` branch that no row takes must not raise its "more than one row" error, and a subquery that divides by zero for some binding must not fail for a row that doesn't evaluate it.
A dependent join below the `CASE` would evaluate $R$ for every row of $L$.

The `guard` field restricts it.
For `CASE WHEN c THEN (subquery) END`, the guard is `c`, and the rule builds $D$ only from the rows of $L$ for which the guard is true:

$$D := \Pi^{set}_{F(R) \cap A(L)}(\sigma_{c}(L))$$

So $R$ raises an error only when the original query would.
On the pull-up path there is no $D$ to restrict, so the guard goes first in the join condition, and the parts of the condition that read only $L$ are evaluated under it.
Subqueries in the arguments of an aggregate function with `FILTER` get the filter as their guard.
`COALESCE` works through the same mechanism, because the simplifier turns it into a `CASE` before the rule runs; a volatile argument before the subquery keeps it a `COALESCE`, and then the subquery is evaluated for every row.
The rule declines a volatile guard, because the guard used for $D$ and the one in the `CASE` could disagree.

### Column names

The rule takes the names of the columns, aliases and CTEs it creates from a generator of its own, such as `__dj_binding_3` and `__dj_domain_4`, and not from the optimizer's shared `AliasGenerator`.
It takes names before it knows whether it will decline, and names taken from the shared generator would change the aliases the existing rules give in a later pass.
The generator starts after the highest such name already in the plan, so names stay unique when the rule runs in several passes.

The condition of a dependent join reads the columns of $R$ under `right_alias`, a fresh name taken when the node is created.
That keeps the two inputs apart when $L$ and $R$ read the same table, which a self-correlated `IN` or a `LATERAL` over the same table does.
Outer references in the condition and the guard always mean a query further out.
Column identity ([#26842](https://github.com/apache/datafusion/pull/26842)) would make these names unnecessary.

### Placement in the optimizer

The rule runs after `DecorrelatePredicateSubquery`, `ScalarSubqueryToJoin` and `DecorrelateLateralJoin`, and after the simplification rules that follow them up to `EliminateOuterJoin`, directly before `PushDownLimit` and `PushDownFilter`.
It runs after `EliminateOuterJoin` so that it sees an outer join that a NULL-rejecting filter turns into an inner join as an inner join, which the pull-up passes.
It runs before `PushDownFilter` so that it decorrelates a subquery before that rule moves the filter that holds it.
When it declines, it logs at debug level which subquery and which operator stopped it.

## Rollout and the existing rules

A config option, `datafusion.optimizer.dependent_join_decorrelation`, controls the rule:

- `off` (the default): the rule doesn't run.
- `after_existing`: the rule runs after the existing rules and sees only the subqueries they leave in the plan.
- `exclusive`: the existing rules are turned off, so every subquery goes through the new rule. This mode is for testing and comparison.

With `after_existing`, plans that the existing rules build in the first optimizer pass don't change, including their alias names.
Some subqueries the existing rules decorrelate only in a later pass, after `push_down_filter` has moved a predicate; the new rule takes those in the first pass, and its plan can differ.
So alamb's condition for [#5492](https://github.com/apache/datafusion/issues/5492), that no query that returns correct rows changes, holds by construction only for the first kind, and tests have to show that the plan is no worse for the second.

`after_existing` works as a fallback only if the existing rules leave a subquery untouched when they can't handle it.
On `main` they sometimes raise an error, or rewrite part of the plan into something no later rule can finish, so the new rule never sees the subquery.
jayzhan211 suggested fixing that first, on [#28761](https://github.com/apache/datafusion/pull/28761).
Five PRs against `main` make the existing rules decline in these cases instead:

| PR                                                        | Case                                                                                                                                                                               |
| --------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [#28826](https://github.com/apache/datafusion/pull/28826) | A nested subquery reads a column of a query further out ([#21727](https://github.com/apache/datafusion/issues/21727), [#15558](https://github.com/apache/datafusion/issues/15558)) |
| [#28828](https://github.com/apache/datafusion/pull/28828) | A column pulled up through a projection collides with a column the projection already returns                                                                                      |
| [#28829](https://github.com/apache/datafusion/pull/28829) | The subquery's alias would rename a correlated column (until now a deliberate error)                                                                                               |
| [#28831](https://github.com/apache/datafusion/pull/28831) | A `HAVING` above a count reads outer columns (until now a deliberate error)                                                                                                        |
| [#28830](https://github.com/apache/datafusion/pull/28830) | `optimize_projections` drops a column that a `LATERAL` subquery reads ([#28827](https://github.com/apache/datafusion/issues/28827))                                                |

On `main` alone, these PRs mostly change error messages: a query that failed in the optimizer now fails at physical planning, with the generic "not implemented" message.
On the fuzzer they also let `DecorrelateLateralJoin` decorrelate 5 `LATERAL` queries that failed with a schema error before: 4 now return correct rows, and 1 returns the wrong rows of the `LATERAL` `DISTINCT` problem described under "Results".
With them, `after_existing` matches `exclusive` on jayzhan211's fuzzer except for 33 queries, which return wrong rows from `DecorrelateLateralJoin` before the new rule sees them (see "Results").

A possible order after that:

1. Land the rule as an opt-in fallback, split into PRs along the commits of [#28761](https://github.com/apache/datafusion/pull/28761).
2. Move one subquery kind at a time ahead of the existing rules, starting with `EXISTS` and `IN`, backed by plan comparisons over the sqllogictest files and TPC-H. Scalar subqueries wait for the single join and the rule that relaxes it.
3. Remove the special cases from `PullUpCorrelatedExpr` one at a time, for the operators the new rule covers, so that the existing rules decline those subqueries and the new rule takes them. Each such PR only deletes code and shows its plan changes.

## Results

Measured at commit `366f266b6f`:

- **jayzhan211's fuzzer** (`dev/decorrelation-poc/fuzz.py` in his prototype, 15,000 random correlated queries, compared with SQLite and DuckDB):

  | Mode                                     | Correct | Error  | Wrong rows |
  | ---------------------------------------- | ------- | ------ | ---------- |
  | `exclusive`                              | 15,000  | 0      | 0          |
  | `after_existing`                         | 13,593  | 1,374  | 33         |
  | `after_existing` with the five PRs above | 14,967  | 0      | 33         |
  | `off`                                    | 4,586   | 10,381 | 33         |

  The 33 wrong results with `off` and `after_existing` are `LATERAL` queries with `DISTINCT` that `DecorrelateLateralJoin` decorrelates incorrectly; the open draft [#27133](https://github.com/apache/datafusion/pull/27133) makes them errors instead.

- **TPC-H**: with `exclusive`, all 22 answers are correct, also with `enable_physical_uncorrelated_scalar_subquery` and `prefer_hash_join` off. All 22 plans have the join structure of `main`'s; Q2, Q17 and Q20 differ only in a generated alias for the subquery's aggregate column and, in Q2, the order of projected columns.
- **The "Fails today" cases of `subquery_decorrelation.slt` on `main`** (49 cases): 44 return the expected rows with `exclusive`, 33 with `after_existing`, 44 with `after_existing` and the five PRs, and none with `off`.

Known limits:

- Scalar subqueries that can return more than one row per binding need a single join. Two of the five "Fails today" cases that still fail are of this kind.
- The other three are shapes the rule doesn't handle yet: a scalar subquery in a join's `ON`, an `Unnest` of an outer column, and an outer column as a grouping set key.
- A materialized $L$ and $D$ spill only with a fair memory pool, and several subqueries over one large input each build their own $D$: three scalar subqueries over 10 million rows needed 1.35 GB, measured earlier in the spike.
- Recursive CTEs are not supported.

## Public API

The node is private, so nothing changes in `LogicalPlan`, `Expr`, Proto, Substrait or the unparser.
The config option is new, and it's off by default.
A new analyzer rule moves subqueries out of a `Sort`; it does nothing unless the option is on, and it shows up in `EXPLAIN VERBOSE`.
If the single join becomes a join type, that's [#28577](https://github.com/apache/datafusion/pull/28577)'s change, not this proposal's.

## Alternatives

**Extending the existing rules.**
A natural question is whether the existing code could be adapted to implement the new algorithm gradually, instead of adding a new rule next to it.
We looked at two ways.

The first is to make `PullUpCorrelatedExpr` implement the dependent join approach.
The two algorithms move in opposite directions: the helper moves predicates up and out of the subquery, and the new rule pushes $D$ down into it.
The logic for each operator differs in kind, not in detail:

- for the count bug, the helper evaluates expressions on an empty batch and patches the result, where the new rule left-joins $D$ and fills in each aggregate's value on empty input;
- the helper can only drop a limit inside `EXISTS`, where the new rule turns it into a `row_number()` filter;
- the helper declines most grouping sets on purpose ([#25519](https://github.com/apache/datafusion/issues/25519)), where the new rule groups by $D$ in every set.

Most of the new code, the push-down, building and sharing $D$ and the guards, has nothing in the helper to adapt.
The helper already has 18 fields that carry state between operators, such as `can_pull_over_aggregation`, `collected_count_expr_map` and `alias_order`.
Eleven of them are public, and so is the module, so changing how it works is a change to a public API.
Adding the second algorithm to it would give code that is harder to review than either piece alone.

The second way is to keep the existing rules and make each of them handle more shapes.
That is the shape-by-shape fixing that alamb asked to stop, and each fix needs its own correctness argument for each operator a predicate passes.

What did work is making the existing rules decline what they can't handle, the five PRs under "Rollout and the existing rules".
Declining adds no support, so it fits alamb's request, and it makes `after_existing` a sound fallback.
The two approaches are complementary: the existing rules keep the subqueries they handle well, and the new rule takes the rest.

**A public `LogicalPlan::DependentJoin` variant**, as in [#21555](https://github.com/apache/datafusion/pull/21555).
Every exhaustive `match` on `LogicalPlan`, inside and outside DataFusion, needs a new arm, and every rule needs a decision about the variant.
The private node gives the decorrelation rule the same structure without that change.

**A side index**, as in [#28313](https://github.com/apache/datafusion/pull/28313).
It needs no new node.
The index has to stay consistent with the plan while the plan is rewritten, which [#28313](https://github.com/apache/datafusion/pull/28313) checks with `OutputMap::checked` after rewrites and with internal errors for unprocessed dependencies.
The node keeps that information in the plan itself.

**Recursion state only**, as in jayzhan211's prototype.
It's the smallest change.
It computes $D$ by evaluating the outer plan again, so it has to refuse outer plans that aren't deterministic, and it repeats the outer plan's work.

**A `Join` with outer references on the right**, the shape `LATERAL` uses today.
Every rule that matches `LogicalPlan::Join` also matches it, and may treat it as an ordinary join, for example by swapping its inputs.
A private extension node is opaque to other rules.

**Decorrelating in the SQL planner**, as DuckDB does.
Plans from the DataFrame API and Substrait don't go through the SQL planner, so they would keep today's behaviour.

## Open questions

1. **Analyzer or optimizer.** alamb's sketch in [#5492](https://github.com/apache/datafusion/issues/5492) puts the translation in an analyzer pass, and [#28313](https://github.com/apache/datafusion/pull/28313) is an analyzer pass. This proposal uses an optimizer rule, so that it runs after type coercion and the existing rules. The question is whether any optimizer rule that runs earlier makes the translation harder.
2. **Sharing $L$.** Whether a shape-based choice between materializing $L$ and evaluating it twice is enough, or whether the choice needs statistics, which only physical plans have. The cost of `MaterializedCte` against evaluating $L$ twice is unmeasured. DuckDB's `DELIM_JOIN` computes $D$ while it builds the hash table for $L$.
3. **Single join.** Whether to wait for [#28577](https://github.com/apache/datafusion/pull/28577) or use an aggregate that raises an error on a second value, as jayzhan211's prototype does.
4. **Promotion of the node.** Whether the node becomes a public variant later. That would be a separate decision.
5. **One rule or two.** alamb suggested translating subqueries and removing dependent joins in two passes. In this proposal both happen in one rule, so the node never leaves it. Two passes would let other rules run between them, but those rules would see an extension node they can't look into.
6. **Order of the optimizer rules.** The plan depends on how far other rules have simplified the subquery when a decorrelation rule first matches it. No later rule removes $D$ once the rule has built it, so deciding early locks in the plan; the existing rules decide late, by declining and retrying in a later pass, and [#28407](https://github.com/apache/datafusion/issues/28407) is the price of that. Placing the rule after `EliminateOuterJoin` instead of directly after `DecorrelateLateralJoin` gave `main`'s plan for an `EXISTS` over a left join that `EliminateOuterJoin` turns into an inner join, and changed no other plan in the tests or in TPC-H, but it doesn't remove the dependence. The question is whether decorrelation belongs in the general pass loop, or in a phase of its own that runs once the simplification rules have reached a fixed point.
7. **Removing $D$ after the fact.** When the correlation is a plain equality, the columns of $D$ can be taken from $R$ instead (Neumann and Kemper 2015), which removes the second read of $L$. jayzhan211 suggested this as a follow-up on [#28761](https://github.com/apache/datafusion/pull/28761). It would also make an early decision cheaper to get wrong.
8. **Errors in $R$ after the predicate pull-up.** After the pull-up, $R$ is evaluated for all of its rows, not only those that some binding selects, so an expression in $R$ can raise an error that the original query doesn't raise. The existing rules do the same. Whether that is acceptable, or whether the pull-up must leave alone expressions that can raise errors, is open.
9. **Sharing $D$ between dependent joins over the same input.** Each dependent join computes its own $D$, so several subqueries over one $L$ compute several `DISTINCT`s over the same values, and every dependent join after the first gets an $L$ that isn't a plain scan, which the rule materializes. When they read the same bindings, one aggregate could give all their domains, but the rule removes dependent joins one at a time and would have to find the ones over the same input first.

## References

- Thomas Neumann and Alfons Kemper. "Unnesting Arbitrary Queries." BTW 2015, pp. 383–402. §3.1 simple unnesting, §3.2 general unnesting.
- Thomas Neumann, Viktor Leis and Alfons Kemper. "The Complete Story of Joins (in HyPer)." BTW 2017. §3.3 mark join, §3.4 translating SQL.
- Thomas Neumann. "Improving Unnesting of Complex Queries." BTW 2025, pp. 25–47. §2.1 problem statement, §3.2 eliminating dependent joins, §4.4 `ORDER BY LIMIT`.
- apache/datafusion: [#5492](https://github.com/apache/datafusion/issues/5492), [#21555](https://github.com/apache/datafusion/pull/21555), [#28313](https://github.com/apache/datafusion/pull/28313), [#28577](https://github.com/apache/datafusion/pull/28577), [#28663](https://github.com/apache/datafusion/pull/28663), [#28666](https://github.com/apache/datafusion/issues/28666), [#28761](https://github.com/apache/datafusion/pull/28761); the decline PRs [#28826](https://github.com/apache/datafusion/pull/28826), [#28828](https://github.com/apache/datafusion/pull/28828), [#28829](https://github.com/apache/datafusion/pull/28829), [#28830](https://github.com/apache/datafusion/pull/28830), [#28831](https://github.com/apache/datafusion/pull/28831).
- DuckDB 1.5.5: `src/planner/subquery/flatten_dependent_join.cpp`, `src/planner/binder/query_node/plan_subquery.cpp`, `src/optimizer/deliminator.cpp`.

# Decorrelating subqueries with a private dependent join node

Status: draft for discussion, updated 29 December 2026 to match [#28761](https://github.com/apache/datafusion/pull/28761) at commit `e419cb2b1e`.
Part of [apache/datafusion#5492](https://github.com/apache/datafusion/issues/5492), as input to the design write-up in [#28666](https://github.com/apache/datafusion/issues/28666).

This document proposes how DataFusion could represent the dependent join while it decorrelates subqueries.
The proposal is a logical plan node that exists only inside one optimizer rule.
The rule creates the nodes when it starts, removes all of them before it returns, and never hands one to another rule.
The node itself adds nothing to DataFusion's public API.

The document assumes you know DataFusion's logical plans and SQL subqueries, but not the papers it draws on.
It introduces their terms where it first needs them.
It describes the design and the reasons for it.
The module docs of `from_subqueries.rs` and `to_joins.rs` in [#28761](https://github.com/apache/datafusion/pull/28761) describe the code, with example plans.

The [roadmap](roadmap.md) lists the cases [#28313](https://github.com/apache/datafusion/pull/28313) handles that the rule doesn't handle yet, and what each would take.

## Subqueries in DataFusion today

A subquery can appear in two places in a SQL query: in `FROM`, or in an expression, such as a `WHERE` condition or a `SELECT` item.
DataFusion's logical plan represents the two differently.

A subquery in `FROM` becomes part of the plan tree.
Each operator in the tree reads rows from its inputs: a filter has one input, and a join has two.
The SQL planner puts the subquery's plan under a `SubqueryAlias`, which is an input of the operator above it, as a table scan would be.

Unlike other subqueries in `FROM`, a `LATERAL` subquery may read columns of the `FROM` items before it, as in `FROM t, LATERAL (SELECT u.v FROM u WHERE u.k = t.k)`.
The planner joins it with those items as it joins any two `FROM` items: it builds a `Join` whose left input is the plan of the items before the subquery, and whose right input is the subquery's plan.
When the subquery's plan reads columns from outside the subquery, the planner wraps that plan in a `LogicalPlan::Subquery` node, below the `SubqueryAlias`.

A subquery in an expression stays inside the expression.
`Expr::Exists`, `Expr::InSubquery`, `Expr::ScalarSubquery` and `Expr::SetComparison` each hold a `Subquery` struct with the subquery's logical plan.
`LogicalPlan::Subquery` holds the same struct.
The plan in an expression's `Subquery` is not an input of the operator that holds the expression.

A subquery in `FROM` can itself be part of a subquery in an expression, such as `d` in `WHERE EXISTS (SELECT 1 FROM (SELECT u.v FROM u WHERE u.k = t.k) d)`.
Without `LATERAL`, `d` can't read the other items in its own `FROM`, but it can read `t.k`, a column of the query that encloses the `EXISTS`.
The planner gives `d` no `Subquery` of its own; the plan of `d` is part of the plan that the `Subquery` of the `EXISTS` holds.

Code that walks a plan sees the two kinds differently.
`LogicalPlan::inputs` returns an operator's inputs, so a walk through `inputs` reaches a subquery in `FROM`, but not the plan of a subquery in an expression.
`LogicalPlan::apply_with_subqueries` walks the plans of subqueries in expressions as well.

A subquery that reads a column of an enclosing query is _correlated_.
Inside the subquery's plan, such a column appears as `Expr::OuterReferenceColumn`.
The `Subquery` also lists these columns in `outer_ref_columns`, but the list is not an exact test for correlation.
It leaves out the outer references of subqueries nested in the subquery's expressions, and it includes those of a nested `LATERAL` subquery, even when they resolve to a relation inside the subquery.
An outer reference also doesn't record which enclosing query it belongs to ([#15558](https://github.com/apache/datafusion/issues/15558)): `outer_ref(t.a)` in a subquery two levels deep can mean the `t` of either enclosing query.

[#28663](https://github.com/apache/datafusion/pull/28663) describes this representation in more detail.

Three optimizer rules turn subqueries into joins: `DecorrelatePredicateSubquery`, `ScalarSubqueryToJoin` and `DecorrelateLateralJoin`.
All three use `PullUpCorrelatedExpr` in `optimizer/src/decorrelate.rs`.
That helper moves the correlated filters of the subquery up through the subquery's plan, until they can become the condition of a join with the outer query.
Each operator a filter passes needs its own check that the move keeps the result correct.
When the move isn't safe, for example through a `Limit`, a `Union` or some aggregates, the helper gives up and the subquery stays in the expression.
The query then fails at physical planning, with "Physical plan does not support logical expression".

Pulling filters up fails in two ways.
A missing check makes a query fail with "not supported".
An incorrect check returns incorrect rows.
In October 2026, jayzhan211 counted 36 open decorrelation issues in [#5492](https://github.com/apache/datafusion/issues/5492), 17 of which return incorrect rows.
Since then, alamb has asked for no new shape-by-shape fixes, and for incorrect results to become errors.
alamb's condition for a new approach is that every query that returns correct rows in a release keeps returning them.

## Dependent joins

Thomas Neumann and Alfons Kemper's paper "Unnesting Arbitrary Queries" (BTW 2015) describes a general method for decorrelation, rather than a fix for each query shape.
The method doesn't move filters up.
It represents correlated subqueries differently from DataFusion, with an operator of its own, the _dependent join_.

A dependent join $L \bowtie^{dep} R$ evaluates its right input $R$ once for every row of its left input $L$.
$R$ may read the columns of the current row of $L$.
A correlated subquery has the meaning of a dependent join: the outer query is $L$, and the subquery is $R$.
The columns of $L$ that $R$ reads are $R$'s _free variables_, the papers' $F(R)$.

DataFusion's plan has no such operator.
A subquery in an expression is not an input of any operator, and only the outer references in its plan tie it to the outer query.
A `LATERAL` subquery comes closest: it is the right input of a `Join`, but the `Join` itself is the same as for two independent inputs.
In a plan with dependent joins, the outer query and the subquery are the two inputs of one operator, which marks that the right input reads the left.

Evaluated as defined, a dependent join is a nested loop: for each row of $L$, it evaluates all of $R$ again.
An ordinary join is cheaper, because it evaluates each input once and can match the rows with a hash join.
An ordinary join can replace a dependent join only when $R$ reads no column of $L$.
Then every evaluation of $R$ returns the same rows, so the dependent join returns the same rows as an ordinary join of $L$ and $R$ (Neumann 2025, §2.1).
The decorrelation algorithm rewrites a plan step by step until the right input of each dependent join no longer reads its left input.
Each dependent join can then be replaced by an ordinary join.

## Join kinds

The decorrelation algorithm works on dependent joins, but DataFusion's plan keeps most subqueries inside expressions, such as an `EXISTS` in a filter's predicate.
The plan therefore has to be translated first.
The translation replaces each subquery with a join below the operator that held it: a dependent join when the subquery is correlated, and an ordinary join otherwise.

Each way of using a subquery needs its own kind of join.
Neumann, Leis and Kemper describe the set HyPer uses in "The Complete Story of Joins (in HyPer)" (BTW 2017, §3).

- `EXISTS` in a `WHERE` conjunct needs a _semi join_: keep each row of $L$ that has at least one match in $R$.
- `NOT EXISTS` in a `WHERE` conjunct needs an _anti join_: keep each row of $L$ that has no match.
- `EXISTS` elsewhere, such as under `OR` or in a projection, needs a _mark join_. A mark join keeps every row of $L$ and adds a column, the mark, which says whether the row has a match. For `IN` and quantified comparisons the mark can be NULL, because the comparison can be unknown (§3.3).
- A scalar subquery needs a _single join_: keep every row of $L$ and add the one value $R$ returns for it. If $R$ returns more than one row, the single join raises an error (§3.2).
- `LATERAL` needs an inner or left join.

HyPer makes this translation while it translates SQL into its algebra (§3.4).
Each subquery becomes a join of one of these kinds.
The expression that used the subquery reads the mark or the value column instead.
After that step no subquery is left inside an expression.

DataFusion has semi, anti and mark joins (`LeftSemi`, `LeftAnti`, `LeftMark`).
It has no single join.
[#28577](https://github.com/apache/datafusion/pull/28577) proposes adding `LeftSingle` and `RightSingle`.

## Removing a dependent join

Neumann and Kemper's paper first tries to remove a dependent join by moving filters up (§3.1).
A filter in $R$ that reads a column of $L$ moves up as far as possible, which can be past joins, filters and aggregates.
When every such filter reaches the dependent join, the filters become its join condition.
$R$ then no longer reads $L$.
That is close to what `PullUpCorrelatedExpr` does today.
The paper calls this simple unnesting.
It uses the binding relation only when simple unnesting doesn't remove the dependency (§3, §3.2).

The general method removes a dependent join in two steps (§3.2).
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
The push-down always ends, because each step moves the dependent join one operator further down $R$, and $R$ has finitely many operators.
At the latest, it reaches the leaves of $R$, the scans of base tables, which read no column of $L$.

Thomas Neumann's 2025 paper, "Improving Unnesting of Complex Queries", keeps that order for each dependent join.
It first tries a generalisation of simple unnesting (Fig. 3).
It builds $D$ only when that fails (§3.2).
The paper processes the dependent joins of a query from the top down, where the 2015 paper goes from the bottom up (§2.2, §3.2).
It removes nested dependent joins while it removes the outer one.
It never pushes two different binding relations across each other.

The push-down can also avoid $D$ (Neumann 2025, §3.3; Neumann 2024, Lemma 4.2 and §5).
Take a part of $R$ that reads no column of $L$, below filters whose equalities make every column of $D$ equal to a column of that part.
Of the rows of the cross join with $D$, the filters keep only those whose bindings equal those columns.
The part can therefore take those columns as the bindings' values instead of joining with $D$.
The result can hold values that aren't in $D$, but the final join with $L$ drops them (Neumann 2024, Theorem 4.1).
This is _substitution_.
When substitution replaces every read of $D$, $L$ joins the result directly, without $D$.

## Earlier and current work

The table lists four implementations of decorrelation with dependent joins: three attempts for DataFusion, and DuckDB's.
Each represents the dependent join differently.

| Work                                                                                                                                                                                                                  | Status                                                                                   | Dependent join                                                                              | Binding relation D                                                                                         |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------- |
| [#16016](https://github.com/apache/datafusion/pull/16016), [#19577](https://github.com/apache/datafusion/pull/19577), [#21555](https://github.com/apache/datafusion/pull/21555) (duongcongtoai, irenjj; 2025 to 2026) | Closed as stale; [#21555](https://github.com/apache/datafusion/pull/21555) had no review | Public `LogicalPlan::DependentJoin` variant, with arms in Proto, Substrait and the unparser | Planned as DuckDB-style delim scans                                                                        |
| jayzhan211's prototype ([branch](https://github.com/jayzhan211/datafusion/tree/poc/general-decorrelation), October 2026)                                                                                              | Not submitted; branch unchanged since 25 October                                         | No node: the state of the recursive rewriter                                                | The outer plan, evaluated a second time; the rule refuses non-deterministic outer plans                    |
| [#28313](https://github.com/apache/datafusion/pull/28313) (corasaurus-hex, December 2026)                                                                                                                             | Open draft, opt-in analyzer pass                                                         | No node: a side index (`BindingIndex`) built from the plan                                  | Two `MaterializedCte`s: one for the outer input, one for D                                                 |
| DuckDB 2.0.1                                                                                                                                                                                                          | Released                                                                                 | `LogicalDependentJoin`, which exists only between the binder and the end of planning        | A materialized CTE of the outer input, with D as a `GROUP BY` over it (`delim_join_as_cte`, on by default) |

jayzhan211's prototype suggests that the top-down approach fits DataFusion.
jayzhan211 reported that on 15,000 random correlated queries it returned 14,959 correct results, against 4,660 on `main`.

[#28313](https://github.com/apache/datafusion/pull/28313) aims to cover many more shapes, including `ROLLUP`, recursive CTEs and lateral ASOF joins.
Its plan has no dependent join, so the pass first rebuilds the dependencies: a side index, `BindingIndex`, records for each subquery which outer columns it reads and where.
Building that index and resolving outer references takes about 650 of the pass's 9,300 lines.
The pass then checks its rewrites against the index (see "Alternatives").
Most of the remaining code rewrites the shapes the pass covers.
Some of [#28313](https://github.com/apache/datafusion/pull/28313)'s handling also continues past the analyzer: a `ScalarCapture` extension node and a `__datafusion_dependent_scalar` function reach the physical planner, which has a `ScalarCaptureExec` for them.

[#28313](https://github.com/apache/datafusion/pull/28313) implements the same top-down algorithm, with $D$ and a push-down per operator, but avoids $D$ differently.
It has several narrow paths, each with its own walk over the subquery: a semi join for an equality `EXISTS` over a plain scan, a predicate moved into the join condition, a binding replaced by an equal column, and an inner scan grouped by its key.
These paths pass only aliases, projections and filters, not joins, grouped aggregates or windows.
They accept only types that compare exactly: booleans, integers, dates and strings.
Some of their choices depend on row estimates and on whether a scan is in memory.
When no path applies and the existing rules can decorrelate the subquery, [#28313](https://github.com/apache/datafusion/pull/28313) leaves it to them.
With [#28313](https://github.com/apache/datafusion/pull/28313), an inequality on a grouping or partition column gets $D$, as does an inequality in a filter above a window.
`main` decorrelates the second without $D$.
The rule proposed here decorrelates both without $D$.
On TPC-H, [#28313](https://github.com/apache/datafusion/pull/28313) and the rule both give the join structure of `main`'s plans.

None of the earlier attempts was rejected for its design.
[#21555](https://github.com/apache/datafusion/pull/21555) had one comment, asking two maintainers to review it, and was closed as stale.
alamb asked for a clear explanation of the algorithm before reviewing such work.

## The proposal

The proposal adds one optimizer rule, `DecorrelateDependentJoins`, and one logical node, `DependentJoin`, that is private to the optimizer crate.

The node lets the plan describe its own dependencies.
Each subquery the rule handles becomes a node whose left input is the input of the operator that used the subquery, and whose right input is the subquery's plan.
The node's fields list the columns of the left input that the right input reads.
The binding relation $D$ comes in only later, if at all, when the rule removes the node.
The rule then updates that one plan step by step.
Each plan it builds can be read and debugged on its own, without a second structure that has to be kept in step with it.
[#28313](https://github.com/apache/datafusion/pull/28313) makes a different tradeoff: it leaves the subqueries where they are and tracks the dependencies in a side index (see "Alternatives").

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
  DependentJoin: kind=mark, bindings=[t.k], right_alias=__dj_right_1
    TableScan: t
    Projection: Int64(1)
      Filter: u.k = outer_ref(t.k)
        TableScan: u
```

Phase 1 gives the mark column a fresh name, `__dj_mark_2`, and the subquery's plan a fresh alias, `__dj_right_1`.
The fresh mark name can't collide with a column of `t`.
Under the alias, the columns of the right input can't collide with those of the left input, even when both inputs read the same table (see "Column names").
Neumann and Kemper's paper assumes that every relation in a query has unique attribute names, "even if they reference the same physical table" (§2).
The fresh names give the plan that property where the rule needs it: for the columns it adds, and between the two inputs of each dependent join.

Phase 2 turns the `DependentJoin` into a `LeftMark` join.
The filter `u.k = outer_ref(t.k)` moves up into the join condition, where it reads `u.k` under the right input's alias.
A projection gives the join's mark column the name that the filter above reads:

```text
Filter: __dj_mark_2 OR t.flag
  Projection: t.k, t.flag, __dj_right_1.mark AS __dj_mark_2
    LeftMark Join:  Filter: __dj_right_1.k = t.k
      TableScan: t
      SubqueryAlias: __dj_right_1
        Projection: Int64(1), u.k
          TableScan: u
```

### The `DependentJoin` node

A `DependentJoin` holds what phase 2 needs to remove one dependent join: its two inputs, its kind from "Join kinds", and the columns and expressions that connect the two inputs.
It is an extension node, which implements DataFusion's `UserDefinedLogicalNodeCore`.
These are its fields:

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

### Subqueries the rule handles

Phase 1 replaces subqueries in four places:

- in a `Filter`'s predicate;
- in a `Projection`'s expressions;
- in the arguments, `FILTER` and `ORDER BY` of an aggregate function;
- as the right input of an inner or left `LATERAL` join.

A small analyzer rule moves subqueries out of a `Sort` into a projection below it, where phase 1 handles them as projection expressions.
Subqueries elsewhere, such as in a join's `ON`, in `GROUP BY` or in an `Unnest` expression, stay where they are.
The rule leaves such a subquery to the existing rules.
When they can't handle it either, the query fails as it does on `main`.
The analyzer rejects some of these queries before any optimizer rule runs, such as one with a correlated scalar subquery in a join's `ON`.
In the others, the subquery stays in its expression, and physical planning fails with "Physical plan does not support logical expression".

Supporting another position extends the rule without changing its design: phase 1 needs one more place where it creates dependent joins.
The [roadmap](roadmap.md) lists subqueries in a join's `ON` and in `GROUP BY` as gaps 4 and 5.
Gap 4 also needs the analyzer to let correlated scalar subqueries in a join's `ON` through.

### How phase 2 removes a dependent join

For each dependent join, phase 2 tries three things in order.

1. **Shortcuts for existence.** A dependent join of kind semi, anti or mark reads only whether $R$ returns a matching row for each binding. For such a join, phase 2 removes each `DISTINCT` that only filters, projections and aliases separate from the top of $R$. When the join also has no condition, which phase 1 creates for `EXISTS` and `NOT EXISTS`, phase 2 removes the limits in $R$ that can't change whether $R$ returns a row. When such an $R$ always returns a row, such as an aggregate without `GROUP BY`, phase 2 answers without a join.
2. **Predicate pull-up.** If every expression in $R$ that reads a binding is a filter conjunct that can be moved up to the top of $R$, phase 2 moves those conjuncts into the join condition and builds an ordinary join. This is the fast path of Neumann 2025. It is also the technique of `main`'s `PullUpCorrelatedExpr`.
3. **The push-down.** Otherwise phase 2 pushes $D \bowtie^{dep} \cdot$ down $R$ with one rewrite per operator, using substitution where it can. If no part of the result reads $D$, phase 2 joins $L$ with the result directly on `binding = outer column` and builds no $D$. Otherwise it builds $D$ and joins $L$ with the result on the bindings, with NULL equal to NULL.

An aggregate without `GROUP BY` at the top of $R$ returns a row also for a binding without input rows, and the push-down takes those bindings from $D$.
When substitution removes every other read of $D$, phase 2 instead groups the aggregate by the bindings and joins $L$ with a left join, as `ScalarSubqueryToJoin` does.
A binding without a group then gets the aggregate's value on empty input.

The pull-up is all or nothing: if any binding is read where the pull-up can't move it, phase 2 takes the push-down with the original $R$.
Substitution carries an equality down through the operators the pull-up passes, so the second column of the table also says where substitution reaches:

| Operator in $R$                                     | Pull-up passes it                                                                                                          | Push-down rewrites it                                                              |
| --------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------- |
| Filter, projection, subquery alias                  | yes                                                                                                                        | yes                                                                                |
| Inner join                                          | yes, also moving conjuncts of its condition                                                                                | yes                                                                                |
| Outer, semi, anti or mark join                      | through the inputs whose rows it returns, when its condition reads no binding; not through a null-aware join               | yes                                                                                |
| ASOF join                                           | through its left input, when its condition reads no binding                                                                | yes                                                                                |
| Aggregate with `GROUP BY`                           | for conjuncts that read only grouped columns, without grouping sets or float columns                                       | yes, grouping by the columns of $D$ as well, including grouping sets               |
| Aggregate without `GROUP BY`                        | no                                                                                                                         | yes, filling in the value on empty input for bindings without rows (the count bug) |
| `DISTINCT` (an aggregate by the time the rule runs) | for conjuncts that read only its columns, without float columns; under a semi, anti or mark join, phase 2 removes it first | yes, as an aggregate                                                               |
| Window                                              | for conjuncts that read only columns every window function partitions by, without float columns                            | yes, partitioning by the columns of $D$ as well                                    |
| Limit, sort with fetch                              | no                                                                                                                         | yes, as a `row_number()` filter per binding                                        |
| Sort without fetch                                  | no                                                                                                                         | yes                                                                                |
| Union                                               | no                                                                                                                         | yes, into each input                                                               |
| Unnest                                              | for conjuncts that don't read the unnested column                                                                          | yes                                                                                |
| Materialized CTE                                    | through its continuation                                                                                                   | yes                                                                                |
| Nested dependent join                               | through its left input, when its right input, condition and guard read no binding                                          | yes, removing it on the way (see "Nested subqueries")                              |

When the push-down reaches an operator that reads a binding and isn't in this table, the rule declines the query.
The push-down stops as soon as a subtree reads no binding; that subtree takes its bindings from substitution or from a cross join with $D$, and is otherwise unchanged.
The rule leaves out float columns: a filter can tell -0.0 and 0.0 apart, but an aggregate puts them in one group.

## Design decisions

### A private node inside one rule

The node is a `LogicalPlan::Extension` whose type is private to the optimizer crate.
No other rule or serializer sees it, because the rule never returns a plan that contains one.
That keeps the change out of `LogicalPlan`, Proto, Substrait and the unparser, and lets the node's fields change while the design settles.

The cost is that the whole translation must happen in one rule.
Other optimizer rules can't simplify the plan between creating and removing the dependent joins.
A public variant can still come later, once the node's fields have been tested (see "Alternatives").

### Pull-up and substitution

The path through $D$ handles every operator in the table above, but it reads $L$ twice and adds a `DISTINCT` and a join.
The pull-up and substitution avoid that for the common shapes of correlation.
For example, with `exclusive`, all 22 TPC-H queries get the join structure of `main`'s plans.

Both rest on one fact per operator: whether a filter above the operator keeps the same rows when it moves below it.
The fact holds for operators that handle each row on their own.
Windows and aggregates that partition or group by columns have it too, for a filter that reads only those columns, because such a filter keeps or drops whole partitions or groups.
Without such columns the fact can fail: an aggregate without `GROUP BY` still returns a row when a filter that reads only bindings drops every row of its input.
The pull-up moves a filter up through those operators.
Substitution carries an equality down through them.
For every other operator, such as a limit, a union or an aggregate over other columns, the push-down's rewrite handles the subquery.
The push-down needs those rewrites in any case, for subqueries that no filter can move out of.
The rule therefore needs no argument per operator and predicate shape, unlike `PullUpCorrelatedExpr`.

Neumann 2024 leaves the choice between substitution and the join with $D$ to the optimizer's cost model (§5).
The rule substitutes whenever it can.
A later rule couldn't make the choice: once the rule has joined a part with $D$, nothing in the plan marks that join as one that substitution could replace.

The cost is $D$ for some subqueries that `main` decorrelates without it, with a check specific to an operator.
In the sqllogictest files, three plans do more work than `main`'s: two scalar subqueries whose nested `EXISTS` compares with `c_acctbal` by a non-equality (`subquery.slt:2502` and `:2528`), and an `IN` over a `GROUP BY ROLLUP` (`subquery_projection.slt:546`).

The rule doesn't keep a partial pull-up, where some conjuncts move up and the push-down handles the rest.
That keeps the two paths separate.
A subquery where one binding blocks the pull-up and the others don't therefore takes the push-down, with $D$ unless substitution removes it.
For example, take this query:

```sql
SELECT * FROM t
WHERE EXISTS (
  SELECT 1
  FROM (SELECT u.v FROM u WHERE u.k = t.k ORDER BY u.v DESC LIMIT 1) l
  WHERE l.v > t.x)
```

The filter `l.v > t.x` is at the top of $R$, so the pull-up could move it into the join condition.
The filter `u.k = t.k` is below the `LIMIT`, which the pull-up can't pass.
The rule therefore takes the path through $D$ for both bindings: $D$ holds the distinct pairs of `t.k` and `t.x`, and the `row_number()` filter that replaces the `LIMIT` partitions by both.
The optimized plan, with the window expression shortened, shows both:

```text
MaterializedCte: name=__dj_domain_4
  Aggregate: groupBy=[[__dj_binding_2, __dj_binding_3]], aggr=[[]]
    Projection: t.x AS __dj_binding_2, t.k AS __dj_binding_3
      TableScan: t projection=[k, x]
  LeftSemi Join: t.x = __dj_right_1.__dj_binding_2, t.k = __dj_right_1.__dj_binding_3
    TableScan: t projection=[k, x]
    SubqueryAlias: __dj_right_1
      Projection: l.__dj_binding_2 AS __dj_binding_2, l.__dj_binding_3 AS __dj_binding_3
        SubqueryAlias: l
          Projection: __dj_binding_2, __dj_binding_3
            Filter: __dj_row_number_5 > UInt64(0) AND __dj_row_number_5 <= UInt64(1) AND u.v > __dj_binding_2
              WindowAggr: row_number() PARTITION BY [__dj_binding_2, __dj_binding_3] ORDER BY [u.v DESC] AS __dj_row_number_5
                Projection: u.v, __dj_binding_2, __dj_binding_3
                  Inner Join: u.k = __dj_binding_3
                    TableScan: u projection=[k, v]
                    MaterializedCteScan: name=__dj_domain_4
```

A partial pull-up would give a $D$ with only the distinct values of `t.k`, and `l.v > t.x` would become part of the join condition.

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
A larger $D$ is safe only if $R$ can't raise an error, because $R$ then runs for bindings the original query never evaluates it for.
The guard solves the same problem for conditional evaluation.

### Nested subqueries: top down

The rule follows Neumann 2025 and removes nested dependent joins while it pushes the outer one down.
Phase 1 creates the dependent joins of nested subqueries first, so the right input of a dependent join holds those of the subqueries nested in it.
When the push-down reaches a nested dependent join, it pushes $D$ into that join's left input and removes the nested join right away, so two binding relations are never pushed across each other.
When the pull-up removes the outer dependent join, the push-down never reaches the nested ones, so the rule removes each of them separately afterwards.

A reference in a nested subquery can skip a level, such as `outer_ref(t0.g)` in a subquery two levels below `t0`.
Since an outer reference doesn't record its scope, the rule resolves it as SQL does, to the nearest enclosing query whose input has the column, and treats it as a binding of the dependent join for that query.
This resolution depends on the shape of the plan the rule receives.
Another rule that runs earlier can move an operator out of the query its outer references belong to, as [#28407](https://github.com/apache/datafusion/issues/28407) shows for `push_down_filter`.
The plan is then already wrong when the rule receives it.
When an outer reference in such a plan resolves to no enclosing query, the rule declines the query.
A reference that resolves to the wrong enclosing query looks valid to the rule.

### The exact join, not a cheaper one

The rule emits the join whose meaning is exactly what the subquery needs, and leaves choosing a cheaper equivalent to other rules and the physical planner:

- semi and anti joins for `EXISTS`, `NOT EXISTS`, `IN` and `NOT IN` conjuncts of a filter, as `main` builds;
- a mark join for `EXISTS` and `IN` elsewhere;
- inner and left joins for `LATERAL`;
- a single join for scalar subqueries, once DataFusion has one.

The comparison of an `IN` or `NOT IN` can be unknown when a value or the subquery's column is NULL.
For such a comparison the rule uses a null-aware join: a null-aware mark join gives a NULL mark, and a null-aware anti join drops the row.
As in `DecorrelatePredicateSubquery`, it uses a null-aware join only when a value or the subquery's column can be NULL for a row in scope; `x IN (SELECT y FROM t WHERE y = x)` can't be unknown.
A null-aware join reads its first key as the `IN` value.
When the comparison can't be that key, such as over a type that can't be hashed, the rule builds the result from three plain mark joins instead.

Until DataFusion has a single join, the rule accepts a correlated scalar subquery only when it can show that the subquery returns at most one row per binding, and then uses a left join.
It can show that when DataFusion's `max_rows` of the subquery's plan is at most one, which covers a filter that fixes every column of a unique key.
It can also show it when the plan ends, below projections, filters and aliases, in an aggregate without `GROUP BY`, in an aggregate grouped only by columns that filters below it fix for each binding, or in a limit or a sort with a fetch of at most one row.
It declines the other correlated scalar subqueries.
The check is temporary: the single join makes it unnecessary.

An uncorrelated scalar subquery reaches the rule when `enable_physical_uncorrelated_scalar_subquery` is off.
The rule then builds a left join on `true`, as `ScalarSubqueryToJoin` does, without checking how many rows the subquery returns.
If it returns more than one row, each row of the left input appears once for each of them, as the option's documentation warns.

Once a single join exists, the rule would emit it for every scalar subquery, without checking whether a left join would give the same rows.
That depends on whether $R$ is unique on the join keys, which is a property of the plan rather than of decorrelation, so a separate rule should relax a single join to a left join for every producer of single joins.
Until that rule exists, single joins would make plans worse than `main`'s for aggregated scalar subqueries, so scalar subqueries shouldn't move ahead of `ScalarSubqueryToJoin` before then.

Two rewrites in phase 2 do choose a cheaper equivalent: the shortcuts for existence remove a `DISTINCT` or a limit that can't change whether $R$ returns a matching row.
They stay in the rule because they decide whether $R$ needs $D$ at all.
A `DISTINCT` stops the pull-up of a filter on columns it doesn't group by.
No later rule removes $D$ once the rule has built it.

### Conditional evaluation

SQL evaluates a subquery only where the expression that contains it is evaluated.
A scalar subquery in a `CASE` branch that no row takes must not raise its "more than one row" error, and a subquery that divides by zero for some binding must not fail for a row that doesn't evaluate it.
A dependent join below the `CASE` would evaluate $R$ for every row of $L$.

The `guard` field restricts the rows for which $R$ is evaluated.
For `CASE WHEN g THEN (subquery) END`, the guard is `g`.
The rule builds $D$ only from the rows of $L$ for which the guard is true:

$$D := \Pi^{set}_{F(R) \cap A(L)}(\sigma_{g}(L))$$

With that $D$, $R$ raises an error only when the original query would.
On the paths without $D$ there is nothing to restrict, so the guard goes first in the join condition, and the parts of the condition that read only $L$ are evaluated under it.
Subqueries in the arguments of an aggregate function with `FILTER` get the filter as their guard.
`COALESCE` works through the same mechanism, because the simplifier turns it into a `CASE` before the rule runs; a volatile argument before the subquery keeps it a `COALESCE`, and then the subquery is evaluated for every row.
The rule declines a volatile guard, because the guard used for $D$ and the one in the `CASE` could disagree.

### Column names

The rule takes the names of the columns, aliases and CTEs it creates from a generator of its own, such as `__dj_binding_3` and `__dj_domain_4`, and not from the optimizer's shared `AliasGenerator`.
The rule takes names before it knows whether it will decline.
If it took them from the shared generator and then declined, the existing rules would get different alias numbers in a later pass.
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
alamb's condition for [#5492](https://github.com/apache/datafusion/issues/5492), that no query that returns correct rows changes, therefore holds by construction only for the first kind, and tests have to show that the plan is no worse for the second.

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
On the fuzzer they also let `DecorrelateLateralJoin` decorrelate 5 `LATERAL` queries that failed with a schema error before: 4 now return correct rows, and 1 returns incorrect rows, because of the `LATERAL` `DISTINCT` problem described under "Results".
With them, `after_existing` matches `exclusive` on jayzhan211's fuzzer except for 33 queries, which return wrong rows from `DecorrelateLateralJoin` before the new rule sees them (see "Results").

A possible order after that:

1. Land the rule as an opt-in fallback, split into PRs along the commits of [#28761](https://github.com/apache/datafusion/pull/28761).
2. Move one subquery kind at a time ahead of the existing rules, starting with `EXISTS` and `IN`, backed by plan comparisons over the sqllogictest files and TPC-H. Scalar subqueries wait for the single join and the rule that relaxes it.
3. Remove the special cases from `PullUpCorrelatedExpr` one at a time, for the operators the new rule covers, so that the existing rules decline those subqueries and the new rule takes them. Each such PR only deletes code and shows its plan changes.

## Results

Measured at commit `e419cb2b1e`, except where noted:

- **jayzhan211's fuzzer** (`dev/decorrelation-poc/fuzz.py` in his prototype, 15,000 random correlated queries, compared with SQLite and DuckDB):

  | Mode                                                       | Correct | Error  | Wrong rows |
  | ---------------------------------------------------------- | ------- | ------ | ---------- |
  | `exclusive`                                                | 15,000  | 0      | 0          |
  | `after_existing`                                           | 13,593  | 1,374  | 33         |
  | `after_existing` with the five PRs above (at `366f266b6f`) | 14,967  | 0      | 33         |
  | `off`                                                      | 4,586   | 10,381 | 33         |

  The 33 wrong results with `off` and `after_existing` are `LATERAL` queries with `DISTINCT` that `DecorrelateLateralJoin` decorrelates incorrectly; the open draft [#27133](https://github.com/apache/datafusion/pull/27133) makes them errors instead.

- **TPC-H**: with `exclusive`, all 22 answers are correct, also with `enable_physical_uncorrelated_scalar_subquery` and `prefer_hash_join` off. All 22 plans have the join structure of `main`'s.
  Q4, Q16, Q18, Q21 and Q22 differ only in alias names.
  In Q2, Q17 and Q20, the equality that substitution uses stays below the aggregate as an `IS NOT NULL` filter on its key.
  In Q17 and Q20, the expression above the aggregate also moves into the join's filter.
- **The "Fails today" cases of `subquery_decorrelation.slt` on `main`** (49 cases, at `366f266b6f`): 44 return the expected rows with `exclusive`, 33 with `after_existing`, 44 with `after_existing` and the five PRs, and none with `off`.
  At `e419cb2b1e`, every query in the sqllogictest suite returns the expected rows with `exclusive`; only expected plans differ.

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
Instead of adding a new rule, the existing code could perhaps be adapted to the new algorithm step by step.
We looked at two ways.

The first is to make `PullUpCorrelatedExpr` implement the dependent join approach.
The two algorithms move in opposite directions: the helper moves predicates up and out of the subquery, and the new rule pushes $D$ down into it.
For each operator, the two do different things:

- for the count bug, the helper evaluates expressions on an empty batch and patches the result, where the new rule left-joins the aggregate grouped by the bindings, or $D$ when substitution doesn't remove it, and fills in each aggregate's value on empty input;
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
The existing rules keep the subqueries they handle well, and the new rule takes the rest.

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
2. **Sharing $L$.** Whether a shape-based choice between materializing $L$ and evaluating it twice is enough, or whether the choice needs statistics, which only physical plans have. The cost of `MaterializedCte` against evaluating $L$ twice is unmeasured. DuckDB 2.0.1 materializes $L$ by default, as the rule does when it doesn't evaluate $L$ twice, and builds $D$ as a `GROUP BY` over the materialized $L$. Before version 2.0, DuckDB's `DELIM_JOIN` computed $D$ while it built the hash table for $L$.
3. **Single join.** Whether to wait for [#28577](https://github.com/apache/datafusion/pull/28577) or use an aggregate that raises an error on a second value, as jayzhan211's prototype does.
4. **Promotion of the node.** Whether the node becomes a public variant later. That would be a separate decision.
5. **One rule or two.** alamb suggested translating subqueries and removing dependent joins in two passes. In this proposal both happen in one rule, so the node never leaves it. Two passes would let other rules run between them, but those rules would see an extension node they can't look into.
6. **Order of the optimizer rules.** The plan depends on how far other rules have simplified the subquery when a decorrelation rule first matches it. No later rule removes $D$ once the rule has built it, so deciding early locks in the plan; the existing rules decide late, by declining and retrying in a later pass, and [#28407](https://github.com/apache/datafusion/issues/28407) is the price of that. Placing the rule after `EliminateOuterJoin` instead of directly after `DecorrelateLateralJoin` gave `main`'s plan for an `EXISTS` over a left join that `EliminateOuterJoin` turns into an inner join, and changed no other plan in the tests or in TPC-H, but it doesn't remove the dependence. The question is whether decorrelation belongs in the general pass loop, or in a phase of its own that runs once the simplification rules have reached a fixed point.
7. **Errors in $R$ without $D$.** After the pull-up, $R$ is evaluated for all of its rows, not only those that some binding selects, so an expression in $R$ can raise an error that the original query doesn't raise. Substitution has the same effect below the equality it uses. The existing rules do the same. [#28313](https://github.com/apache/datafusion/pull/28313) moves only predicates that it can show raise no error. Whether that is acceptable, or whether the pull-up and substitution must leave alone expressions that can raise errors, is open.
8. **Sharing $D$ between dependent joins over the same input.** Each dependent join computes its own $D$, so several subqueries over one $L$ compute several `DISTINCT`s over the same values, and every dependent join after the first gets an $L$ that isn't a plain scan, which the rule materializes. When they read the same bindings, one aggregate could give all their domains, but the rule removes dependent joins one at a time and would have to find the ones over the same input first.
9. **How robust the shortcuts are.** The pull-up, substitution, the direct join and the shortcuts for existence each give the rows of the push-down through $D$ only under conditions. The rule states most of those conditions once, in one fact per operator kind (see "Pull-up and substitution"), where `PullUpCorrelatedExpr` needs a check per operator and predicate shape. Fewer conditions are still conditions that can be wrong. A version of the rule moved a predicate that reads only bindings above an aggregate without `GROUP BY`: the predicate reads no column, so it passed the check that it reads only grouping columns, and the aggregate lost the row it returns on empty input. jayzhan211's fuzzer didn't find that. The push-down through $D$ is the reference the shortcuts must match, so a test mode that turns them off could compare the rows of every test query with and without them. Whether such a check is enough, or whether the shortcuts should be fewer, or move to a separate rule that removes $D$ after the fact, as DuckDB's `Deliminator` does with markers in the plan, is open.

## References

- Thomas Neumann and Alfons Kemper. "Unnesting Arbitrary Queries." BTW 2015, pp. 383–402. §3.1 simple unnesting, §3.2 general unnesting.
- Thomas Neumann, Viktor Leis and Alfons Kemper. "The Complete Story of Joins (in HyPer)." BTW 2017. §3.3 mark join, §3.4 translating SQL.
- Thomas Neumann. "Improving Unnesting of Complex Queries." BTW 2025, pp. 25–47. §2.1 problem statement, §3.2 eliminating dependent joins, §3.3 unnesting rules, §4.4 `ORDER BY LIMIT`.
- Thomas Neumann. "A Formalization of Top-Down Unnesting." 2024. Theorem 4.1 a binding relation may be a superset, Lemma 4.2 substitution, §5 proving top-down unnesting.
- apache/datafusion: [#5492](https://github.com/apache/datafusion/issues/5492), [#21555](https://github.com/apache/datafusion/pull/21555), [#28313](https://github.com/apache/datafusion/pull/28313), [#28577](https://github.com/apache/datafusion/pull/28577), [#28663](https://github.com/apache/datafusion/pull/28663), [#28666](https://github.com/apache/datafusion/issues/28666), [#28761](https://github.com/apache/datafusion/pull/28761); the decline PRs [#28826](https://github.com/apache/datafusion/pull/28826), [#28828](https://github.com/apache/datafusion/pull/28828), [#28829](https://github.com/apache/datafusion/pull/28829), [#28830](https://github.com/apache/datafusion/pull/28830), [#28831](https://github.com/apache/datafusion/pull/28831).
- DuckDB 2.0.1: `src/planner/subquery/flatten_dependent_join.cpp`, `src/planner/subquery/delim_join_cte_rewriter.cpp`, `src/planner/binder/query_node/plan_subquery.cpp`.

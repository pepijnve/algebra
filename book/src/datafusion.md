# Back to DataFusion

Everything in this book maps onto DataFusion's `LogicalPlan`.
The `cod` library is an unoptimised, row-at-a-time `LogicalPlan` and `ExecutionPlan` rolled into one, and the algebra is shorthand for both.

| Algebra                                    | cod                      | DataFusion                                                                                                              |
|--------------------------------------------|--------------------------|-------------------------------------------------------------------------------------------------------------------------|
| $T$                                        | `Rel = Rc<dyn Relation>` | `LogicalPlan`                                                                                                           |
| $A(T)$                                     | `attrs()`                | `schema()`                                                                                                              |
| $F(T)$                                     | `free()`                 | `Expr::OuterReferenceColumn`, collected by `all_out_ref_exprs()`                                                        |
| table                                      | `Scan`                   | `TableScan`                                                                                                             |
| $\rho$                                     | `Rename`                 | `SubqueryAlias`                                                                                                         |
| $\sigma$                                   | `Select`                 | `Filter`                                                                                                                |
| $\chi, \Pi$                                | `Map`, `Project`         | `Projection` (one node does both jobs)                                                                                  |
| $\Pi^{\mathrm{set}}$                       | `set_project`            | `Distinct`, or `Aggregate` with only group keys                                                                         |
| $\Gamma$                                   | `GroupBy`                | `Aggregate`                                                                                                             |
| $\bowtie \ltimes \antijoin \leftouterjoin$ | `JoinKind`               | `JoinType::Inner`, `LeftSemi`, `LeftAnti`, `Left`                                                                       |
| mark join                                  | not yet                  | `JoinType::LeftMark`, whose docs cite the 2017 HyPer paper [[Neumann et al. 2017](bibliography.md#ref-neumann2017)]     |
| natural $D$, IS semantics                  | `Join::natural`          | `Join` with `null_equality: NullEquality::NullEqualsNull`                                                               |
| $\bowtie^{\mathrm{dep}}$                   | `DependentJoin`          | **no plan node**: subqueries live inside expressions (`Expr::Exists`, `InSubquery`, `ScalarSubquery`) and lateral joins |

## DataFusion today does simple unnesting

DataFusion's decorrelation rules (`DecorrelatePredicateSubquery`, `ScalarSubqueryToJoin` and `DecorrelateLateralJoin`) are built on `PullUpCorrelatedExpr`.
Its doc comment says that it pulls up "the correlated expressions (contains outer reference columns) from the inner subquery's 'Filter'", and adds the needed columns to the subquery's projection or aggregate so they can become join keys.
It also has dedicated handling for the count bug.
In this book's terms, that's predicate pull-up from chapter 13, plus a special case for the $\Gamma_{\emptyset}$ problem from chapter 14.

Pull-up with count-bug handling covers the common cases.
It can't cover correlations that aren't a filter the rule can lift: a correlation below an operator the pull-up can't cross, or one that can't become a join key.
Those need $D$.
This description comes from reading [decorrelate.rs](https://github.com/apache/datafusion/blob/main/datafusion/optimizer/src/decorrelate.rs) on the current main branch [[DataFusion](bibliography.md#ref-datafusion)], not from testing specific queries.

<!-- REVIEW: Motivation: for DataFusion developers, a real query that DataFusion cannot decorrelate today, or plans badly, would be the strongest hook.
Run the chapter 15 query and a few variants in datafusion-cli and quote the EXPLAIN output or the error here, or in chapter 1.
The claims in this chapter were checked against the main branch in December 2026 and are accurate. -->

## What general unnesting would need

1. **Make the dependency explicit.**
   A `DependentJoin` plan node, so that "evaluate per outer row" is a node that rules can match, instead of an expression hidden inside a `Filter` or `Projection`.
   HyPer translates every subquery this way, as chapter 12 described.
2. **Know each node's free variables.**
   The equivalent of `free()` for every node.
   Outer reference columns already mark them, and `all_out_ref_exprs()` is most of the way there.
3. **One push-down rule per operator.**
   The table from chapter 14, written against `LogicalPlan` variants instead of the structs in `cod`.
   Each one is a few lines in `cod`.
4. **Join on $D$ with IS semantics.**
   Already supported through `NullEqualsNull`.

<!-- REVIEW: Style: the list items above open with fragments ("A DependentJoin plan node, so that ...", "The equivalent of free() for every node."). -->

In the `cod` library each step is small.
In DataFusion they're bigger, because real plans have more node types and richer expressions.
The size of the code was never the hard part, though.
The hard part is knowing which rewrites are correct.
The introduction started with a rewrite from `IN` to a join that looked routine.
Its `DISTINCT` fix returned the correct answer on the example tables, but was incorrect in general: a second student called Ann broke it.
SQL gave no hint of either mistake.
The algebra turns a rewrite into a chain of steps, each justified by a law, and the law's condition says when the step is allowed.
In DataFusion, those conditions can be checked with `schema()` and outer references.

# DataFusion

Each operator in this book has a counterpart in DataFusion's `LogicalPlan`, except the dependent join.
`cod` plays the part of both `LogicalPlan` and `ExecutionPlan`: an expression describes a query, and it also evaluates it, one row at a time and without optimisation.
The table maps the algebra and `cod` to DataFusion:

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
| mark join                                  | `JoinKind::Mark`         | `JoinType::LeftMark`, whose docs cite the 2017 HyPer paper [[Neumann et al. 2017](bibliography.md#ref-neumann2017)]     |
| natural $D$, IS semantics                  | `Join::natural`          | `Join` with `null_equality: NullEquality::NullEqualsNull`                                                               |
| $\bowtie^{\mathrm{dep}}$                   | `DependentJoin`          | **no plan node**: subqueries live inside expressions (`Expr::Exists`, `InSubquery`, `ScalarSubquery`) and lateral joins |

## Decorrelation in DataFusion

DataFusion's decorrelation rules (`DecorrelatePredicateSubquery`, `ScalarSubqueryToJoin` and `DecorrelateLateralJoin`) are built on `PullUpCorrelatedExpr`.
Its doc comment says that it pulls up "the correlated expressions(contains outer reference columns) from the inner subquery's 'Filter'", and adds the needed columns to the subquery's projection or aggregate so they can become join keys.
It also has dedicated handling for the count bug.
In this book's terms, that's predicate pull-up from [chapter 13](simple-unnesting.md), plus a special case for the count bug from [chapter 14](general-unnesting.md).

Pull-up with count-bug handling covers the common cases.
It can't unnest a correlation that the rule can't lift as a filter.
That's the case for a correlation below an operator that pull-up can't cross, or one that can't become a join key.
Those need the domain $D$.
This description comes from reading [decorrelate.rs](https://github.com/apache/datafusion/blob/main/datafusion/optimizer/src/decorrelate.rs) on the current main branch [[DataFusion](bibliography.md#ref-datafusion)], not from testing specific queries.

<!-- REVIEW: Motivation: for DataFusion developers, a real query that DataFusion cannot decorrelate today, or plans badly, would be the strongest hook.
Run the chapter 16 query and a few variants in datafusion-cli and quote the EXPLAIN output or the error here, or in chapter 1.
The claims in this chapter were checked against the main branch in December 2026 and are accurate. -->

## Unnesting with a domain in DataFusion

The laws of [chapters 14](general-unnesting.md) to [16](nesting-deeper.md) would need four things in DataFusion:

1. A plan node for the dependent join.
   With it, "evaluate per outer row" is a node that rules can match, rather than an expression inside a `Filter` or `Projection`.
   HyPer translates every subquery into a dependent join, as [chapter 12](subqueries.md) described.
2. The free variables of every node, as `free()` gives them in `cod`.
   Outer reference columns already mark them, and `all_out_ref_exprs()` collects them.
3. One push-down rule for each operator.
   These are the laws from [chapters 14](general-unnesting.md) to [16](nesting-deeper.md), written against the variants of `LogicalPlan` instead of the structs in `cod`.
   In `cod`, each one takes a few lines.
4. A join on $D$ with IS semantics.
   DataFusion already supports that, with `NullEqualsNull`.

In `cod`, each of these steps is small.
In DataFusion, they're bigger, because real plans have more node types and richer expressions.
The size of the code was never the hard part, though.
The hard part is knowing which rewrites are correct.
The introduction started with a rewrite from `IN` to a join that looked routine.
Its `DISTINCT` fix returned the correct answer on the example tables, but was incorrect in general: a second student called Ann broke it.
SQL gave no hint of either mistake.
The algebra turns a rewrite into a chain of steps, each justified by a law, and the law's condition says when the step is allowed.
In DataFusion, those conditions can be checked with `schema()` and outer references.

# Simple unnesting

[Chapter 12](subqueries.md) wrote the `EXISTS` query as a dependent join, $\mathrm{students} \ltimes^{\mathrm{dep}} \sigma_{\mathrm{e.sid} = \mathrm{s.id}}(\mathrm{exams})$.
Evaluated as defined, it runs the selection on `exams` once for every student.
The `IN` query from [chapter 11](more-joins.md) asks the same question with a regular semi join, $\mathrm{students} \ltimes_{\mathrm{s.id} = \mathrm{e.sid}} \mathrm{exams}$, which reads `exams` once.
The difference is where the comparison of `e.sid` and `s.id` sits: in a filter inside the right side, or in the join's predicate.
This chapter gives the two laws that move it from one place to the other, and so turn a dependent join into a regular one.
That's called *unnesting*.
After it, the optimizer can choose a join algorithm, such as a hash join, and apply the join laws of [chapter 8](joins.md).

## Dependent joins that don't depend

A dependent join evaluates its right side once for every left row, with that row's attributes in scope.
If the right side doesn't read any of them, every evaluation gives the same rows:

<div class="law"><span class="lname">trivial dependent join</span><span class="lf">$L \bowtie^{\mathrm{dep}}_{p} R \equiv L \bowtie_{p} R$</span><span class="cond">if $A(L) \cap F(R) = \emptyset$</span></div>

The condition says that none of $R$'s free variables is an attribute of $L$.
Then $R(l)$, the right side evaluated for $l$, is the same bag as $R$ for every $l$.
The two definitions differ only in $R(l)$ versus $R$, so each left row has the same matches on both sides, and the same output.
The law holds for every kind of join from [chapter 11](more-joins.md), because each kind is defined by the matches of $l$.

The law also works in the other direction, but nothing gains from that: a regular join evaluates its right side once.

## Pulling a predicate up

The `EXISTS` query doesn't meet the condition yet, because the selection reads `s.id`.
The selection does nothing but filter the right rows, though, and a join's predicate filters pairs in the same way.
Moving the filter into the predicate leaves a right side that no longer reads the left side:

<div class="law"><span class="lname">predicate pull-up</span><span class="lf">$L \bowtie^{\mathrm{dep}}_{p} \sigma_{q}(R) \equiv L \bowtie_{p \land q} R$</span><span class="cond">if $A(L) \cap F(R) = \emptyset$</span></div>

The condition applies to $R$, the right side without its filter.
The filter $q$ may read attributes of $L$, but nothing else in the right side may.

Count matches.
On the left, the matches of $l$ are the rows $r$ of $\sigma_{q}(R)(l)$ for which $p(l \circ r)$ holds.
Those are the rows of $R(l)$ for which $q$ and $p$ both hold, where $q$ reads its outer attributes from $l$.
By the condition, $R(l)$ is $R$.
On the right, the matches of $l$ are the rows of $R$ for which $p \land q$ holds on $l \circ r$, which are the same rows.
Each kind of join from [chapter 11](more-joins.md) decides its output from the matches alone, so the law holds for every kind.

Follow Cid in the `EXISTS` query, where $p$ is true and $q$ is $\mathrm{e.sid} = \mathrm{s.id}$.
On the left, $\sigma_{q}(\mathrm{exams})$ for Cid keeps the exams with `e.sid = 3`, of which there are none, so the semi join drops him.
On the right, no pair of Cid with an exam satisfies $\mathrm{e.sid} = \mathrm{s.id}$, so the semi join drops him too.

## Example

In `cod`, `decorrelate` applies the laws of this chapter, and of the next ones, to a whole expression.
It returns an equivalent expression without dependent joins, which `contains_dependent_join` checks.
For the `EXISTS` query, one application of predicate pull-up is enough:

<div class="ba">
<div><div class="lab">Before</div><div class="f">$\mathrm{students} \ltimes^{\mathrm{dep}} \sigma_{\mathrm{e.sid} = \mathrm{s.id}}(\mathrm{exams})$</div></div>
<div class="arrow" aria-hidden="true">≡</div>
<div><div class="lab">After</div><div class="f">$\mathrm{students} \ltimes_{\mathrm{e.sid} = \mathrm{s.id}} \mathrm{exams}$</div></div>
</div>

```rust
let body = select(exams(), col("e.sid").eq(col("s.id")));
let nested = dep_semi_join(students(), body, Expr::always());
let flat = decorrelate(&nested);
assert!(!contains_dependent_join(&flat));
assert_equivalent(&nested, &flat);
```

The result is the `IN` query from [chapter 11](more-joins.md), with the two sides of the comparison swapped.
The same step unnests `NOT EXISTS`, the anti join.
`SELECT s.name FROM students s WHERE NOT EXISTS (SELECT * FROM exams e WHERE e.sid = s.id)` becomes $\mathrm{students} \antijoin_{\mathrm{e.sid} = \mathrm{s.id}} \mathrm{exams}$.
A test checks that both versions return Cid and Dee.

## In Rust

Pull-up walks down the right side through selections and inner joins, and collects the predicates that read attributes of the left side.
Moving a filter up through a selection is filters merge from [chapter 5](selection.md).
Moving it up through an inner join is filter pushdown from [chapter 8](joins.md), read from right to left.
At any other operator, the walk stops, because moving a filter past it could change the result.
`unnest_dependent_join` then checks the condition of the law and builds a regular join of the same kind:

```rust
pub fn unnest_dependent_join(dj: &DependentJoin) -> Rel {
    let outer = dj.left.attrs();                     // A(L)

    // 1. Simple unnesting: lift correlated filters into the join predicate.
    let (right, lifted) = pull_up_predicates(&dj.right, &outer);
    let pred = lifted.into_iter().fold(dj.pred.clone(), and_simplified);
    if !depends_on(&right, &outer) {                 // A(L) ∩ F(R) = ∅
        return join_with(dj.kind.clone(), dj.left.clone(), right, pred, ...);
    }

    // 2. General unnesting: the next chapters.
    // ...
}
```

`pull_up_predicates` returns the right side without the lifted filters, and the filters.
`and_simplified(p, q)` builds $p \land q$, and drops a $p$ that is the predicate true, so the result reads $\mathrm{e.sid} = \mathrm{s.id}$ rather than $\mathrm{true} \land \mathrm{e.sid} = \mathrm{s.id}$.
`depends_on(t, attrs)` checks whether $F(t)$ overlaps `attrs`.
`join_with` builds a regular join of a given kind, and the `...` stands for an argument that the next chapters need.

## Correlation below an aggregate

Pull-up stops at operators other than selections and inner joins.
The introduction's `count(*)` query has its correlation below one:

```sql
SELECT s.name FROM students s
WHERE (SELECT count(*) FROM exams e WHERE e.sid = s.id) = 0
```

In the algebra, the subquery is $\Gamma_{\emptyset; n:\mathrm{count}(\text{*})}(\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(\mathrm{exams}))$, grouping without grouping attributes from [chapter 10](grouping.md).
The filter `e.sid = s.id` sits below the $\Gamma$.
The count needs it there, so that it counts only the current student's exams.
Above the $\Gamma$, there is no `e.sid` left to compare, and the filter would come after the count had already counted every exam in the table.
Predicate pull-up can't unnest this query.
The next chapter introduces a more general technique that can.

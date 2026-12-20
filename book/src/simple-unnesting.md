# Simple unnesting

Removing a dependent join starts with the easiest case.
If the right side doesn't actually read anything from the left side, evaluating it once per left row gives the same rows every time, so a regular join gives the same result.

<div class="law"><span class="lname">trivial dependent join</span><span class="lf">$L \bowtie^{\mathrm{dep}}_{p} R \equiv L \bowtie_{p} R$</span><span class="cond">if $A(L) \cap F(R) = \emptyset$</span></div>

Most real correlations are a simple filter, like `WHERE e.sid = s.id`.
Pull that filter out of the right side and into the join predicate.
Then the right side no longer reads the left side, and the trivial dependent join law applies:

<div class="law"><span class="lname">predicate pull-up</span><span class="lf">$L \bowtie^{\mathrm{dep}}_{p} \sigma_{q}(R) \equiv L \bowtie_{p \land q} R$</span><span class="cond">if $A(L) \cap F(R) = \emptyset$</span></div>

The condition applies to $R$, the right side without its filter: once $q$ has moved into the join predicate, $R$ must not read anything from $L$.
Predicate pull-up holds for every join kind, because a predicate on the join and a filter inside the right side decide the same thing: which right rows count as matches.
Here's the `EXISTS` query from the previous chapter, rewritten in one step.
In the library, `decorrelate` applies the laws from this chapter and the next to a whole expression, and `explain_short` is a compact variant of `explain` that only shows $F$ where it isn't empty:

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

<div class="code out">
<div class="lab">explain_short(&amp;flat)</div>

```text
⋉[e.sid = s.id]
  scan s
  scan e
```

</div>

<!-- REVIEW: Unexplained helpers: contains_dependent_join here, and and_simplified in the next snippet, appear without an explanation. -->

## In Rust

Pull-up walks down the right side through selections and inner joins, collecting the predicates that read attributes of the left side.
It stops at any other operator, because filters can only move freely through selections and inner joins (filter pushdown from chapter 9, used in reverse).
Afterwards, if the right side's free variables no longer overlap the left side's attributes, the dependent join becomes a regular join.
In the code, `depends_on(t, attrs)` checks whether $F(t)$ overlaps `attrs`, and `join_with` builds a regular join of the given kind.

```rust
pub fn unnest_dependent_join(dj: &DependentJoin) -> Rel {
    let outer = dj.left.attrs();

    // 1. Simple unnesting: lift correlated filters into the join predicate.
    let (right, lifted) = pull_up_predicates(&dj.right, &outer);
    let pred = lifted.into_iter().fold(dj.pred.clone(), and_simplified);
    if !depends_on(&right, &outer) {                 // A(L) ∩ F(R) = ∅ ?
        return join_with(dj.kind, dj.left.clone(), right, pred, dj.natural.clone());
    }

    // 2. General unnesting: next chapter.
    // ...
}
```

## Where it stops working

Pull-up can't move a filter past an operator that would change its meaning.
The usual blocker is an aggregate:

```sql
SELECT s.name FROM students s
WHERE (SELECT count(*) FROM exams e WHERE e.sid = s.id) = 0
```

The filter `e.sid = s.id` sits *under* `count(*)`.
The aggregate needs the filter applied first, so that it counts only this student's exams.
Moved above the aggregate, the filter would run after `count(*)` had already counted every exam in the table.
Decorrelation based only on pull-up has to give up on a query like this one.
Neumann's general unnesting, in the next chapter, handles every remaining case.

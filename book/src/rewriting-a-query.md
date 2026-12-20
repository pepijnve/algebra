# Rewriting a query step by step

<!-- REVIEW: Placeholder chapter.
The example and the derivation are a first sketch to show where the book makes its case for the algebra.
The prose, the choice of example and the placement after chapter 9 still need a review. -->

Chapter 2 simplified an integer expression with a chain of small rewrites, naming the rule behind every line.
This chapter does the same for a query.
It uses only the operators and laws from chapters 6 to 9, and every line of the chain is checked by a test.

## The query

The example finds the names of CS students who got a grade below 3.
The SQL lists both tables in `FROM` and puts every condition in `WHERE`:

<div class="tri">
<figure>
<figcaption>SQL</figcaption>

```sql
SELECT s.name
FROM students s, exams e
WHERE s.id = e.sid
  AND s.major = 'CS'
  AND e.grade < 3
```

</figure>
<figure class="alg">
<figcaption>Algebra</figcaption>

<div class="f">$\Pi_{\mathrm{s.name}}(\sigma_{\mathrm{s.id} = \mathrm{e.sid} \land \mathrm{s.major} = \str{CS} \land \mathrm{e.grade} < 3}(\mathrm{students} \times \mathrm{exams}))$</div>

</figure>
<figure>
<figcaption>Rust</figcaption>

```rust
project(
    select(join(students(), exams(), Expr::always()),
           on.and(cs).and(good)),
    attrs(&["s.name"]))
```

</figure>
</div>

The algebra reads the SQL literally.
Two tables in `FROM` are a cross product $\times$, which chapter 9 defined as a join with the predicate true.
The `WHERE` clause is one selection on top of it, and the `SELECT` list is a projection.
In the Rust column, `on`, `cs` and `good` are the three predicates, defined in the test further down.
`Expr::always()` is the predicate true.

Read literally, the expression pairs every student with every exam: 4 × 6 = 24 pairs.
Only then does it filter them.

## Two more laws

The chain needs two laws that chapter 9 didn't state.
Both follow from laws and definitions already in the book.

<div class="law"><span class="lname">filter pushdown, right side</span><span class="lf">$\sigma_{p}(L \bowtie_{q} R) \equiv L \bowtie_{q} \sigma_{p}(R)$</span><span class="cond">if $p$ reads only $A(R)$</span></div>

The filter pushdown law from chapter 9 only covers the left side.
Commutativity turns the right side into the left side, so applying commutativity, then filter pushdown, then commutativity again gives the same law for the right side.

<div class="law"><span class="lname">filter into join</span><span class="lf">$\sigma_{p}(L \bowtie_{q} R) \equiv L \bowtie_{p \land q} R$</span></div>

By the definition of the join, a pair $l \circ r$ is in $L \bowtie_{q} R$ when $q$ holds.
The filter then keeps it when $p$ holds as well.
That's the same as one join that keeps a pair when $p \land q$ holds.
For a cross product, $q$ is true, and $p \land \mathrm{true}$ is just $p$.

## The rewrite

Each line below is equivalent to the line above it, by the law named next to it:

<div class="ladder long">
<ol class="equiv">
<li><span class="ex">$\Pi_{\mathrm{s.name}}(\sigma_{\mathrm{s.id} = \mathrm{e.sid} \land \mathrm{s.major} = \str{CS} \land \mathrm{e.grade} < 3}(\mathrm{students} \times \mathrm{exams}))$</span><span class="why">start: the SQL read literally</span></li>
<li><span class="ex">$\Pi_{\mathrm{s.name}}(\sigma_{\mathrm{s.id} = \mathrm{e.sid}}(\sigma_{\mathrm{s.major} = \str{CS}}(\sigma_{\mathrm{e.grade} < 3}(\mathrm{students} \times \mathrm{exams}))))$</span><span class="why">filters merge (chapter 6), read from right to left</span></li>
<li><span class="ex">$\Pi_{\mathrm{s.name}}(\sigma_{\mathrm{s.id} = \mathrm{e.sid}}(\sigma_{\mathrm{s.major} = \str{CS}}(\mathrm{students} \times \sigma_{\mathrm{e.grade} < 3}(\mathrm{exams}))))$</span><span class="why">filter pushdown, right side: e.grade &lt; 3 reads only A(exams)</span></li>
<li><span class="ex">$\Pi_{\mathrm{s.name}}(\sigma_{\mathrm{s.id} = \mathrm{e.sid}}(\sigma_{\mathrm{s.major} = \str{CS}}(\mathrm{students}) \times \sigma_{\mathrm{e.grade} < 3}(\mathrm{exams})))$</span><span class="why">filter pushdown (chapter 9): s.major = 'CS' reads only A(students)</span></li>
<li><span class="ex">$\Pi_{\mathrm{s.name}}(\sigma_{\mathrm{s.major} = \str{CS}}(\mathrm{students}) \bowtie_{\mathrm{s.id} = \mathrm{e.sid}} \sigma_{\mathrm{e.grade} < 3}(\mathrm{exams}))$</span><span class="why">filter into join</span></li>
</ol>
</div>

Every step looks at one small part of the expression and checks one condition.
Steps 3 and 4 only ask which attributes a predicate reads, and `attrs()` answers that.

The last line does much less work than the first.
It filters each table first: two CS students (Ann and Dee) and three exams with a grade below 3.
The join then looks at 2 × 3 = 6 pairs instead of 24.
Its predicate is an equality between a left and a right attribute, which is what a hash join needs.
`cod` always uses nested loops, but a query engine can use a hash join here.

The result is the same on both ends: `[s.name: 'Ann']` twice.
Ann's duplicate DB exam produces two rows, and $\Pi$ keeps both.

## Checking every step

The test builds every line of the chain and checks each one against the next with `assert_equivalent` from chapter 6:

```rust
let on = col("s.id").eq(col("e.sid"));
let cs = col("s.major").eq(lit("CS"));
let good = col("e.grade").lt(lit(3));
let name = attrs(&["s.name"]);
let cross = |l: Rel, r: Rel| join(l, r, Expr::always());   // L × R

let steps = [
    // start: the SQL read literally
    project(select(cross(students(), exams()),
                   on.clone().and(cs.clone()).and(good.clone())), name.clone()),
    // filters merge
    project(select(select(select(cross(students(), exams()), good.clone()),
                          cs.clone()), on.clone()), name.clone()),
    // filter pushdown, right side
    project(select(select(cross(students(), select(exams(), good.clone())),
                          cs.clone()), on.clone()), name.clone()),
    // filter pushdown, left side
    project(select(cross(select(students(), cs.clone()), select(exams(), good.clone())),
                   on.clone()), name.clone()),
    // filter into join
    project(join(select(students(), cs.clone()), select(exams(), good.clone()), on.clone()),
            name.clone()),
];
for pair in steps.windows(2) {
    assert_equivalent(&pair[0], &pair[1]);
}
```

<!-- REVIEW: Ideas for the full chapter: add a projection pushdown step, so the join only carries s.id, s.name and e.sid.
Show the plan as an explain tree before and after, next to the ladder.
Consider a second chain where a law's condition fails, such as pushing a filter on e.grade into the students side, to mirror the x ≠ 0 example from chapter 2. -->

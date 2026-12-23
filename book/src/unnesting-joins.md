# Unnesting through joins

The subquery of [chapter 14](general-unnesting.md) read one table.
A subquery can also join tables, and the domain then has to pass through the join.
In the next query, the subquery joins `exams` with itself to count, for each student, how often another exam in the same course got a better grade:

```sql
SELECT s.name,
       (SELECT count(*)
        FROM exams e JOIN exams e2
          ON e2.course = e.course AND e2.grade > e.grade
        WHERE e.sid = s.id) AS n
FROM students s
```

Ann's first DB attempt, with grade 4, is beaten by her second attempt, with grade 8, and by Bob's DB exam, with grade 9.
Her second attempt is beaten by Bob's DB exam.
Her OS exam has no other exam in OS.
Bob's AI exam, with grade 4, is beaten by the AI exam without a student id, with grade 7.
The query returns 3 for Ann, 1 for Bob and 0 for Cid and Dee.

In the algebra, the filter on `e.sid` reads only attributes of `e` and `s`, so filter pushdown from [chapter 8](joins.md) can move it into the left side of the join.
The subquery is then a join of a correlated left side with `exams` under the name `e2`:

{{#include diagrams/beaten.svg}}

Write $p$ for the join predicate $\mathrm{e2.course} = \mathrm{e.course} \land \mathrm{e2.grade} > \mathrm{e.grade}$.
Introduce the domain and the aggregate below D law from [chapter 14](general-unnesting.md) bring the dependent join down to $D \bowtie^{\mathrm{dep}} (\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(\mathrm{exams}) \bowtie_{p} \rho_{\mathrm{e2}}(\mathrm{exams}))$.
None of the laws from [chapter 14](general-unnesting.md) applies to a join.

## Joins with one dependent side

Only the left side of the join reads `s.id`.
The right side, $\rho_{\mathrm{e2}}(\mathrm{exams})$, gives the same rows for every value of $D$, so $D$ only needs to go into the left side:

<div class="law"><span class="lname">join, left side dependent</span><span class="lf">$D \bowtie^{\mathrm{dep}} (T_{1} \bowtie_{p} T_{2}) \equiv (D \bowtie^{\mathrm{dep}} T_{1}) \bowtie_{p} T_{2}$</span><span class="cond">if $F(T_{2}) \cap A(D) = \emptyset$</span></div>

Count copies.
On the left, $(T_{1} \bowtie_{p} T_{2})(d)$ is $T_{1}(d) \bowtie_{p} T_{2}(d)$, and $T_{2}(d)$ is $T_{2}$ by the condition.
Each output row $d \circ t_{1} \circ t_{2}$ has $m_{T_{1}(d)}(t_{1}) \cdot m_{T_{2}}(t_{2})$ copies, if $p$ holds.
On the right, $D \bowtie^{\mathrm{dep}} T_{1}$ has $m_{T_{1}(d)}(t_{1})$ copies of $d \circ t_{1}$, and the join multiplies that by $m_{T_{2}}(t_{2})$.
The predicate $p$ reads the same values on both sides.

The condition is what keeps the right side evaluable.
If $T_{2}$ read `s.id`, it would be a right side that reads an attribute of the left side, which a regular join can't evaluate, as [chapter 12](subqueries.md) showed.
The mirrored law, with $D$ going into the right side, holds when $T_{1}$ doesn't read $D$.

A test checks the law on the query's subquery.
After it, the trivial dependent join and filter below D laws from [chapter 14](general-unnesting.md) finish the rewrite:

{{#include diagrams/beaten-decorrelated.svg}}

## Joins with two dependent sides

A subquery can read the outer row on both sides of a join.
This one pairs a student's exams with their own exams that got a better grade:

<div class="f">$\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(\mathrm{exams}) \bowtie_{\mathrm{e2.grade} > \mathrm{e.grade}} \sigma_{\mathrm{e2.sid} = \mathrm{s.id}}(\rho_{\mathrm{e2}}(\mathrm{exams}))$</div>

For Ann, her first DB attempt, with grade 4, pairs with her second attempt, with grade 8, and with her OS exam, with grade 6.
Her OS exam pairs with her second DB attempt.
For Bob, his AI exam pairs with his DB exam.
Neither side gives the same rows for every value of $D$, so $D$ has to go into both.
The two sides then have to be joined on $D$ as well, so that each row of one side only pairs with rows of the other side for the same value:

<div class="law"><span class="lname">join, both sides dependent</span><span class="lf">$D \bowtie^{\mathrm{dep}} (T_{1} \bowtie_{p} T_{2}) \equiv (D \bowtie^{\mathrm{dep}} T_{1}) \bowtie_{p \land \mathrm{natural}\ D} (D \bowtie^{\mathrm{dep}} T_{2})$</span></div>

Without $\mathrm{natural}\ D$, Ann's OS exam would also pair with Bob's DB exam, which got a better grade too.

This law needs $D$ to be a set, more than introduce the domain does.
Count copies for a value $d$ that appears $k$ times in $D$.
On the left, each output row $d \circ t_{1} \circ t_{2}$ comes from one copy of $d$, so it appears $k$ times.
On the right, $D \bowtie^{\mathrm{dep}} T_{1}$ has $k$ copies of each $d \circ t_{1}$, and $D \bowtie^{\mathrm{dep}} T_{2}$ has $k$ copies of each $d \circ t_{2}$.
The join pairs every copy with every copy, which gives $k \cdot k$.
The two sides agree only for $k = 1$.
A test with Ann's id twice in $D$ gets six rows for her three pairs on the left, and twelve on the right.
Introduce the domain from [chapter 14](general-unnesting.md) always builds $D$ with $\Pi^{\mathrm{set}}$, so $k$ is 1.

## Other kinds of join

A semi join, anti join or left outer join outputs its left rows, kept, dropped or padded by their matches.
The attributes of $D$ have to be in its output, so $D$ always goes into the left side, even when only the right side reads it.
When the right side reads $D$ too, it goes into both, as for the inner join:

<div class="law"><span class="lname">other joins</span><span class="lf">$D \bowtie^{\mathrm{dep}} (T_{1} \ltimes_{p} T_{2}) \equiv (D \bowtie^{\mathrm{dep}} T_{1}) \ltimes_{p \land \mathrm{natural}\ D} (D \bowtie^{\mathrm{dep}} T_{2})$</span></div>

The same law holds with $\antijoin$ or $\leftouterjoin$ in place of $\ltimes$.
When $T_{2}$ doesn't read $D$, the law for a dependent left side holds for these kinds as well, even if $T_{1}$ doesn't read $D$ either.

## Operators on one input

The other operators with one input each need a law too.
A map computes its attribute from each row on its own, so it can run before or after the rows are paired with $D$:

<div class="law"><span class="lname">map below D</span><span class="lf">$D \bowtie^{\mathrm{dep}} \chi_{a:e}(T) \equiv \chi_{a:e}(D \bowtie^{\mathrm{dep}} T)$</span></div>

A projection has to keep the attributes of $D$.
Otherwise, the join on $\mathrm{natural}\ D$ above it, from introduce the domain, would have no attributes of $D$ to compare:

<div class="law"><span class="lname">projection below D</span><span class="lf">$D \bowtie^{\mathrm{dep}} \Pi_{A}(T) \equiv \Pi_{A \cup A(D)}(D \bowtie^{\mathrm{dep}} T)$</span></div>

The law holds for $\Pi^{\mathrm{set}}$ in the same way.
Each copy of $d \circ t$ on the right projects to $d \circ t.A$, one copy for each copy of $t$ in $T(d)$, as on the left.
For $\Pi^{\mathrm{set}}$, keeping $d$ in the projection makes it remove duplicates for each value of $D$ separately, as $\Pi^{\mathrm{set}}_{A}(T(d))$ does.

A grouping with grouping attributes has to form its groups for each value of $D$ separately, so it adds the attributes of $D$ to its grouping attributes:

<div class="law"><span class="lname">grouping below D</span><span class="lf">$D \bowtie^{\mathrm{dep}} \Gamma_{A; a:f}(T) \equiv \Gamma_{A \cup A(D); a:f}(D \bowtie^{\mathrm{dep}} T)$</span><span class="cond">if $A \neq \emptyset$</span></div>

A group on the right is a value $d$ together with a value $g$ of $A$, and holds the rows of $T(d)$ with $g$ in $A$, as the group $g$ of $\Gamma_{A; a:f}(T(d))$ does on the left.
With $A \neq \emptyset$, a value $d$ without rows gives no rows on either side, because a grouping with grouping attributes returns nothing for an empty input.
With $A = \emptyset$, the law is the incorrect rewrite from [chapter 14](general-unnesting.md), and the count bug: $\Gamma_{\emptyset}$ returns a row for an empty input.

The tests in `cod/tests/unnesting.rs` check each law of this chapter, for both kinds of projection and for every kind of join.

## In Rust

`push_down` continues with these laws, after the ones from [chapter 14](general-unnesting.md).
For a join, it checks which sides read $D$ with `depends_on`, and picks the law from the kind of join and the answer:

```rust
if let Some(j) = downcast::<Join>(t) {
    let (ld, rd) = (depends_on(&j.left, &da), depends_on(&j.right, &da));
    let both = || {
        // (D ⋈dep T1) ⋈_{p ∧ natural D} (D ⋈dep T2)
        let mut natural = j.natural.clone();
        natural.extend(da.iter().cloned());
        join_with(j.kind.clone(), push_down(d, &j.left),
                  push_down(d, &j.right), j.pred.clone(), natural)
    };
    return match (&j.kind, ld, rd) {
        // T1 ⋈_p (D ⋈dep T2)                   if F(T1) ∩ A(D) = ∅
        (JoinKind::Inner, false, true) => join_with(j.kind.clone(),
            j.left.clone(), push_down(d, &j.right), j.pred.clone(), ...),
        (JoinKind::Inner, true, true) => both(),
        // (D ⋈dep T1) ⋈_p T2                   if F(T2) ∩ A(D) = ∅
        (_, _, false) => join_with(j.kind.clone(),
            push_down(d, &j.left), j.right.clone(), j.pred.clone(), ...),
        // the other kinds, with a dependent right side
        (_, _, true) => both(),
    };
}
```

The case `(_, _, false)` covers every kind of join whose right side doesn't read $D$.
For an inner join, that includes a join whose predicate is the only part that reads $D$: $D$ goes into the left side, so the predicate finds the attributes of $D$ there.

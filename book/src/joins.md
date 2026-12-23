# Joins (⋈)

Selection, projection and map each read one table.
A question such as "which courses did each student take?" needs two: the names are in `students`, and the courses are in `exams`.
SQL combines the two tables with a `JOIN`.
The algebra does it with the *join*, which pairs every row of one table with every row of the other and keeps the pairs that satisfy a predicate.
Its symbol is $\bowtie$ (bowtie), with the predicate in the subscript.
You probably know joins well from SQL.
This chapter gives the join a precise definition, because every later law about joins rests on it.

## Example

In Rust, `join(left, right, predicate)` builds a join.
`students()` is the `students` table renamed to `s`, like `exams()` for `e`.

<div class="tri">
<figure>
<figcaption>SQL</figcaption>

```sql
SELECT *
FROM students s
JOIN exams e ON s.id = e.sid
```

</figure>
<figure class="alg">
<figcaption>Algebra</figcaption>

<div class="f">$\mathrm{students} \bowtie_{\mathrm{s.id} = \mathrm{e.sid}} \mathrm{exams}$</div>

</figure>
<figure>
<figcaption>Rust</figcaption>

```rust
join(students(), exams(), col("s.id").eq(col("e.sid")))
```

</figure>
</div>

<p class="tri-note">Five rows: Ann with each of her three exams, and Bob with each of his two.</p>

Cid has no exams, so no pair with Cid satisfies the predicate.
Dee's id is NULL, and so is the student id of the last exam.
Comparing them with `=` gives unknown, not true, as [chapter 5](selection.md) showed, so the join doesn't pair them either.

## Definition

Write $L \bowtie_{p} R$ for the join of $L$ and $R$ on the predicate $p$.
The result has the attributes of both sides, $A(L) \cup A(R)$.
The definition uses the form of set-builder notation with two sources from "[Set-builder notation](notation.md#set-builder-notation)" in chapter 3, and the tuple concatenation $\circ$ from [chapter 7](map.md):

<div class="law"><span class="lf">$L \bowtie_{p} R \coloneqq \{ l \circ r \mid l \in L, r \in R, p(l \circ r) \}$</span></div>

Read the formula as "every $l \circ r$, for each $l$ in $L$ and each $r$ in $R$, where $p$ holds".
Every table is renamed up front, as [chapter 4](relations.md) set up, so $L$ and $R$ never share an attribute name, and $l \circ r$ has every attribute of both.
Because $L$ and $R$ are bags, every copy of $l$ meets every copy of $r$.
A pair that satisfies $p$ therefore has $m_{L}(l) \cdot m_{R}(r)$ copies in the result.
In the example tables, every row has one copy, so every pair in the result has $1 \cdot 1 = 1$ copy.
A right side with duplicates multiplies them.
$\Pi_{\mathrm{e.sid}}(\mathrm{exams})$ from [chapter 6](projection.md) has `[e.sid: 1]` three times, so joining `students` with it on $\mathrm{s.id} = \mathrm{e.sid}$ gives Ann's pair $1 \cdot 3 = 3$ copies.

The join without a predicate, or with the predicate true, pairs every left row with every right row.
It's the *cross product* from [chapter 3](notation.md), applied to relations.
The algebra writes it $\times$:

<div class="law"><span class="lf">$L \times R \coloneqq L \bowtie_{\mathrm{true}} R$</span></div>

$\mathrm{students} \times \mathrm{exams}$ has $4 \cdot 6 = 24$ rows.
In `cod`, `Expr::always()` is the predicate true, so `join(l, r, Expr::always())` builds a cross product.

## In Rust

The `Join` struct holds both inputs and the predicate.
It also has a `kind`, which [chapter 11](more-joins.md) uses for other kinds of join.
The implementation is a nested loop: for each left row, it concatenates the row with every right row and keeps the pairs for which the predicate holds.

```rust
pub struct Join {
    pub kind: JoinKind,   // ⋈ for now; chapter 11 adds more
    pub left: Rel,        // L
    pub right: Rel,       // R
    pub pred: Expr,       // p
    // ...
}

impl Relation for Join {
    fn attrs(&self) -> Attrs { /* A(L) ∪ A(R) for ⋈ */ }
    fn eval(&self, env: &Tuple) -> Box<dyn Iterator<Item = Tuple>> {
        // ...
        // R is evaluated once, before the loop over the left rows.
        let rights: Vec<Tuple> = self.right.eval(&env).collect();
        Box::new(self.left.eval(&env)
            .flat_map(move |l| combine(&spec, &env, &l, &rights)))
    }
}

fn combine(j: &JoinSpec, env: &Tuple, l: &Tuple, rights: &[Tuple]) -> Vec<Tuple> {
    let matches: Vec<Tuple> = rights.iter()
        .map(|r| l.concat(r))                          // l ∘ r
        .filter(|lr| j.pred.holds(&env.concat(lr)))    // p(l ∘ r)
        .collect();
    match j.kind { JoinKind::Inner => matches, /* chapter 11 */ }
}
```

`JoinSpec` holds the kind and the predicate, so that the closure doesn't need to borrow the `Join`.
`eval` evaluates the right side once, in the same environment as the left side, before the loop over the left rows starts.
The right side therefore can't see the current left row.
[Chapter 12](subqueries.md) introduces a join that differs in that one point.

## Join order

The two inputs of a join can swap places:

<div class="law"><span class="lname">commutativity</span><span class="lf">$L \bowtie_{p} R \equiv R \bowtie_{p} L$</span></div>

Both sides pair every $l$ with every $r$, and $l \circ r$ is the same tuple as $r \circ l$.
Tuples are maps from attribute names to values, so they have no column order.
A pair that satisfies $p$ has $m_{L}(l) \cdot m_{R}(r)$ copies on both sides.

Two joins in a row can also be regrouped:

<div class="law"><span class="lname">associativity</span><span class="lf">$(T_{1} \bowtie_{p} T_{2}) \bowtie_{q} T_{3} \equiv T_{1} \bowtie_{p} (T_{2} \bowtie_{q} T_{3})$</span><span class="cond">if $q$ reads only $A(T_{2}) \cup A(T_{3})$</span></div>

Both sides consider every combination of a $t_{1}$ from $T_{1}$, a $t_{2}$ from $T_{2}$ and a $t_{3}$ from $T_{3}$, and keep it when both $p$ and $q$ hold.
On the left, $q$ is evaluated on $t_{1} \circ t_{2} \circ t_{3}$.
On the right, it's evaluated on $t_{2} \circ t_{3}$, before $T_{1}$ has been joined in.
The condition makes sure that $q$ finds every attribute it reads there, and then it gives the same answer.
Each kept combination has $m_{T_{1}}(t_{1}) \cdot m_{T_{2}}(t_{2}) \cdot m_{T_{3}}(t_{3})$ copies on both sides.
A test checks both laws on the example tables, with a second copy of `exams` as $T_{3}$.

Together, the two laws let an optimizer choose the order in which a query joins its tables.
A good order keeps the intermediate results small.
`cod` always joins in the order the expression gives, but a query engine picks the order with a cost model.

The condition of associativity is about which attributes exist where.
Ignoring it doesn't give an incorrect result quietly: on the right-hand side, $q$ would read an attribute of $T_{1}$ that $T_{2} \bowtie T_{3}$ doesn't have.
`cod` panics when it evaluates such an expression, because the attribute has no value.

## Filters and joins

A filter that reads only the attributes of one side can move into that side:

<div class="law"><span class="lname">filter pushdown</span><span class="lf">$\sigma_{p}(L \bowtie_{q} R) \equiv \sigma_{p}(L) \bowtie_{q} R$</span><span class="cond">if $p$ reads only $A(L)$</span></div>

Filtering before the join drops rows before they are paired, so the join has fewer pairs to look at.
If $p$ reads only attributes of $L$, then whether a pair $l \circ r$ survives the filter depends only on $l$.
Filtering the left rows before pairing them therefore keeps the same pairs, each with $m_{L}(l) \cdot m_{R}(r)$ copies.
Follow Bob with $p$ as $\mathrm{s.major} = \str{CS}$.
His major is Games Eng, so the left-hand side of the law drops both of his rows after the join, and the right-hand side drops Bob before the join.
Either way, the result has Ann's three rows.

Both conditions are stated with $A(\cdot)$, and `cod` checks them with `attrs()`.
Here's the filter pushdown law as a test:

```rust
// σ_p(L ⋈ R) ≡ σ_p(L) ⋈ R   if p reads only A(L)
let on = col("s.id").eq(col("e.sid"));
let p = col("s.major").eq(lit("CS"));
let lhs = select(join(students(), exams(), on.clone()), p.clone());
let rhs = join(select(students(), p), exams(), on);
assert_equivalent(&lhs, &rhs);
```

Like associativity, filter pushdown has a condition about where attributes exist, and ignoring it gives an expression that can't be evaluated.
For the joins of [chapter 11](more-joins.md), the same move has a condition that is easier to miss: a filter that moves into the right side of a left outer join changes the result, as that chapter shows.

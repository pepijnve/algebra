# Joins (⋈)

You probably know joins well from SQL, but the algebra's precise definition is worth a look, because every later law about joins is built on it.
The definition is short: take every pair of a left row and a right row, concatenate them, and keep the pairs that satisfy the predicate.

## Definition

Write $L \bowtie_{p} R$ for the join of $L$ and $R$ on the predicate $p$.
The definition uses the pairs form of set-builder notation from chapter 3, and tuple concatenation $\circ$ from chapter 7.

The result has the attributes of both sides.

<div class="law"><span class="lf">$L \bowtie_{p} R \coloneqq \{ l \circ r \mid l \in L, r \in R, p(l \circ r) \}$</span></div>

Read the definition as "every $l \circ r$, for each $l$ in $L$ and each $r$ in $R$, where $p$ holds".
Because every table is renamed up front, $L$ and $R$ never share an attribute name, so $l \circ r$ is a plain map union.

The join without a predicate pairs every left row with every right row.
It's called the *cross product*:

<div class="law"><span class="lf">$L \times R \coloneqq L \bowtie_{\mathrm{true}} R$</span></div>

## In Rust

The `Join` struct holds both inputs and the predicate.
It also has a `kind`, which chapter 11 uses for the other kinds of join, and a `natural` field, which chapter 14 needs.
The implementation is a nested loop.
One detail matters a lot in chapter 12: the right side is evaluated *once*, before the loop over the left rows starts, in the same environment as the left side.
As a result, the right side can't see the current left row.

```rust
pub struct Join {
    pub kind: JoinKind,   // ⋈ for now; chapter 11
    pub left: Rel,        // L
    pub right: Rel,       // R
    pub pred: Expr,       // p
    pub natural: Attrs,   // chapter 14
}

impl Relation for Join {
    fn attrs(&self) -> Attrs { /* A(L) ∪ A(R) for inner joins */ }
    fn eval(&self, env: &Tuple) -> Box<dyn Iterator<Item = Tuple>> {
        // ...
        let rights: Vec<Tuple> = self.right.eval(&env).collect();   // once
        Box::new(self.left.eval(&env).flat_map(move |l| combine(&spec, &env, &l, &rights)))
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

## Example

The example joins the `students` table from chapter 4 with the `exams` table.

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

<p class="tri-note">Five rows: Ann has three exams and Bob has two.
Cid has none.
Dee has a NULL id, so she does not match the exam with a NULL sid: in SQL, <code>NULL = NULL</code> is unknown rather than true, and the join keeps only pairs where the predicate is true.</p>

## The laws optimizers live on

<!-- REVIEW: Style: the heading reads as a slogan, and "Most of what a query optimizer does with joins comes down to three laws" is a strong claim with no hedge or source. -->

Most of what a query optimizer does with joins comes down to three laws.
Commutativity and associativity let it choose the order in which tables are joined.
Filter pushdown lets it drop rows before the join instead of after, so the join has fewer pairs to look at.
All three are stated here for inner joins.

<div class="law"><span class="lname">commutativity</span><span class="lf">$L \bowtie_{p} R \equiv R \bowtie_{p} L$</span></div>

<div class="law"><span class="lname">associativity</span><span class="lf">$(A \bowtie_{p} B) \bowtie_{q} C \equiv A \bowtie_{p} (B \bowtie_{q} C)$</span><span class="cond">if $q$ reads only $A(B) \cup A(C)$</span></div>

<div class="law"><span class="lname">filter pushdown</span><span class="lf">$\sigma_{p}(L \bowtie_{q} R) \equiv \sigma_{p}(L) \bowtie_{q} R$</span><span class="cond">if $p$ reads only $A(L)$</span></div>

Commutativity holds because the definition pairs every $l$ with every $r$ either way, and $l \circ r$ is the same tuple as $r \circ l$: tuples are maps from names to values, so there is no column order.

Associativity needs a condition.
On the right-hand side, $q$ is evaluated on pairs from $B$ and $C$ before $A$ has been joined in, so $q$ can only read attributes of $B$ and $C$.

Filter pushdown also needs one.
If $p$ reads only attributes of $L$, then whether a pair $l \circ r$ survives the filter depends only on $l$.
Filtering the left rows before pairing them therefore keeps exactly the same pairs.

Both conditions are stated with $A(\cdot)$, and the library checks them with `attrs()`.
Here's the filter pushdown law as a test:

```rust
// σ_p(L ⋈ R) ≡ σ_p(L) ⋈ R   if p only reads A(L)
let on = col("s.id").eq(col("e.sid"));
let p = col("s.major").eq(lit("CS"));
let lhs = select(join(students(), exams(), on.clone()), p.clone());
let rhs = join(select(students(), p), exams(), on);
assert_equivalent(&lhs, &rhs);
```

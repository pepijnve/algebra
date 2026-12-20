# Map (χ)

SQL's `SELECT` list does two jobs: it drops columns and it computes new ones.
The algebra splits these into two operators.
$\Pi$ only drops, and $\chi$ (chi, for "map") only adds.

## Definition

Write $\chi_{a:e}(T)$ for the map that adds an attribute $a$ to every row of $T$, with the value of the expression $e$.
The definition needs two pieces of notation for tuples.
$[a: v]$ is the tuple with the single attribute $a$ and value $v$.
$t \circ u$ is the *concatenation* of the tuples $t$ and $u$: one tuple with the attributes of both.
For example, `[e.grade: 2] ∘ [g: 3]` is `[e.grade: 2, g: 3]`.

The result has every attribute of $T$, plus the new attribute $a$.

<div class="law"><span class="lf">$\chi_{a:e}(T) \coloneqq \{ t \circ [a: e(t)] \mid t \in T \}$</span></div>

Every row of $T$ produces exactly one row in the result: the same row, extended with the new attribute.
The value $e(t)$ depends only on $t$.

## In Rust

The `Map` struct holds the input $T$, the new attribute $a$ and the expression $e$.
The implementation is a `map` on an iterator that inserts one entry into each tuple:

```rust
pub struct Map {
    pub input: Rel,   // T
    pub name: Attr,   // a
    pub expr: Expr,   // e
}

impl Relation for Map {
    fn attrs(&self) -> Attrs {
        let mut a = self.input.attrs();
        a.insert(self.name.clone());
        a
    }
    fn eval(&self, env: &Tuple) -> Box<dyn Iterator<Item = Tuple>> {
        let (env, name, expr) = (env.clone(), self.name.clone(), self.expr.clone());
        Box::new(self.input.eval(&env).map(move |mut t| {
            let v = expr.eval(&env.concat(&t));   // e(t)
            t.0.insert(name.clone(), v);          // t ∘ [a: e(t)]
            t
        }))
    }
    // ...
}
```

## Example

<div class="tri">
<figure>
<figcaption>SQL</figcaption>

```sql
SELECT *, e.grade + 1 AS g
FROM exams e
```

</figure>
<figure class="alg">
<figcaption>Algebra</figcaption>

<div class="f">$\chi_{g : \mathrm{e.grade} + 1}(\mathrm{exams})$</div>

</figure>
<figure>
<figcaption>Rust</figcaption>

```rust
map(exams(), "g", col("e.grade").plus(lit(1)))
```

</figure>
</div>

<!-- REVIEW: Consistency: this example has no Output block, unlike the examples for σ, Π and Γ. -->

## Why split SELECT in two?

For filters, the split makes no difference.
$\chi$ never removes rows, and the value it computes for a row depends only on that row.
Like projection in chapter 6, it can swap places with a filter, as long as the filter doesn't read the new column:

<div class="law"><span class="lf">$\sigma_{p}(\chi_{a:e}(T)) \equiv \chi_{a:e}(\sigma_{p}(T))$</span><span class="cond">if $p$ does not read $a$</span></div>

The condition is needed because below $\chi$, the column $a$ doesn't exist yet, so a filter that reads $a$ can't run there.

The split pays off once other operators come into play, because the two jobs need different treatment.
Dropping a column changes which attributes exist.
A rewrite that needs an attribute further up has to make sure the projection keeps it.
Computing a column only adds an attribute, so the same rewrite can pass through $\chi$ unchanged.
Chapter 14 depends on that difference.
Its unnesting laws move a join down through both operators.
$\chi$ stays exactly as it is, while $\Pi$ has to add the join's attributes to the list it keeps.
With one combined operator, every such law would have to handle both jobs at once.

Not every system makes this split.
DataFusion, for example, has a single `Projection` node that computes and drops columns in one step, as chapter 16 shows.

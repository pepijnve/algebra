# Correlated subqueries

Correlated subqueries are where the algebra starts to pay off, and also where it gets most abstract.
In a correlated subquery, the inner query reads a column of the outer query.
On its own, the inner query can't be evaluated: it doesn't know what `s.id` is.
The algebra makes that visible, and gives a name to the operator that supplies the value.

## Free variables

<div class="tri">
<figure>
<figcaption>SQL</figcaption>

```sql
-- the body of
-- WHERE EXISTS (...)
SELECT * FROM exams e
WHERE e.sid = s.id
```

</figure>
<figure class="alg">
<figcaption>Algebra</figcaption>

<div class="f">$\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(\mathrm{exams})$</div>
<p class="small">$F = \{\mathrm{s.id}\}$</p>

</figure>
<figure>
<figcaption>Rust</figcaption>

```rust
let body = select(exams(),
    col("e.sid").eq(col("s.id")));
body.free() // {"s.id"}
```

</figure>
</div>

The algebra calls `s.id` a *free variable* of this expression.
The free variables $F(T)$ are the attributes an expression reads but that nothing below it produces.
For a selection, they are the input's own free variables, plus the attributes the predicate reads that the input doesn't produce.
Writing $\mathrm{cols}(p)$ for the attributes that $p$ reads:

<div class="law"><span class="lf">$F(\sigma_{p}(T)) \coloneqq F(T) \cup (\mathrm{cols}(p) \setminus A(T))$</span></div>

The library adds a method to the `Relation` trait for this.
`free()` returns $F(T)$, the same way `attrs()` returns $A(T)$.
For a selection, it implements the formula above:

```rust
pub trait Relation {
    fn free(&self) -> Attrs;
    // ...
}

impl Relation for Select {
    fn free(&self) -> Attrs {
        let mut f = self.input.free();
        f.extend(self.pred.cols().difference(&self.input.attrs()).cloned());
        f
    }
    // ...
}
```

An expression with free variables can't run on its own.
`run(&body)` panics with "cannot evaluate an expression with free variables".
This is where the `env` argument of `eval` finally does something: it carries the values of the free variables.

## The dependent join supplies them

A dependent join evaluates its right side *once per left row*, with that row in scope.
The dependent join is the only operator that *binds* free variables, which means it supplies their values.

<div class="tri">
<figure>
<figcaption>SQL</figcaption>

```sql
SELECT * FROM students s
WHERE EXISTS (
  SELECT * FROM exams e
  WHERE e.sid = s.id)
```

</figure>
<figure class="alg">
<figcaption>Algebra</figcaption>

<div class="f">$\mathrm{students} \ltimes^{\mathrm{dep}} \sigma_{\mathrm{e.sid} = \mathrm{s.id}}(\mathrm{exams})$</div>
<p class="small">$L \bowtie^{\mathrm{dep}}_{p} R \coloneqq \{ l \circ r \mid l \in L,\allowbreak r \in R(l),\allowbreak p(l \circ r) \}$</p>

</figure>
<figure>
<figcaption>Rust</figcaption>

```rust
dep_semi_join(students(), body,
              Expr::always())
```

</figure>
</div>

<p class="tri-note">The $\ltimes$ symbol marks it as a semi join, like <code>EXISTS</code> in chapter 11. <code>Expr::always()</code> is a join predicate of <code>true</code>: the correlation lives inside the right side.</p>

Compare the definition with the regular join from chapter 8.
The only difference is $R(l)$: the right side is evaluated *for* $l$.
And the Rust code differs from `Join` in one line:

```rust
impl Relation for DependentJoin {
    fn free(&self) -> Attrs {
        // F(L ⋈dep R) := F(L) ∪ (F(R) ∖ A(L)) ∪ ...
        let mut f = self.left.free();
        f.extend(self.right.free().difference(&self.left.attrs()).cloned());
        // ...
        f
    }
    fn eval(&self, env: &Tuple) -> Box<dyn Iterator<Item = Tuple>> {
        // ...
        Box::new(self.left.eval(&env).flat_map(move |l| {
            let rights: Vec<Tuple> = right.eval(&env.concat(&l)).collect();  // per l!
            combine(&spec, &env, &l, &rights)
        }))
    }
}
```

The library's `explain` function prints an expression as an indented tree, one operator per line, using a plain-text version of the notation (`σ[e.sid = s.id]` for $\sigma_{\mathrm{e.sid} = \mathrm{s.id}}$).
It shows $A$ and $F$ for every node.
The free variable `s.id` appears under the dependent join.
Above it, $F$ is empty, because the dependent join's left side produces `s.id`:

<div class="code out">
<div class="lab">explain(&amp;q)</div>

```text
⋉dep[true]    A={s.id, s.major, s.name, s.year} F={}
  scan s    A={s.id, s.major, s.name, s.year} F={}
  σ[e.sid = s.id]    A={e.course, e.curriculum, e.date, e.grade, e.sid} F={s.id}
    scan e    A={e.course, e.curriculum, e.date, e.grade, e.sid} F={}
```

</div>

<!-- REVIEW: Structure: the dependent join has no Definition or In Rust section, which STYLE.md asks of every operator.
Its definition sits in the caption of a ⋉dep example.
The notation R(l) is used before it is introduced, and the dependent variants of ⋉, ▷ and ⟕ are never defined.
F(T) is only given for σ, but chapter 14 needs it for joins, Γ, χ and Π: consider a table of F for every operator here.
The explain output above uses a q that no snippet defines (chapter 15 does the same). -->

## Why the dependent join matters

The dependent join is the nested loop you'd write by hand.
Running the subquery once per outer row is slow on large inputs, and it rules out hash joins and the join laws from chapter 8.
What matters is that this loop is now an *operator in the algebra*, so laws can rewrite it.
HyPer translates every subquery, whatever its SQL syntax, into a dependent join of the right kind.
Scalar subqueries, `EXISTS`, `IN`, `LATERAL`: all of them.
"Remove subqueries" stops being a pile of special cases.
It becomes one problem: remove the dependent joins, using laws.
The next two chapters give those laws.

<!-- REVIEW: Style: "Scalar subqueries, EXISTS, IN, LATERAL: all of them." is a fragment. -->

# Projection (Π)

Projection keeps some attributes and drops the rest.
Because relations are bags, there are two versions: one that keeps duplicates, like plain `SELECT`, and one that removes them, like `SELECT DISTINCT`.

## Definition

Write $\Pi_{A}(T)$ for the projection of $T$ onto a set of attributes $A \subseteq A(T)$.
The definition uses one more piece of notation: $\mathrm{t.A}$ is the tuple $t$ restricted to the attributes in $A$.
For example, if $t$ is `[e.sid: 1, e.grade: 2]`, then $t.\{\mathrm{e.sid}\}$ is `[e.sid: 1]`.

The result has exactly the attributes in $A$.

<div class="law"><span class="lf">$\Pi_{A}(T) \coloneqq \{ \mathrm{t.A} \mid t \in T \}$</span></div>

Every row of $T$ produces one row in the result, so the result has as many rows as $T$.
Two rows that differed only in dropped attributes become duplicates, and both copies stay.

The set version, $\Pi^{\mathrm{set}}_{A}(T)$, has the same attributes.
Its rows are those of $\Pi_{A}(T)$, with each distinct tuple kept once:

<div class="law"><span class="lf">$\Pi^{\mathrm{set}}_{A}(T) \coloneqq \text{ the } \text{ distinct } \text{ tuples } \text{ of } \Pi_{A}(T), \text{ each } \text{ once }$</span></div>

## In Rust

Both versions share one struct.
The `distinct` flag says which one it is.
`t.project(&attrs)` computes $\mathrm{t.A}$:

```rust
pub struct Project {
    pub input: Rel,       // T
    pub attrs: Attrs,     // A
    pub distinct: bool,   // Π^set if true
}

impl Relation for Project {
    fn attrs(&self) -> Attrs { self.attrs.clone() }
    fn eval(&self, env: &Tuple) -> Box<dyn Iterator<Item = Tuple>> {
        let attrs = self.attrs.clone();
        let projected = self.input.eval(env).map(move |t| t.project(&attrs));
        if self.distinct {
            let mut seen = BTreeSet::new();
            Box::new(projected.filter(move |t| seen.insert(t.clone())))
        } else {
            Box::new(projected)
        }
    }
    // ...
}
```

## NULL is a value when deduplicating

Notice that `seen` is a `BTreeSet<Tuple>`, and `Value` derives `Eq`.
As a result, `Null == Null` in Rust, and two NULL rows collapse into one.
That's also what SQL's `DISTINCT` does.
Neumann calls this *IS semantics*, from `IS NOT DISTINCT FROM`: NULL is treated as a dedicated value that equals itself.
Ordinary predicates keep SQL's three-valued `=`, which lives in `Expr::Eq`.
The two kinds of equality are easy to mix up, and later chapters depend on the difference.
The subquery rewrites in chapter 15 use IS semantics to handle rows whose key is NULL correctly.

<!-- REVIEW: Citation: "Neumann calls this IS semantics" has no citation.
The README quotes Neumann 2025, section 2.2, and Neumann and Kemper 2015, section 2. -->

## Example

<div class="tri">
<figure>
<figcaption>SQL</figcaption>

```sql
SELECT e.sid FROM exams e
```

</figure>
<figure class="alg">
<figcaption>Algebra</figcaption>

<div class="f">$\Pi_{\mathrm{e.sid}}(\mathrm{exams})$</div>

</figure>
<figure>
<figcaption>Rust</figcaption>

```rust
project(exams(), attrs(&["e.sid"]))
```

</figure>
</div>

<p class="tri-note">Six rows: 1, 1, 1, 2, 2, NULL.</p>

<div class="tri">
<figure>
<figcaption>SQL</figcaption>

```sql
SELECT DISTINCT e.sid FROM exams e
```

</figure>
<figure class="alg">
<figcaption>Algebra</figcaption>

<div class="f">$\Pi^{\mathrm{set}}_{\mathrm{e.sid}}(\mathrm{exams})$</div>

</figure>
<figure>
<figcaption>Rust</figcaption>

```rust
set_project(exams(), attrs(&["e.sid"]))
```

</figure>
</div>

<p class="tri-note">Three rows: NULL, 1, 2.</p>

<!-- REVIEW: Naming: the helper attrs(&[...]) has the same name as the method .attrs() that returns A(T), and the text doesn't explain it.
Explain it here, or rename the helper. -->

## Laws

<div class="law"><span class="lf">$\Pi_{A}(\Pi_{B}(T)) \equiv \Pi_{A}(T)$</span><span class="cond">if $A \subseteq B$</span></div>

Projecting to $B$ and then to $A$ gives the same rows as projecting to $A$ directly, because $\Pi$ only drops columns and never touches the number of rows.
The condition $A \subseteq B$ is needed because the outer projection can only keep columns that the inner one kept.

<div class="law"><span class="lf">$\Pi^{\mathrm{set}}_{A}(\Pi^{\mathrm{set}}_{A}(T)) \equiv \Pi^{\mathrm{set}}_{A}(T)$</span></div>

Removing duplicates a second time changes nothing, because after the first time there are none left.

<div class="law"><span class="lf">$\sigma_{p}(\Pi_{A}(T)) \equiv \Pi_{A}(\sigma_{p}(T))$</span><span class="cond">if $p$ reads only $A$</span></div>

A filter and a projection can swap places.
$\Pi$ never removes rows, and it works on each row by itself.
A predicate that reads only attributes in $A$ gives the same answer on $t$ as on $\mathrm{t.A}$, so it keeps the same rows on either side of the projection.
Read from left to right, the condition always holds, because above $\Pi_{A}$ only the attributes in $A$ exist.
Read from right to left, it says that a filter can move above a projection only if it doesn't read a column the projection drops.
The same law holds for $\Pi^{\mathrm{set}}$: rows that agree on $A$ either all pass the filter or all fail it, so removing duplicates before or after the filter gives the same result.

```rust
// σ_p(Π_A(T)) ≡ Π_A(σ_p(T))   if p reads only A
let a = attrs(&["e.sid", "e.grade"]);
let p = col("e.grade").lt(lit(3));
let lhs = select(project(exams(), a.clone()), p.clone());
let rhs = project(select(exams(), p.clone()), a.clone());
assert_equivalent(&lhs, &rhs);
```

The difference between the two projections matters later in the book.
The subquery rewrites in chapter 15 use $\Pi^{\mathrm{set}}$ to build a list of values without duplicates, and several of their laws are only valid *because* that list has no duplicates, the same way $x / x = 1$ needs $x \neq 0$.

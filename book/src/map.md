# Map (χ)

Projection keeps some columns and drops the others, but it can't compute a new one.
Many queries need a value that no table stores.
In `exams`, a grade of 5 or more is a pass.
A query that reports for each exam whether it was passed computes that from the grade.
SQL writes such a column as an expression in the `SELECT` list, next to the columns it keeps.
The algebra adds it with *map*, the operator that extends every row with one computed attribute.
Its symbol is $\chi$ (chi), with the new attribute and its expression in the subscript.

## Example

In Rust, `map(input, name, expression)` builds a map.
The expression is built from `col` and `lit` like a predicate in [chapter 5](selection.md), but it may compute any value, not only true or false.

<div class="tri">
<figure>
<figcaption>SQL</figcaption>

```sql
SELECT *, e.grade >= 5 AS passed
FROM exams e
```

</figure>
<figure class="alg">
<figcaption>Algebra</figcaption>

<div class="f">$\chi_{\mathrm{passed} : \mathrm{e.grade} \geq 5}(\mathrm{exams})$</div>

</figure>
<figure>
<figcaption>Rust</figcaption>

```rust
map(exams(), "passed", col("e.grade").ge(lit(5)))
```

</figure>
</div>

<div class="code out">
<div class="lab">Output</div>

```text
[e.course: 'AI', e.date: '2025-07-16', e.grade: 4, e.sid: 2, passed: false]
[e.course: 'AI', e.date: '2025-07-16', e.grade: 7, e.sid: NULL, passed: true]
[e.course: 'DB', e.date: '2025-02-10', e.grade: 4, e.sid: 1, passed: false]
[e.course: 'DB', e.date: '2025-02-10', e.grade: 9, e.sid: 2, passed: true]
[e.course: 'DB', e.date: '2025-07-14', e.grade: 8, e.sid: 1, passed: true]
[e.course: 'OS', e.date: '2025-02-12', e.grade: 6, e.sid: 1, passed: true]
```

</div>

Six rows come back, one for each exam, with every column of `exams` and the new column `passed`.
Two exams have `passed` false: Ann's first DB attempt and Bob's AI exam, both with grade 4.

## Definition

Write $\chi_{a:e}(T)$ for the map that adds an attribute $a$ to every row of $T$, with the value of the expression $e$.
The result has every attribute of $T$, plus $a$.

The definition needs two pieces of notation for tuples.
$[a: v]$ is the tuple with the single attribute $a$, whose value is $v$.
For example, $[\mathrm{passed}: \mathrm{true}]$ is the tuple `[passed: true]`.
$t \circ u$ is the *concatenation* of the tuples $t$ and $u$: one tuple with the attributes of both.
For example, `[e.grade: 4] ∘ [passed: false]` is `[e.grade: 4, passed: false]`.

<div class="law"><span class="lf">$\chi_{a:e}(T) \coloneqq \{ t \circ [a: e(t)] \mid t \in T \}$</span></div>

Every row $t$ of $T$ produces one row of the result: $t$ itself, extended with the new attribute.
The value $e(t)$ is the expression evaluated on $t$, so it depends only on that row.
For Bob's AI exam, $e(t)$ is $4 \geq 5$, which is false.

## In Rust

The `Map` struct holds the input $T$, the new attribute $a$ and the expression $e$.
The implementation is a `map` on the input's iterator that inserts one entry into each tuple:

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
        let (env, name) = (env.clone(), self.name.clone());
        let expr = self.expr.clone();
        Box::new(self.input.eval(&env).map(move |mut t| {
            let v = expr.eval(&env.concat(&t));   // e(t)
            t.0.insert(name.clone(), v);          // t ∘ [a: e(t)]
            t
        }))
    }
    // ...
}
```

`Expr::eval` returns the expression's value as a `Value`, where `holds` in [chapter 5](selection.md) returned whether a predicate is true.

## Filters and maps

$\chi$ never removes rows, and the value it computes for a row depends only on that row.
Like projection in [chapter 6](projection.md), it can therefore swap places with a filter:

<div class="law"><span class="lname">filter through map</span><span class="lf">$\sigma_{p}(\chi_{a:e}(T)) \equiv \chi_{a:e}(\sigma_{p}(T))$</span><span class="cond">if $p$ does not read $a$</span></div>

Count copies.
On both sides, each copy of a tuple $t$ of $T$ produces one copy of $t \circ [a: e(t)]$ if $p$ holds for it, and none otherwise.
The filter decides the same on both sides, because a predicate that doesn't read $a$ gives the same answer on $t$ as on $t \circ [a: e(t)]$.
Follow Bob's AI exam with $p$ as $\mathrm{e.course} = \str{AI}$.
On the left, the map adds `passed: false` and the filter keeps the row.
On the right, the filter keeps the exam and the map then adds `passed: false`.

The condition is needed because below $\chi$, the attribute $a$ doesn't exist yet.
A filter on `passed` can't run on `exams`, which has no such column.
It can move below the map once it reads the grade instead: $\sigma_{\mathrm{passed}}(\chi_{\mathrm{passed}: \mathrm{e.grade} \geq 5}(\mathrm{exams}))$ and $\chi_{\mathrm{passed}: \mathrm{e.grade} \geq 5}(\sigma_{\mathrm{e.grade} \geq 5}(\mathrm{exams}))$ return the same four rows.
That replaces $a$ in $p$ by the expression that computes it, which a test checks on the example tables:

```rust
let passed = col("e.grade").ge(lit(5));
let lhs = select(map(exams(), "passed", passed.clone()), col("passed"));
let rhs = map(select(exams(), passed.clone()), "passed", passed);
assert_equivalent(&lhs, &rhs);
```

## Computing and dropping columns

SQL's `SELECT` list does two jobs: it computes new columns and it drops the columns it doesn't list.
The algebra gives each job its own operator.
$\chi$ only adds an attribute, and $\Pi$ only drops attributes.
A `SELECT` list that does both becomes a $\Pi$ on top of a $\chi$.
`SELECT e.sid, e.grade >= 5 AS passed FROM exams e` is $\Pi_{\mathrm{e.sid}, \mathrm{passed}}(\chi_{\mathrm{passed}: \mathrm{e.grade} \geq 5}(\mathrm{exams}))$.

Kept apart, the two jobs are easier to rewrite, because they behave differently.
Dropping an attribute changes which attributes exist above it.
A rewrite that needs an attribute higher up in the expression has to make sure that the projection keeps it.
Adding an attribute only extends each row, so the same rewrite can pass through $\chi$ unchanged.
The unnesting laws in [chapter 15](unnesting-joins.md) rely on that difference: they leave a $\chi$ as it is, but add attributes to the list that a $\Pi$ keeps.

Not every system makes this split.
DataFusion, for example, has a single `Projection` node that computes and drops columns in one step, as [chapter 17](datafusion.md) shows.

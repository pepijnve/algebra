# Selection (σ)

Selection keeps the rows for which a predicate holds.
The Greek letter is $\sigma$ (sigma, for *selection*), and the predicate goes in the subscript.

## Definition

Write $\sigma_{p}(T)$ for the selection of the rows of $T$ that satisfy the predicate $p$.

The attributes stay the same: a filter never adds or removes columns.

<div class="law"><span class="lf">$\sigma_{p}(T) \coloneqq \{ t \mid t \in T, p(t) \}$</span></div>

The rows are every $t$ from $T$ for which $p(t)$ holds.
Because $T$ is a bag, a tuple that appears twice in $T$ and satisfies $p$ also appears twice in the result.

## In Rust

The `Select` struct holds the input $T$ and the predicate $p$.
The implementation is a filter on an iterator:

```rust
pub struct Select {
    pub input: Rel,   // T
    pub pred: Expr,   // p
}

impl Relation for Select {
    fn attrs(&self) -> Attrs { self.input.attrs() }
    fn eval(&self, env: &Tuple) -> Box<dyn Iterator<Item = Tuple>> {
        let env = env.clone();
        let pred = self.pred.clone();
        Box::new(self.input.eval(&env).filter(move |t| pred.holds(&env.concat(t))))
    }
    // ...
}
```

The predicate sees `env.concat(t)`: the environment followed by the current row.
Until chapter 12 the environment is empty, so the predicate sees only the row.

Predicates use SQL's three-valued logic: a comparison is true, false or unknown, and a comparison with `NULL` is unknown.
For example, `NULL < 3` evaluates to `NULL`.
`holds()` treats `NULL` as false, which is what a `WHERE` clause does.
In the definition, $p(t)$ holds only when the predicate is true.

## Example

In Rust, expressions are built with one builder function per operator, here `select(input, predicate)`.
Predicates are small expression trees, built with `col("name")` for an attribute and `lit(value)` for a constant.

<div class="tri">
<figure>
<figcaption>SQL</figcaption>

```sql
SELECT * FROM exams e
WHERE e.grade < 3
```

</figure>
<figure class="alg">
<figcaption>Algebra</figcaption>

<div class="f">$\sigma_{\mathrm{e.grade} < 3}(\mathrm{exams})$</div>

</figure>
<figure>
<figcaption>Rust</figcaption>

```rust
select(exams(), col("e.grade").lt(lit(3)))
```

</figure>
</div>

<div class="code out">
<div class="lab">Output</div>

```text
[e.course: 'DB', e.grade: 1, e.sid: 2]
[e.course: 'DB', e.grade: 2, e.sid: 1]
[e.course: 'DB', e.grade: 2, e.sid: 1]
```

</div>

Three rows come back: Bob's DB exam with grade 1, and Ann's DB exam with grade 2, twice.
Ann's exam appears twice because it appears twice in `exams`, and the definition keeps every copy that satisfies the predicate.

## Filters and NULL

A comparison with NULL is neither true nor false, and a filter drops every row for which its predicate is unknown.
A row can therefore fail both a predicate and its negation.
Here are two filters on the student id, one the negation of the other:

```rust
let p = col("e.sid").eq(lit(1));
let ann = select(exams(), p.clone());       // e.sid = 1
let others = select(exams(), p.negate());   // ¬(e.sid = 1)
```

The first returns Ann's three exams.
The second returns Bob's two exams.
The exam without a student id is in neither result: for that row, both $\mathrm{e.sid} = 1$ and $\lnot(\mathrm{e.sid} = 1)$ are unknown.

Unknown predicates make a tempting rewrite incorrect.
In SQL, "every exam except Ann's" can be written with `NOT` or with `EXCEPT ALL`, which removes the rows of one bag from another, copy by copy:

<div class="two">

<div class="code">
<div class="lab">With NOT</div>

```sql
SELECT * FROM exams e
WHERE NOT (e.sid = 1)
```

</div>

<div class="code">
<div class="lab">With EXCEPT ALL</div>

```sql
SELECT * FROM exams e
EXCEPT ALL
SELECT * FROM exams e WHERE e.sid = 1
```

</div>

</div>

The two queries look interchangeable, but they aren't.
The query with `NOT` returns Bob's two exams.
The query with `EXCEPT ALL` returns those two and the exam without a student id, because that exam isn't among Ann's.
A rewrite between the two forms is correct only if the column the predicate reads can't be NULL.

## Merging filters

Two filters in a row are one filter on the conjunction, and their order doesn't matter:

<div class="law"><span class="lname">filters merge</span><span class="lf">$\sigma_{p}(\sigma_{q}(T)) \equiv \sigma_{p \land q}(T) \equiv \sigma_{q}(\sigma_{p}(T))$</span></div>

With this law, you can split a `WHERE` condition into separate filters, merge separate filters into one, or reorder them, without changing the result.
It's the same law as the iterator law from chapter 2, `.filter(q).filter(p)` versus one `.filter` on both conditions, applied to a bag of rows.

The law follows from the definition by counting copies.
On each of the three sides, a tuple $t$ keeps all its $m_{T}(t)$ copies if both $p(t)$ and $q(t)$ hold, and has no copies otherwise.
NULL doesn't change that, because $p \land q$ is true only when both $p$ and $q$ are true.
Follow Ann's DB exam with $p$ as `e.grade < 3` and $q$ as `e.course = 'DB'`.
Both predicates hold for it, so both sides keep its two copies.
Her OS exam fails $p$, so neither side keeps it.

The test checks both sides with `assert_equivalent` from chapter 4:

```rust
let p = col("e.grade").lt(lit(3));
let q = col("e.course").eq(lit("DB"));
let lhs = select(select(exams(), q.clone()), p.clone());
let rhs = select(exams(), p.and(q));
assert_equivalent(&lhs, &rhs);
```

The example tables contain duplicates and NULLs because a law stated slightly incorrectly usually fails on exactly those rows.

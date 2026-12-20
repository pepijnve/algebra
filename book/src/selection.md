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
Until chapter 12 the environment is empty, so the predicate sees just the row.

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
[e.course: 'DB', e.curriculum: 'CS', e.date: 1, e.grade: 2, e.sid: 1]
[e.course: 'DB', e.curriculum: 'CS', e.date: 1, e.grade: 2, e.sid: 1]
[e.course: 'DB', e.curriculum: 'Games Eng', e.date: 1, e.grade: 1, e.sid: 2]
```

</div>

The duplicate row from the `exams` table appears twice in the output, as the definition says.
Because `holds()` treats `NULL` as false, the exam without a student id doesn't make it through a filter on `e.sid`.

<!-- REVIEW: Factual error: the filter is e.grade < 3, not a filter on e.sid.
The exam without a student id has grade 3, so it is dropped because of its grade, and NULL plays no part.
Reword the sentence, or add a second example whose predicate reads e.sid. -->

## First law: filters merge

Chapter 2 called the integer equalities rules.
For relational expressions they are usually called *laws* or *equivalences*, and they're written with $\equiv$.
$T_{1} \equiv T_{2}$ means that the two expressions produce the same bag of rows for every possible content of the tables: the same rows, each with the same number of copies, in any order.
Like the integer rules, a law holds without knowing the actual data.

<div class="law"><span class="lf">$\sigma_{p}(\sigma_{q}(T)) \equiv \sigma_{p \land q}(T) \equiv \sigma_{q}(\sigma_{p}(T))$</span></div>

Two filters in a row are one filter on the conjunction, and their order doesn't matter.
This holds for bags too: a row survives both filters exactly when it satisfies both predicates, and each copy of a duplicate is treated the same way.
In the library, each law is checked by a test that builds both sides and compares the results.
`assert_equivalent` evaluates both expressions and compares their rows as bags, duplicates included:

```rust
let p = col("e.grade").lt(lit(3));
let q = col("e.course").eq(lit("DB"));
let lhs = select(select(exams(), q.clone()), p.clone());
let rhs = select(exams(), p.and(q));
assert_equivalent(&lhs, &rhs);   // evaluates both, compares sorted bags
```

A test like this doesn't prove the law in general; the law holds because of the definitions.
What the tests do catch is a law stated slightly wrong, which is the kind of mistake that matters when you implement rewrites.
That's why the example tables contain duplicates and NULLs.

<!-- REVIEW: Style: this paragraph ends with a sentence that opens with "That's why".
Also consider a citation for the IS semantics term in chapter 6. -->

# Selection (σ)

The expressions in [chapter 4](relations.md) return every row of a table.
A query often wants only part of the table.
SQL selects the rows it wants with a condition in a `WHERE` clause.
The algebra writes such a *selection* as $\sigma_{p}(T)$, with $\sigma$ (sigma) for selection.
$p$ is the selection predicate, a [condition](notation.md#conditions) that is true or false for each row.
$\sigma_{p}(T)$ keeps the rows of the input $T$ for which $p$ holds and drops the others.

## Exams with a grade of 8 or more

The following query asks for the exams with a grade of 8 or more.
Here it is in SQL, in the algebra and in Rust:

<div class="tri">
<figure>
<figcaption>SQL</figcaption>

```sql
SELECT * FROM exams e
WHERE e.grade >= 8
```

</figure>
<figure class="alg">
<figcaption>Algebra</figcaption>

<div class="f">$\sigma_{\mathrm{e.grade} \geq 8}(\mathrm{exams})$</div>

</figure>
<figure>
<figcaption>Rust</figcaption>

```rust
select(exams(), col("e.grade").ge(lit(8)))
```

</figure>
</div>

<div class="code out">
<div class="lab">Output</div>

```text
[e.course: 'DB', e.date: '2025-02-10', e.grade: 9, e.sid: 2]
[e.course: 'DB', e.date: '2025-07-14', e.grade: 8, e.sid: 1]
```

</div>

In $\sigma_{\mathrm{e.grade} \geq 8}(\mathrm{exams})$, `exams` is the input.
$\mathrm{e.grade} \geq 8$ is the predicate, the condition in the SQL query's `WHERE` clause.

Two rows come back: Bob's DB exam with grade 9, and Ann's second DB attempt with grade 8.
The other four exams have grades from 4 to 7, so the selection drops them.

In Rust, `cod` builds an expression with one function per operator.
For selection, that's `select(input, predicate)`.
`exams()` is the `exams` table renamed to `e`, as [chapter 4](relations.md) set up.
The predicate is an expression of its own, built in the same way.
It can be drawn as a tree, the way "[Reading nested formulas and trees](notation.md#reading-nested-formulas-and-trees)" in chapter 3 drew $(a + b) \cdot c$.
The tree for $\mathrm{e.grade} \geq 8$ has the comparison at the top and its two inputs below it:

{{#include diagrams/selection-predicate.svg}}

`col("e.grade")` builds the leaf that reads the attribute `e.grade` of the row.
`lit(8)` builds the leaf for the constant 8.
The method `.ge` builds the comparison "greater than or equal" from its receiver and its argument: `col("e.grade").ge(lit(8))`.

## Definition

$\sigma_{p}(T)$ is every row of $T$ for which $p$ holds.
The result has the same attributes as $T$, because a filter only removes rows.
In [set-builder notation](notation.md#set-builder-notation), this is written as:

<div class="law"><span class="lf">$\sigma_{p}(T) \coloneqq \{ t \mid t \in T, p(t) \}$</span></div>

Because $T$ is a bag, each copy of a row is a separate $t$.
In terms of [multiplicity](notation.md#collections), the result has every copy of a row that satisfies $p$, and no copy of the others:

<div class="law"><span class="lf">$m_{\sigma_{p}(T)}(t) = m_{T}(t) \text{ if } p(t) \text{ holds, otherwise } 0$</span></div>

Ann's second DB attempt has one copy in `exams` and satisfies $\mathrm{e.grade} \geq 8$, so it has one copy in the result.
Her first attempt doesn't satisfy the predicate, so it has none.

## In Rust

The `Select` struct holds the input $T$ and the predicate $p$.
The implementation is a `filter` on the input's iterator:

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
        Box::new(self.input.eval(&env)
            .filter(move |t| pred.holds(&env, t)))
    }
    // ...
}
```

`Expr` is the type of a predicate.
Its method `holds` evaluates the predicate for one row and returns a `bool`.
The predicate reads an attribute from the current row `t`, or from the environment `env` when the row doesn't have it.
The environment holds the values of an enclosing query, such as the outer row that a correlated subquery reads.
Until [chapter 12](subqueries.md) the environment is empty, so the predicate sees only the row.

## Filters and NULL

SQL compares values with *three-valued logic*.
A comparison is true, false or unknown.
A comparison with NULL is unknown.
For example, `NULL >= 8` is unknown, because a missing value can't be compared.
A `WHERE` clause keeps a row only when its predicate is true, so it drops the rows for which it's unknown.

In `cod`, `holds` also treats unknown as not true.
It first computes the predicate's truth value as an `Option<bool>`, with `None` for unknown.
It returns `true` only for `Some(true)`.
The definition of $\sigma$ follows the same rule: $p(t)$ holds only when $p$ is true for $t$.

As a result, a row can fail both a predicate and its negation.
Here are two filters on the student id, the second with the negated predicate.
`negate` builds SQL's `NOT`, written $\lnot$ in the algebra:

```rust
let p = col("e.sid").eq(lit(1));
let ann = select(exams(), p.clone());      // σ_{e.sid = 1}(exams)
let others = select(exams(), p.negate());  // σ_{¬(e.sid = 1)}(exams)
```

The first returns Ann's three exams.
The second returns Bob's two exams.
The exam without a student id is in neither result.
For that row, $\mathrm{e.sid} = 1$ is unknown, and so is $\lnot(\mathrm{e.sid} = 1)$, because the negation of unknown is unknown.
A rewrite that assumes every row satisfies either $p$ or $\lnot p$ loses this row.
Codd gave a similar example in 1990: for a missing date `b`, the condition `b < d OR b = d OR b > d` isn't true, although it holds for every date that `b` could be [[Codd 1990, §23.4.1](bibliography.md#ref-codd1990)].

## Merging filters

A `WHERE` clause often combines conditions with `AND`, as in `WHERE e.course = 'DB' AND e.grade >= 8`.
The algebra can write such a filter as one selection on both predicates, combined with $\land$ (and).
It can also write it as two selections, one applied to the result of the other.
Both forms keep the same rows.
The order of the two selections doesn't matter either:

<div class="law"><span class="lname">filters merge</span><span class="lf">$\sigma_{p}(\sigma_{q}(T)) \equiv \sigma_{p \land q}(T) \equiv \sigma_{q}(\sigma_{p}(T))$</span></div>

With this law, you can split a `WHERE` condition into separate filters, merge separate filters into one, or reorder them, without changing the result.
It's the iterator law from [chapter 2](integers-and-iterators.md) applied to a bag of rows: there, `.filter(|&x| x > 1).filter(|&x| x < 4)` keeps the same elements as one `.filter` on both conditions.

The law follows from the definition by counting copies.
On each of the three sides, a tuple $t$ keeps all its $m_{T}(t)$ copies if both $p(t)$ and $q(t)$ hold, and has no copies otherwise.
Three-valued logic doesn't change that, because $p \land q$ is true only when both $p$ and $q$ are true.
Follow Ann's two DB attempts with $p$ as $\mathrm{e.grade} \geq 8$ and $q$ as $\mathrm{e.course} = \str{DB}$.
Both predicates hold for her second attempt, so all three sides keep it.
Her first attempt satisfies $q$ but fails $p$, so none of them keeps it.

A test checks the first equivalence with `assert_equivalent` from [chapter 4](relations.md):

```rust
let p = col("e.grade").ge(lit(8));
let q = col("e.course").eq(lit("DB"));
let lhs = select(select(exams(), q.clone()), p.clone());
let rhs = select(exams(), p.and(q));
assert_equivalent(&lhs, &rhs);
```

In [chapter 2](integers-and-iterators.md), swapping two filters was correct only when their closures had no side effects.
Predicates in `cod` have no side effects, but they can fail: adding a number to a string, for example, panics.
One filter can drop the rows on which the other would fail, so swapping them can turn a result into a failure.
A test checks this on a table where one column holds a number in one row and a string in another.
The definition of [equivalence](relations.md#equivalent-expressions) assumes that every predicate gives a result, so the law doesn't cover a predicate that can fail.
SQL predicates can fail in the same way, for example by dividing by zero.
In `WHERE e.grade <> 0 AND 10 / e.grade < 2`, the first condition looks like a guard for the second, but SQL doesn't promise to evaluate it first.
The SQL standard leaves it to each implementation whether it evaluates an expression from left to right, in particular when a part of it can raise an error [[ISO/IEC 9075-1:2023, §6.3.3.3](bibliography.md#ref-sql2023-1)].

A predicate can also call a function that may return different results for the same arguments [[ISO/IEC 9075-2:2023, §4.35.2](bibliography.md#ref-sql2023-2)], such as one that returns a random number.
Such a predicate breaks the other half of the assumption, that a predicate gives the same result each time.
Moving it changes how often it runs and on which rows, so it can change the result.

Selection drops rows but keeps every column.
The next chapter turns to the opposite operator, which keeps every row but drops columns.

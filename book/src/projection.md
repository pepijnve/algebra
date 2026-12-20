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
The subquery rewrites in chapter 14 use IS semantics to handle rows whose key is NULL correctly.

<!-- REVIEW: Citation: "Neumann calls this IS semantics" has no citation.
An earlier note pointed to Neumann 2025, section 2.2, and Neumann and Kemper 2015, section 2, but neither paper could be fetched to check the term and the sections (20 December 2026). Check against the PDFs before citing. -->

## Example

In Rust, `attrs(&[...])` builds a set of attribute names: the $A$ in $\Pi_{A}$.
It's a different thing from the method `.attrs()`, which returns $A(T)$, the attributes an expression produces.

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

<p class="tri-note">Six rows: 1 three times for Ann's exams, 2 twice for Bob's, and NULL for the exam without a student id.</p>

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

<p class="tri-note">Three rows: 1, 2 and NULL, each once.</p>

## Laws

<div class="law"><span class="lname">projections collapse</span><span class="lf">$\Pi_{A}(\Pi_{B}(T)) \equiv \Pi_{A}(T)$</span><span class="cond">if $A \subseteq B$</span></div>

Projecting to $B$ and then to $A$ gives the same rows as projecting to $A$ directly.
Count copies: each copy of a tuple $t$ in $T$ produces one copy of $(\mathrm{t.B}).A$ on the left, and one copy of $\mathrm{t.A}$ on the right.
When $A \subseteq B$, those are the same tuple, so every tuple of the result has the same number of copies on both sides.
The condition is needed because the outer projection can only keep columns that the inner one kept.

<div class="law"><span class="lname">deduplication is idempotent</span><span class="lf">$\Pi^{\mathrm{set}}_{A}(\Pi^{\mathrm{set}}_{A}(T)) \equiv \Pi^{\mathrm{set}}_{A}(T)$</span></div>

Removing duplicates a second time changes nothing.
After the first time, every tuple has exactly one copy, and the second $\Pi^{\mathrm{set}}$ keeps that copy.

<div class="law"><span class="lname">filter through projection</span><span class="lf">$\sigma_{p}(\Pi_{A}(T)) \equiv \Pi_{A}(\sigma_{p}(T))$</span><span class="cond">if $p$ reads only $A$</span></div>

A filter and a projection can swap places.
$\Pi$ never removes rows, and it works on each row by itself.
A predicate that reads only attributes in $A$ gives the same answer on $t$ as on $\mathrm{t.A}$.
Each copy of $t$ therefore produces one copy of $\mathrm{t.A}$ on both sides when the predicate holds, and none on either side when it doesn't.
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

## Simplifying a nested query

The filter law from chapter 5 and the laws above are already enough to simplify a nested query.
The query below keeps the DB exams with their student id and grade.
From those, it keeps the exams with a grade below 3, and then only the student id:

<div class="two">

<div class="code">
<div class="lab">Before</div>

```sql
SELECT t.sid
FROM (SELECT e.sid, e.grade
      FROM exams e
      WHERE e.course = 'DB') AS t
WHERE t.grade < 3
```

</div>

<div class="code">
<div class="lab">After</div>

```sql
SELECT e.sid
FROM exams e
WHERE e.course = 'DB' AND e.grade < 3
```

</div>

</div>

SQL needs a name, `t`, for the inner result before the outer query can read it.
The algebra nests the inner expression directly, so its attributes keep their names.
Each line below is equivalent to the line above it, by the law named next to it:

<div class="ladder long">
<ol class="equiv">
<li><span class="ex">$\Pi_{\mathrm{e.sid}}(\sigma_{\mathrm{e.grade} < 3}(\Pi_{\mathrm{e.sid}, \mathrm{e.grade}}(\sigma_{\mathrm{e.course} = \str{DB}}(\mathrm{exams}))))$</span><span class="why">start: the SQL before the rewrite</span></li>
<li><span class="ex">$\Pi_{\mathrm{e.sid}}(\Pi_{\mathrm{e.sid}, \mathrm{e.grade}}(\sigma_{\mathrm{e.grade} < 3}(\sigma_{\mathrm{e.course} = \str{DB}}(\mathrm{exams}))))$</span><span class="why">filter through projection: e.grade &lt; 3 reads only {e.sid, e.grade}</span></li>
<li><span class="ex">$\Pi_{\mathrm{e.sid}}(\sigma_{\mathrm{e.grade} < 3}(\sigma_{\mathrm{e.course} = \str{DB}}(\mathrm{exams})))$</span><span class="why">projections collapse: {e.sid} ⊆ {e.sid, e.grade}</span></li>
<li><span class="ex">$\Pi_{\mathrm{e.sid}}(\sigma_{\mathrm{e.grade} < 3 \land \mathrm{e.course} = \str{DB}}(\mathrm{exams}))$</span><span class="why">filters merge (chapter 5)</span></li>
</ol>
</div>

Each step looks at one part of the expression and checks one condition.
Both ends return three rows: `[e.sid: 1]` twice for Ann's DB exam, which is recorded twice, and `[e.sid: 2]` for Bob's DB exam.
A test builds every line and checks it against the next one with `assert_equivalent`.

In SQL, the same change removes the subquery and moves its condition into the outer `WHERE`.
It's safe for the same two reasons.
The outer condition reads only a column that the subquery keeps, and the subquery keeps one row for every exam it reads, because it has no `DISTINCT` or `GROUP BY`.
The SQL shows neither reason, and no rule names them, so you have to find and check both yourself.

With Rust iterators over a `Vec` of plain structs, as in chapter 2, the change looks like this:

```rust
// before
let db: Vec<(Option<i64>, i64)> = exams.iter()
    .filter(|e| e.course == "DB")
    .map(|e| (e.sid, e.grade))
    .collect();
let before: Vec<Option<i64>> = db.iter()
    .filter(|&&(_, grade)| grade < 3)
    .map(|&(sid, _)| sid)
    .collect();

// after
let after: Vec<Option<i64>> = exams.iter()
    .filter(|e| e.course == "DB" && e.grade < 3)
    .map(|e| e.sid)
    .collect();
```

The iterator version uses the same laws.
Merging the two `.filter` calls is the iterator law from chapter 2.
Moving the grade filter before the `.map` is the filter through projection law.
The compiler even checks part of its condition: a filter that read `course` wouldn't compile after the `.map`, because the tuples no longer have that field.
For a query over one table, iterators are as easy to change as the algebra.
The difference shows once a query combines tables, as the loops at the end of chapter 2 showed.
Chapter 9 rewrites a query with a join, using the same kind of small steps.

## Dropping a set projection

Collapsing projections is a law about two plain projections.
A tempting step applies it with a $\Pi^{\mathrm{set}}$ inside, which drops the deduplication:

<div class="f">$\Pi_{\mathrm{e.sid}}(\Pi^{\mathrm{set}}_{\mathrm{e.sid}, \mathrm{e.course}}(\mathrm{exams})) \not\equiv \Pi_{\mathrm{e.sid}}(\mathrm{exams})$</div>

In SQL, the left side is `SELECT t.sid FROM (SELECT DISTINCT e.sid, e.course FROM exams e) AS t`: each student's id once for every course they took.
The right side is `SELECT e.sid FROM exams e`, which drops the `DISTINCT` because the outer query doesn't have one.
Follow Ann.
She has three exam rows: two identical DB rows and one OS row.
$\Pi^{\mathrm{set}}$ keeps one row for each of her two courses, so the left side has `[e.sid: 1]` twice.
The right side keeps all three rows, so it has `[e.sid: 1]` three times.
The left side returns five rows and the right side six.

The test uses `assert_not_equivalent`, the counterpart of `assert_equivalent`.
It checks that the two sides return different bags, and prints the rows that only one side has, counting copies:

```rust
let sid = attrs(&["e.sid"]);
let lhs = project(set_project(exams(), attrs(&["e.sid", "e.course"])), sid.clone());
let rhs = project(exams(), sid);
assert_not_equivalent(&lhs, &rhs);
```

<div class="code out">
<div class="lab">Output</div>

```text
only in lhs:
only in rhs:
[e.sid: 1]
```

</div>

The extra row is Ann's duplicate DB exam.
Like cancelling a factor of 0 in chapter 2, the incorrect step looks like an ordinary application of a law.
The law it applies is about two plain projections, and here the inner projection removes duplicates.

The difference between the two projections matters later in the book.
The subquery rewrites in chapter 14 use $\Pi^{\mathrm{set}}$ to build a list of values without duplicates, and several of their laws are only valid *because* that list has no duplicates, the same way $x / x = 1$ needs $x \neq 0$.

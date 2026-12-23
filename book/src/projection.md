# Projection (Π)

Selection keeps some of the rows of its input.
Many queries also need only some of the columns.
To list the students who took an exam, for example, a query needs only the student id of each exam, not the course, the date or the grade.
SQL names the columns to keep in the `SELECT` list.
The algebra keeps them with *projection*, the operator that keeps some attributes of every row and drops the rest.
Its symbol is $\Pi$ (capital pi, for *projection*), with the attributes to keep in the subscript.
Codd's 1970 paper, which introduced the relational model, writes projection with a lowercase $\pi$ [[Codd 1970, §2.1.2](bibliography.md#ref-codd1970)].
This book follows Moerkotte and Neumann, who write $\Pi$.

Dropping columns can turn different rows into equal ones.
Because relations are bags, projection comes in two versions.
One keeps those duplicates, like a plain `SELECT`.
The other removes them, like `SELECT DISTINCT`.

## Example

In Rust, `project(input, attributes)` builds a projection, and `set_project` builds the version that removes duplicates.
The helper `attrs(&[...])` builds the set of attribute names to keep.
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

<p class="tri-note">Six rows, one for each exam: 1 three times for Ann's exams, 2 twice for Bob's, and NULL for the exam without a student id.</p>

The version that removes duplicates is written $\Pi^{\mathrm{set}}$:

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

Ann's three exams become three equal rows `[e.sid: 1]` once the course, the date and the grade are gone.
$\Pi$ keeps all three, and $\Pi^{\mathrm{set}}$ keeps one.
Codd's $\pi$ always removes duplicates, like $\Pi^{\mathrm{set}}$, because his relations are sets [[Codd 1970, §2.1.2](bibliography.md#ref-codd1970)].

## Definition

Write $\Pi_{A}(T)$ for the projection of $T$ onto a set of attributes $A \subseteq A(T)$.
The result has exactly the attributes in $A$.

The definition uses one more piece of notation.
For a tuple $t$, $t.A$ is $t$ restricted to the attributes in $A$.
For example, if $t$ is `[e.sid: 1, e.grade: 8]`, then $t.\{\mathrm{e.sid}\}$ is `[e.sid: 1]`.

<div class="law"><span class="lf">$\Pi_{A}(T) \coloneqq \{ t.A \mid t \in T \}$</span></div>

Every row of $T$ produces one row of the result, so the result has as many rows as $T$.
In the example, each of the six exams produces one row with only its student id.

$\Pi^{\mathrm{set}}_{A}(T)$ has the same attributes as $\Pi_{A}(T)$ and the same rows, but each row only once.
In terms of copies:

<div class="law"><span class="lf">$m_{\Pi^{\mathrm{set}}_{A}(T)}(t) \coloneqq 1 \text{ if } t \in \Pi_{A}(T) \text{, otherwise } 0$</span></div>

`[e.sid: 1]` has three copies in $\Pi_{\mathrm{e.sid}}(\mathrm{exams})$, and one in $\Pi^{\mathrm{set}}_{\mathrm{e.sid}}(\mathrm{exams})$.

## In Rust

Both versions share one struct, and its `distinct` flag says which one it is.
`t.project(&attrs)` computes $t.A$.
The set version keeps the tuples it has seen in a `BTreeSet`, and drops a tuple that is already in it:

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
        let projected = self.input.eval(env)
            .map(move |t| t.project(&attrs));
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

## NULL when removing duplicates

`exams` has only one exam without a student id, so the example doesn't show what $\Pi^{\mathrm{set}}$ does with two NULLs.
It keeps one, because removing duplicates treats NULL as a value that equals itself.
In `cod`, that follows from the code: `Value` derives `Eq`, so `Null == Null` in Rust, and the `BTreeSet` keeps one NULL row.
SQL's `DISTINCT` does the same.
SQL writes this comparison as `IS NOT DISTINCT FROM`.
Neumann calls it *IS semantics* [[Neumann and Kemper 2015, §2](bibliography.md#ref-neumann2015)]: "NULL is considered a dedicated value, and two NULLs compare as equal" [[Neumann 2025, §2.2](bibliography.md#ref-neumann2025)].

A predicate such as `e.sid = 1` compares with the three-valued `=` from [chapter 5](selection.md) instead, where NULL equals nothing.

## Collapsing projections

Two projections in a row can collapse into one:

<div class="law"><span class="lname">projections collapse</span><span class="lf">$\Pi_{A}(\Pi_{B}(T)) \equiv \Pi_{A}(T)$</span><span class="cond">if $A \subseteq B$</span></div>

Count copies.
Each copy of a tuple $t$ in $T$ produces one copy of $(t.B).A$ on the left, and one copy of $t.A$ on the right.
When $A \subseteq B$, those are the same tuple, so every tuple of the result has the same number of copies on both sides.
Follow Ann's OS exam with $A = \{\mathrm{e.sid}\}$ and $B = \{\mathrm{e.sid}, \mathrm{e.course}\}$.
The inner projection turns it into `[e.course: 'OS', e.sid: 1]`, and the outer one into `[e.sid: 1]`, which is what the right side produces from it directly.
The condition is needed because the outer projection can only keep attributes that the inner one kept.

Removing duplicates twice is the same as removing them once:

<div class="law"><span class="lname">deduplication is idempotent</span><span class="lf">$\Pi^{\mathrm{set}}_{A}(\Pi^{\mathrm{set}}_{A}(T)) \equiv \Pi^{\mathrm{set}}_{A}(T)$</span></div>

After the inner $\Pi^{\mathrm{set}}_{A}$, every row has one copy.
The outer one keeps that copy, by the definition, so each row still has one copy.
A test checks both laws on the example tables with `assert_equivalent`.

## Filters and projections

A filter and a projection can swap places:

<div class="law"><span class="lname">filter through projection</span><span class="lf">$\sigma_{p}(\Pi_{A}(T)) \equiv \Pi_{A}(\sigma_{p}(T))$</span><span class="cond">if $p$ reads only $A$</span></div>

$\Pi$ never removes rows, and it works on each row by itself.
A predicate that reads only attributes in $A$ gives the same answer on $t$ as on $t.A$.
Each copy of $t$ therefore produces one copy of $t.A$ on both sides when the predicate holds, and none on either side when it doesn't.
Follow Ann's OS exam with $A = \{\mathrm{e.sid}, \mathrm{e.grade}\}$ and $p$ as $\mathrm{e.grade} \geq 8$.
Its grade is 6, so the left side drops `[e.grade: 6, e.sid: 1]` after projecting, and the right side drops the exam before projecting.

Read from left to right, the condition always holds, because above $\Pi_{A}$ only the attributes in $A$ exist.
Read from right to left, it says that a filter can move above a projection only if it doesn't read an attribute the projection drops.
The same law holds for $\Pi^{\mathrm{set}}$.
Rows that agree on $A$ either all pass the filter or all fail it, so removing duplicates before or after the filter gives the same result.

```rust
// σ_p(Π_A(T)) ≡ Π_A(σ_p(T))   if p reads only A
let a = attrs(&["e.sid", "e.grade"]);
let p = col("e.grade").ge(lit(8));
let lhs = select(project(exams(), a.clone()), p.clone());
let rhs = project(select(exams(), p.clone()), a.clone());
assert_equivalent(&lhs, &rhs);
```

## Simplifying a nested query

With filters merge from [chapter 5](selection.md) and the laws above, a nested query can be simplified step by step.
The query below keeps the DB exams with their student id and grade.
From those, it keeps the exams with a grade of 8 or more, and then only the student id:

<div class="two">

<div class="code">
<div class="lab">Before</div>

```sql
SELECT t.sid
FROM (SELECT e.sid, e.grade
      FROM exams e
      WHERE e.course = 'DB') AS t
WHERE t.grade >= 8
```

</div>

<div class="code">
<div class="lab">After</div>

```sql
SELECT e.sid
FROM exams e
WHERE e.course = 'DB'
  AND e.grade >= 8
```

</div>

</div>

SQL needs a name, `t`, for the inner result before the outer query can read it.
The algebra nests the inner expression directly, so its attributes keep their names.
In the ladder below, each line is equivalent to the line above it, by the law named under it:

<div class="ladder long">
<ol class="equiv">
<li><span class="ex">$\Pi_{\mathrm{e.sid}}(\sigma_{\mathrm{e.grade} \geq 8}(\Pi_{\mathrm{e.sid}, \mathrm{e.grade}}(\sigma_{\mathrm{e.course} = \str{DB}}(\mathrm{exams}))))$</span><span class="why">start: the SQL before the rewrite</span></li>
<li><span class="ex">$\Pi_{\mathrm{e.sid}}(\Pi_{\mathrm{e.sid}, \mathrm{e.grade}}(\sigma_{\mathrm{e.grade} \geq 8}(\sigma_{\mathrm{e.course} = \str{DB}}(\mathrm{exams}))))$</span><span class="why">filter through projection: e.grade &lt; 3 reads only {e.sid, e.grade}</span></li>
<li><span class="ex">$\Pi_{\mathrm{e.sid}}(\sigma_{\mathrm{e.grade} \geq 8}(\sigma_{\mathrm{e.course} = \str{DB}}(\mathrm{exams})))$</span><span class="why">projections collapse: {e.sid} ⊆ {e.sid, e.grade}</span></li>
<li><span class="ex">$\Pi_{\mathrm{e.sid}}(\sigma_{\mathrm{e.grade} \geq 8 \land \mathrm{e.course} = \str{DB}}(\mathrm{exams}))$</span><span class="why">filters merge (<a href="selection.html">chapter 5</a>)</span></li>
</ol>
</div>

Each step looks at one part of the expression and checks one condition.
A test builds every line and checks it against the next one with `assert_equivalent`.
Both ends return two rows: `[e.sid: 1]` for Ann's second DB attempt and `[e.sid: 2]` for Bob's DB exam.

In SQL, the same change removes the subquery and moves its condition into the outer `WHERE`.
It's correct for the same two reasons.
The outer condition reads only a column that the subquery keeps.
The subquery keeps one row for every exam it reads, because it has no `DISTINCT` or `GROUP BY`.
The SQL shows neither reason, so you have to find and check both yourself.

With Rust iterators over a `Vec` of plain structs, as in [chapter 2](integers-and-iterators.md), the change looks like this:

```rust
// before
let db: Vec<(Option<i64>, i64)> = exams.iter()
    .filter(|e| e.course == "DB")
    .map(|e| (e.sid, e.grade))
    .collect();
let before: Vec<Option<i64>> = db.iter()
    .filter(|&&(_, grade)| grade >= 8)
    .map(|&(sid, _)| sid)
    .collect();

// after
let after: Vec<Option<i64>> = exams.iter()
    .filter(|e| e.course == "DB" && e.grade >= 8)
    .map(|e| e.sid)
    .collect();
```

The iterator version uses the same laws.
Merging the two `.filter` calls is the iterator law from [chapter 2](integers-and-iterators.md).
Moving the grade filter before the `.map` is the filter through projection law.
The compiler checks part of its condition: a filter that read `course` wouldn't compile after the `.map`, because the tuples no longer have that field.
For a query over one table, iterators are as easy to change as the algebra.
The iterator laws of [chapter 2](integers-and-iterators.md) cover a chain of adaptors over one collection, though, not code that combines two collections.
[Chapter 9](rewriting-a-query.md) rewrites a query that joins two tables, with the same kind of small steps.

## Dropping a set projection

Projections collapse is a law about two plain projections.
A plausible step applies it when the inner projection is a $\Pi^{\mathrm{set}}$:

<div class="f">$\Pi_{\mathrm{e.sid}}(\Pi^{\mathrm{set}}_{\mathrm{e.sid}, \mathrm{e.course}}(\mathrm{exams})) \not\equiv \Pi_{\mathrm{e.sid}}(\mathrm{exams})$</div>

The step would save the work of removing duplicates, which means sorting or hashing every row, as [chapter 4](relations.md) described.
In SQL, the left side is a `SELECT t.sid` over the subquery `SELECT DISTINCT e.sid, e.course FROM exams e`: each student's id once for every course they took.
The right side is `SELECT e.sid FROM exams e`, which drops the `DISTINCT`, because the outer query doesn't have one.

Follow Ann.
She has three exam rows: two attempts at DB and one OS exam.
Without the date and the grade, her two attempts become the same row, `[e.course: 'DB', e.sid: 1]`.
$\Pi^{\mathrm{set}}$ keeps one row for each of her two courses, so the left side has `[e.sid: 1]` twice.
The right side keeps all three exam rows, so it has `[e.sid: 1]` three times.
The left side returns five rows and the right side six.
A test shows the difference with `assert_not_equivalent`, the counterpart of `assert_equivalent` from [chapter 4](relations.md).
It checks that two expressions return different bags, and prints the rows that only one side has, counting copies:

```rust
let sid = attrs(&["e.sid"]);
let course = attrs(&["e.sid", "e.course"]);
let lhs = project(set_project(exams(), course), sid.clone());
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

The extra row on the right comes from Ann's second DB attempt.
Like cancelling a factor of 0 in [chapter 2](integers-and-iterators.md), the incorrect step looks like an ordinary application of a law.
The law it applies is about two plain projections, and here the inner projection removes duplicates.

The subquery rewrites from [chapter 14](general-unnesting.md) on use $\Pi^{\mathrm{set}}$ to build a list of values without duplicates.
Some of their laws hold only because that list has no duplicates, the way $x / x = 1$ needs $x \neq 0$.

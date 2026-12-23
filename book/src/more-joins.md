# More kinds of join (⋉ ▷ ⟕)

The introduction asked which students took at least one exam, with an `IN` subquery:

```sql
SELECT s.name
FROM students s
WHERE s.id IN (SELECT e.sid FROM exams e)
```

The operators so far can't express that query.
The join from [chapter 8](joins.md) produces a row for every matching exam, so Ann comes back three times.
Removing the copies with $\Pi^{\mathrm{set}}$ afterwards looked like a fix, until the introduction added a second student called Ann.
`IN` keeps each student once if the student has at least one match.
The algebra has an operator for exactly that: the *semi join*, written $\ltimes$.
This chapter introduces it together with two more kinds of join that SQL writes in other ways: the *anti join* $\antijoin$, for `NOT EXISTS`, and the *left outer join* $\leftouterjoin$, for `LEFT JOIN`.

## Example

In Rust, `semi_join(left, right, predicate)` builds a semi join, with the same arguments as `join`.

<div class="tri">
<figure>
<figcaption>SQL</figcaption>

```sql
SELECT * FROM students s
WHERE s.id IN (
  SELECT e.sid FROM exams e)
```

</figure>
<figure class="alg">
<figcaption>Algebra</figcaption>

<div class="f">$\mathrm{students} \ltimes_{\mathrm{s.id} = \mathrm{e.sid}} \mathrm{exams}$</div>

</figure>
<figure>
<figcaption>Rust</figcaption>

```rust
semi_join(students(), exams(),
          col("s.id").eq(col("e.sid")))
```

</figure>
</div>

<p class="tri-note">Two rows: Ann and Bob, once each, with only the attributes of <code>students</code>.</p>

Ann has three matching exams and Bob two, but the semi join keeps each of them once.
Cid has no exams, and Dee's NULL id matches nothing, so neither is in the result.

## Definition

Each kind of join is defined by what it produces for one left row $l$, given the right rows that match $l$.
The definitions name that bag of matches first:

<div class="law"><span class="lf">$M(l) \coloneqq \{ r \mid r \in R, p(l \circ r) \}$</span></div>

For Ann, $M(l)$ holds her three exams.
For Cid, it's empty.
In these terms, the inner join from [chapter 8](joins.md) produces $l \circ r$ for every $r$ in $M(l)$.

The semi join produces $l$ once if it has at least one match.
The anti join produces $l$ once if it has none:

<div class="law"><span class="lf">$L \ltimes_{p} R \coloneqq \{ l \mid l \in L, M(l) \neq \emptyset \}$</span></div>

<div class="law"><span class="lf">$L \antijoin_{p} R \coloneqq \{ l \mid l \in L, M(l) = \emptyset \}$</span></div>

Both keep only the attributes of the left side: $A(L \ltimes_{p} R) \coloneqq A(L)$, and the same for $\antijoin$.
"Once" means once for each copy of $l$ in $L$: a semi join never produces more copies of a left row than $L$ has.

The left outer join behaves like the inner join, except for a left row without matches.
It keeps such a row once, extended with NULL for every attribute of $R$.
Write $\mathrm{null}_{R}$ for that tuple of NULLs, and $M'(l)$ for the matches with that one replacement:

<div class="law"><span class="lf">$M'(l) \coloneqq M(l) \text{ if } M(l) \neq \emptyset \text{, otherwise } \{ \mathrm{null}_{R} \}$</span></div>

<div class="law"><span class="lf">$L \leftouterjoin_{p} R \coloneqq \{ l \circ r \mid l \in L, r \in M'(l) \}$</span></div>

Its attributes are those of the inner join: $A(L \leftouterjoin_{p} R) \coloneqq A(L) \cup A(R)$.

## In Rust

All four kinds share the `Join` struct from [chapter 8](joins.md).
Its `kind` field holds one of the variants of `JoinKind`:

```rust
pub enum JoinKind {
    Inner,       // ⋈
    Semi,        // ⋉
    Anti,        // ▷
    LeftOuter,   // ⟕
    // ...
}
```

Every kind computes the matches $M(l)$ with the same code, and the kinds differ only in the final `match` of `combine`:

```rust
match j.kind {
    JoinKind::Inner => matches,
    JoinKind::Semi =>
        if matches.is_empty() { vec![] } else { vec![l.clone()] },
    JoinKind::Anti =>
        if matches.is_empty() { vec![l.clone()] } else { vec![] },
    JoinKind::LeftOuter =>
        if matches.is_empty() { vec![padded(j, l)] } else { matches },
    // ...
}
```

`padded(j, l)` is $l \circ \mathrm{null}_{R}$.
`anti_join` and `left_outer_join` build the other two kinds, like `semi_join`.

## The four kinds side by side

The table applies each kind to `students` and `exams`, on $\mathrm{s.id} = \mathrm{e.sid}$:

| Kind                 | SQL                | Output for a left row $l$                        | Result             |
|----------------------|--------------------|--------------------------------------------------|--------------------|
| $L \bowtie R$        | `JOIN`             | $l \circ r$ for every $r$ in $M(l)$              | 5 rows             |
| $L \ltimes R$        | `IN`, `EXISTS`     | $l$ once, if $M(l) \neq \emptyset$               | Ann, Bob           |
| $L \antijoin R$      | `NOT EXISTS`       | $l$ once, if $M(l) = \emptyset$                  | Cid, Dee           |
| $L \leftouterjoin R$ | `LEFT JOIN`        | as $\bowtie$, or $l \circ \mathrm{null}_{R}$     | 7 rows             |

The inner join pairs Ann with her three exams and Bob with his two.
Cid has no exams, and Dee's NULL id matches nothing, so the anti join keeps those two.
The left outer join returns the five rows of the inner join, plus one row each for Cid and Dee, with NULL in every attribute of `exams`.

## Rewriting IN as a join

The introduction turned the `IN` query into a join and removed the extra copies with `DISTINCT`.
In the algebra, the `IN` query is $\Pi_{\mathrm{s.name}}(\mathrm{students} \ltimes_{\mathrm{s.id} = \mathrm{e.sid}} \mathrm{exams})$, and the `DISTINCT` query is $\Pi^{\mathrm{set}}_{\mathrm{s.name}}(\mathrm{students} \bowtie_{\mathrm{s.id} = \mathrm{e.sid}} \mathrm{exams})$.
A rewrite between them would let the optimizer use every join algorithm and join order that [chapter 8](joins.md)'s laws allow for inner joins.

The law that relates them needs one more term.
A *key* of a table is a set of attributes that no two of its rows share.
In `students`, `s.id` is a key, because every student has their own id.
A database enforces a key with a `PRIMARY KEY` or `UNIQUE` constraint, so it holds whatever data the table contains.

<div class="law"><span class="lname">semi join as a join</span><span class="lf">$\Pi_{A}(L \ltimes_{p} R) \equiv \Pi^{\mathrm{set}}_{A}(L \bowtie_{p} R)$</span><span class="cond">if $A \subseteq A(L)$ and $A$ contains a key of $L$</span></div>

Count copies.
Because $A$ contains a key, every row $l$ of $L$ has its own $l.A$, and has one copy.
On the left, $l.A$ has one copy if $l$ has a match, and none otherwise.
On the right, the join produces one row for every match of $l$, and each of those rows has $l.A$ as its projection, because $A \subseteq A(L)$.
$\Pi^{\mathrm{set}}$ keeps one copy of $l.A$ if there is at least one match, and none otherwise, which is the same count.

The `DISTINCT` query projects to $A = \{\mathrm{s.name}\}$.
On the example tables, no two students share a name, so the two queries return the same rows.
The name isn't a key, though: nothing stops two students from sharing one, so the condition fails.

The introduction's counterexample adds one student to the tables, in this example only: a second Ann, with id 4 and one exam.
Follow the two Anns.
On the left, each of them has a match, so the semi join keeps both, and the projection to `s.name` keeps both rows `[s.name: 'Ann']`.
On the right, the join produces three rows for the first Ann and one for the second, all with `[s.name: 'Ann']`, and $\Pi^{\mathrm{set}}$ keeps one.
The test compares the two with `assert_not_equivalent`, the `IN` query as `lhs`:

<div class="code out">
<div class="lab">Output</div>

```text
only in lhs:
[s.name: 'Ann']
only in rhs:
```

</div>

The fix the introduction mentioned keeps `s.id` next to `s.name` until the copies are gone.
$\{\mathrm{s.id}, \mathrm{s.name}\}$ contains the key `s.id`, so the law applies with that $A$.
Projecting both sides to `s.name` afterwards keeps them equivalent, by projections collapse from [chapter 6](projection.md):

<div class="f">$\Pi_{\mathrm{s.name}}(\mathrm{students} \ltimes_{\mathrm{s.id} = \mathrm{e.sid}} \mathrm{exams}) \equiv \Pi_{\mathrm{s.name}}(\Pi^{\mathrm{set}}_{\mathrm{s.id}, \mathrm{s.name}}(\mathrm{students} \bowtie_{\mathrm{s.id} = \mathrm{e.sid}} \mathrm{exams}))$</div>

In SQL, that's `SELECT s.name` over the subquery `SELECT DISTINCT s.id, s.name FROM students s JOIN exams e ON s.id = e.sid`.
A test checks it on the tables with the second Ann, where it returns Ann twice and Bob once, like the `IN` query.

Codd used the same kind of example in 1990, with a duplicate row in a table of warehouses, to argue that tables should never contain duplicates [[Codd 1990, §23.3.1](bibliography.md#ref-codd1990)].
The law takes the other route: it keeps bags, and states the condition under which the rewrite is correct.

## Loops over students and exams

The `IN` query can also be written as Rust code over plain structs, with integer ids for the rows, so without Dee and the exam whose `sid` is NULL.
Here are two ways to find the students who took at least one exam:

```rust
// Version 1: nested loops, stop at the first match
let mut out = vec![];
for s in &students {
    for e in &exams {
        if e.sid == s.id { out.push(s.clone()); break; }
    }
}

// Version 2: index the students by id, then walk the exams
let by_id: HashMap<_, _> = students.iter().map(|s| (s.id, s)).collect();
let out: Vec<_> = exams.iter()
    .filter_map(|e| by_id.get(&e.sid))
    .map(|s| (*s).clone())
    .collect();
```

Version 2 is a plausible optimization of version 1.
Version 1 compares every student with every exam.
Version 2 builds the map once and then does one lookup per exam, so its work grows with the sum of the two table sizes instead of their product.

With the operators of this chapter, each version has a name.
Version 1 produces each student once if it finds a match, because the `break` leaves the inner loop at the first matching exam.
That's $\mathrm{students} \ltimes_{\mathrm{s.id} = \mathrm{e.sid}} \mathrm{exams}$.
Version 2 has no such stop: it produces a student once for every matching exam, which is $l$ for every $r$ in $M(l)$.
That's the inner join, projected to the attributes of `students`.
Ann has three matching exams, so she appears once in version 1 and three times in version 2.

The names also explain a difference that the example tables don't show.
Suppose a student Eve shares Ann's id 1, in this example only.
Collecting into a `HashMap` keeps only the last student inserted for a key, so version 2 loses Ann, while version 1 returns both.
The inner join keeps both students too, so version 2 matches the join only when `s.id` is a key of `students`.
The two versions also return the students in a different order.
Version 1 follows the order of `students`, because its outer loop runs over the students.
Version 2 follows the order of `exams`.
The order doesn't matter in the algebra, because bags have no order.
A test runs both versions and checks each of these differences.

Finding these differences in the loops means tracing control flow, iteration order and the map's overwrite behaviour by hand.
In the algebra, the two versions differ the way $\ltimes$ and $\bowtie$ do.
Semi join as a join says what version 2 would need to return the same rows as version 1: removing the copies with $\Pi^{\mathrm{set}}$, over attributes that contain a key of `students`.

## Filters and outer joins

[Chapter 8](joins.md) pushed a filter into one side of an inner join, and [chapter 9](rewriting-a-query.md) derived the same law for the right side.
For a left outer join, the left side still works: a filter that reads only $A(L)$ decides on each left row, and the outer join treats each left row on its own.
The right side doesn't.

A plausible rewrite pushes a filter on the grade into the right side of an outer join, so the join has fewer exams to look at:

<div class="f">$\sigma_{\mathrm{e.grade} \geq 8}(\mathrm{students} \leftouterjoin_{\mathrm{s.id} = \mathrm{e.sid}} \mathrm{exams}) \not\equiv \mathrm{students} \leftouterjoin_{\mathrm{s.id} = \mathrm{e.sid}} \sigma_{\mathrm{e.grade} \geq 8}(\mathrm{exams})$</div>

Follow Cid.
On the left, the outer join gives him one row with NULL for every exam attribute.
`NULL >= 8` is unknown, so the filter drops that row.
On the right, Cid still has no matching exam after the filter, so the outer join adds his row with NULLs, and nothing removes it.
Dee is in the same position.
The test projects both sides to `s.name` and `e.course`, to keep the printed rows short, and shows the two extra rows on the right:

```rust
let on = col("s.id").eq(col("e.sid"));
let good = col("e.grade").ge(lit(8));
let short = attrs(&["s.name", "e.course"]);
let lhs = select(left_outer_join(students(), exams(), on.clone()), good.clone());
let rhs = left_outer_join(students(), select(exams(), good), on);
assert_not_equivalent(&project(lhs, short.clone()), &project(rhs, short));
```

<div class="code out">
<div class="lab">Output</div>

```text
only in lhs:
only in rhs:
[e.course: NULL, s.name: 'Cid']
[e.course: NULL, s.name: 'Dee']
```

</div>

Both sides agree on Ann's second DB attempt and Bob's DB exam.
The difference lies in the rows that the outer join pads with NULLs.
A filter above the join sees those rows, and a filter inside the right side runs before they exist.

> HyPer has two more kinds of join, which `cod` also implements.
> The *single join* is for scalar subqueries, which must return at most one row [[Neumann et al. 2017, §3.2](bibliography.md#ref-neumann2017)].
> The *mark join* is for predicate subqueries such as `EXISTS` that a semi join can't express, for example inside a disjunction [[Neumann et al. 2017, §3.3](bibliography.md#ref-neumann2017)].
> The rest of this book doesn't need them.

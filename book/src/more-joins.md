# More kinds of join (⋉ ▷ ⟕)

SQL hides several kinds of join in its syntax.
`EXISTS` is a semi join, `NOT EXISTS` is an anti join, and `LEFT JOIN` is a left outer join.
HyPer treats them all as first-class join operators, and that's what lets subqueries turn into joins.

## Definition

Each kind of join is defined by what it outputs for one left row $l$, given the right rows that match $l$.
The definitions name that bag of matches first:

<div class="law"><span class="lf">$M(l) \coloneqq \{ r \mid r \in R, p(l \circ r) \}$</span></div>

The inner join from chapter 8 outputs $l \circ r$ for every match.
The semi join $\ltimes$ outputs $l$ once if it has at least one match.
The anti join $\antijoin$ outputs $l$ once if it has none:

<div class="law"><span class="lf">$L \ltimes_{p} R \coloneqq \{ l \mid l \in L, M(l) \neq \emptyset \}$</span></div>

<div class="law"><span class="lf">$L \antijoin_{p} R \coloneqq \{ l \mid l \in L, M(l) = \emptyset \}$</span></div>

Both keep only the attributes of the left side: $A(L \ltimes_{p} R) \coloneqq A(L)$, and the same for $\antijoin$.

The left outer join $\leftouterjoin$ behaves like the inner join, except for a left row without matches.
Such a row is kept once, extended with NULL for every attribute of $R$.
Write $\mathrm{null}_{R}$ for that tuple of NULLs:

<div class="law"><span class="lf">$L \leftouterjoin_{p} R \coloneqq \{ l \circ r \mid l \in L, r \in M'(l) \}$</span></div>

<div class="law"><span class="lf">$M'(l) \coloneqq M(l) \text{ if } M(l) \neq \emptyset, \text{ otherwise } \{ \mathrm{null}_{R} \}$</span></div>

Its attributes are those of the inner join: $A(L \leftouterjoin_{p} R) \coloneqq A(L) \cup A(R)$.

## In Rust

In the library, all four kinds share the `Join` struct from chapter 8.
Its `kind` field holds one of the variants of `JoinKind`:

```rust
pub enum JoinKind {
    Inner,       // ⋈
    Semi,        // ⋉
    Anti,        // ▷
    LeftOuter,   // ⟕
}
```

Every kind uses the same code for finding the matches $M(l)$.
They differ only in the final `match`:

```rust
match j.kind {
    JoinKind::Inner => matches,
    JoinKind::Semi => if matches.is_empty() { vec![] } else { vec![l.clone()] },
    JoinKind::Anti => if matches.is_empty() { vec![l.clone()] } else { vec![] },
    JoinKind::LeftOuter => {
        if matches.is_empty() {
            let nulls = /* NULL for every right attribute */;
            vec![l.concat(&nulls)]
        } else {
            matches
        }
    }
}
```

Because every join kind shares the same matching logic, many rewrite rules can be written once for every join kind.
You can state a law about "a join" and then only check whether it cares which rows survive.
You'll see this in chapter 13, where one law covers `EXISTS`, `NOT EXISTS` and `LATERAL` alike.

<!-- REVIEW: Promise check: chapter 13 states predicate pull-up for every join kind, but only shows EXISTS.
Show NOT EXISTS and LATERAL there too, or soften this sentence. -->

## Example

The last column applies each kind to `students` and `exams` from chapter 8, joined on `s.id = e.sid`:

| Kind                 | SQL              | Output for a left row l with matches M | Students ⋯ exams  |
|----------------------|------------------|----------------------------------------|-------------------|
| $L \bowtie R$        | JOIN             | l ∘ r for every r in M                 | 5 rows            |
| $L \ltimes R$        | WHERE EXISTS     | l once, if M is not empty              | 2 rows (Ann, Bob) |
| $L \antijoin R$      | WHERE NOT EXISTS | l once, if M is empty                  | 2 rows (Cid, Dee) |
| $L \leftouterjoin R$ | LEFT JOIN        | like ⋈, or l ∘ NULLs if M is empty     | 7 rows            |

<div class="tri">
<figure>
<figcaption>SQL</figcaption>

```sql
SELECT * FROM students s
WHERE EXISTS (
  SELECT * FROM exams e
  WHERE s.id = e.sid)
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

The counts follow from the matches.
Ann and Bob have exams, so the semi join keeps them, once each.
Cid has no exams, and Dee's NULL id matches nothing, so the anti join keeps those two.
The left outer join returns the five inner join rows, plus one row each for Cid and Dee with NULL in every exam column, which makes seven.

<!-- REVIEW: Missing callback: version 1 of the loop example in chapter 2 behaves like this semi join, and version 2 like the inner join.
Revisit that example here and show that the definitions make the difference visible ("l once" versus "l ∘ r for every match").
Ann appears once in one and three times in the other.
That answers chapter 2's claim that there is "no small law to apply". -->

> HyPer has two more kinds.
> The single join is for scalar subqueries, which must return at most one row [[Neumann et al. 2017, §3.2](bibliography.md#ref-neumann2017)].
> The mark join is for predicate subqueries such as `EXISTS` that a semi join can't express, for example inside a disjunction [[Neumann et al. 2017, §3.3](bibliography.md#ref-neumann2017)].
> The `cod` library doesn't implement them.

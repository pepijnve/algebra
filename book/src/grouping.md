# Grouping (Γ)

$\Gamma$ (gamma) groups rows by some attributes and computes aggregates per group.
The subscript lists the grouping attributes, then a semicolon, then the aggregates with their output names.

## Definition

Write $\Gamma_{A; a:f}(T)$ for grouping $T$ by the attributes $A \subseteq A(T)$ and computing the aggregate $f$ into a new attribute $a$.
Several aggregates are separated by commas.
The definition first names the group that belongs to a key $g$: every row of $T$ whose grouping attributes equal $g$.

<div class="law"><span class="lf">$G(g) \coloneqq \{ t \mid t \in T, \mathrm{t.A} = g \}$</span></div>

The result has the grouping attributes, plus one attribute for each aggregate.

The rows are built from the keys:

<div class="law"><span class="lf">$\Gamma_{A; a:f}(T) \coloneqq \{ g \circ [a: f(G(g))] \mid g \in \Pi^{\mathrm{set}}_{A}(T) \}$</span></div>

The keys come from $\Pi^{\mathrm{set}}_{A}(T)$ from chapter 7, so each distinct key produces exactly one row.
That row is the key, extended with the aggregate computed over the key's group.
The $=$ in $\mathrm{t.A} = g$ uses IS semantics, like deduplication in chapter 7: the rows with a NULL key form one group, which is also what SQL does.

When $A$ is empty, every row has the same empty key.
The definition then needs one addition, described in the section on the empty group below.

## In Rust

The `GroupBy` struct holds the input, the grouping attributes and a list of aggregates with their output names.
The implementation collects the rows into a `BTreeMap` keyed by $\mathrm{t.A}$.
Because `Null == Null` for `Value`, all rows with a NULL key land in the same group.

```rust
pub struct GroupBy {
    pub input: Rel,                // T
    pub group: Attrs,              // A
    pub aggs: Vec<(Attr, Agg)>,    // a:f, ...
}

impl Relation for GroupBy {
    fn eval(&self, env: &Tuple) -> Box<dyn Iterator<Item = Tuple>> {
        let mut groups: BTreeMap<Tuple, Vec<Tuple>> = BTreeMap::new();
        for t in self.input.eval(env) {
            groups.entry(t.project(&self.group)).or_default().push(t);   // G(g)
        }
        if self.group.is_empty() && groups.is_empty() {
            groups.insert(Tuple::empty(), vec![]);     // SQL: one row, even for no input
        }
        // ... compute each aggregate per group: g ∘ [a: f(G(g))]
    }
}
```

## Example

<div class="tri">
<figure>
<figcaption>SQL</figcaption>

```sql
SELECT e.sid, count(*) AS n
FROM exams e
GROUP BY e.sid
```

</figure>
<figure class="alg">
<figcaption>Algebra</figcaption>

<div class="f">$\Gamma_{\mathrm{e.sid} ; n : \mathrm{count}(\text{*})}(\mathrm{exams})$</div>

</figure>
<figure>
<figcaption>Rust</figcaption>

```rust
group_by(exams(), attrs(&["e.sid"]),
         vec![("n", Agg::CountStar)])
```

</figure>
</div>

<div class="code out">
<div class="lab">Output</div>

```text
[e.sid: NULL, n: 1]
[e.sid: 1, n: 3]
[e.sid: 2, n: 2]
```

</div>

## The empty group is special

Without `GROUP BY`, SQL returns exactly one row, even when the input is empty.
Grouping by nothing, $\Gamma_{\emptyset}$, does the same.
When the input has rows, they all have the same empty key, so they form one group.
When the input has no rows, there are no keys at all, so the code above inserts one empty group by hand.
In the Rust column, the filter is written `100 < e.grade` because the library only has a less-than builder.

<div class="tri">
<figure>
<figcaption>SQL</figcaption>

```sql
SELECT count(*) AS n
FROM exams e
WHERE e.grade > 100
```

</figure>
<figure class="alg">
<figcaption>Algebra</figcaption>

<div class="f">$\Gamma_{\emptyset ; n : \mathrm{count}(\text{*})}(\sigma_{\mathrm{e.grade} > 100}(\mathrm{exams}))$</div>

</figure>
<figure>
<figcaption>Rust</figcaption>

```rust
group_by(select(exams(), lit(100).lt(col("e.grade"))),
         attrs(&[]), vec![("n", Agg::CountStar)])
```

</figure>
</div>

<p class="tri-note">One row: <code>[n: 0]</code>.</p>

The value of an aggregate on no rows, written $f(\emptyset)$, is 0 for `count` and NULL for `sum`, `min` and `max`.
The library exposes it as `Agg::empty_value()`.
The difference between count and the other aggregates causes a well-known mistake when rewriting subqueries, called the *count bug*.
Chapter 15 explains it, and it's the reason one law in that chapter is more involved than the others.

<!-- REVIEW: Citation: the count bug needs a source.
DataFusion's decorrelate.rs cites Ganski and Wong, Optimization of Nested SQL Queries Revisited (SIGMOD 1987). -->

Written as a definition, the empty group adds one case to the rows of $\Gamma$:

<div class="law"><span class="lf">$\Gamma_{\emptyset; a:f}(T) \coloneqq \{ [a: f(\emptyset)] \}$</span><span class="cond">if $T$ is empty</span></div>

# Grouping (Γ)

Every operator so far produces one row for each input row, or for each pair of input rows.
A question such as "how many exams did each student take?" needs one row for each student instead, computed from all of that student's exams.
SQL answers it with `GROUP BY` and an aggregate function such as `count(*)`.
The algebra answers it with *grouping*, the operator that sorts the rows of its input into groups with equal values in some attributes, and computes aggregates for each group.
Its symbol is $\Gamma$ (capital gamma, for *grouping*).
The subscript lists the grouping attributes, then a semicolon, then each aggregate with the name of the attribute it produces.

## Example

In Rust, `group_by(input, attributes, aggregates)` builds a grouping.
Each aggregate is a pair of a name and an `Agg`, such as `Agg::CountStar` for `count(*)`.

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

Three rows come back, one for each distinct student id in `exams`.
Ann has three exams, both copies of her DB exam included, and Bob has two.
The exam without a student id forms a group of its own, with NULL as its key.
Cid and Dee have no exam rows, so they have no group.

## Definition

Write $\Gamma_{A; a:f}(T)$ for grouping $T$ by the attributes $A \subseteq A(T)$ and computing the aggregate $f$ into a new attribute $a$.
Several aggregates are separated by commas.
The result has the grouping attributes, plus one attribute for each aggregate.

The definition first names the group of a key $g$: the rows of $T$ whose grouping attributes equal $g$.
It uses $t.A$ from [chapter 6](projection.md), the tuple $t$ restricted to the attributes in $A$:

<div class="law"><span class="lf">$G(g) \coloneqq \{ t \mid t \in T, t.A = g \}$</span></div>

The rows of the result are then built from the keys:

<div class="law"><span class="lf">$\Gamma_{A; a:f}(T) \coloneqq \{ g \circ [a: f(G(g))] \mid g \in \Pi^{\mathrm{set}}_{A}(T) \}$</span></div>

The keys come from $\Pi^{\mathrm{set}}_{A}(T)$, the projection that removes duplicates ([chapter 6](projection.md)), so each distinct key produces one row.
That row is the key, extended with the aggregate computed over the key's group.
In the example, the key `[e.sid: 1]` has a group of Ann's three exams, so it produces `[e.sid: 1, n: 3]`.

The $=$ in $t.A = g$ compares with IS semantics, like $\Pi^{\mathrm{set}}$ in [chapter 6](projection.md), so NULL equals NULL.
All rows with a NULL key therefore form one group, as in SQL.

## In Rust

The `GroupBy` struct holds the input, the grouping attributes and a list of aggregates with their names.
The implementation collects the rows into a `BTreeMap` keyed by $t.A$.
Because `Null == Null` for `Value`, the rows with a NULL key land in the same group.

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
            // G(g), for g = t.A
            groups.entry(t.project(&self.group)).or_default().push(t);
        }
        if self.group.is_empty() && groups.is_empty() {
            // the empty input, in the next section
            groups.insert(Tuple::empty(), vec![]);
        }
        // ... for each group: g ∘ [a: f(G(g))]
    }
    // ...
}
```

## Grouping without grouping attributes

An aggregate without `GROUP BY` computes one value over all rows of its input.
In the algebra, that's grouping by no attributes, $\Gamma_{\emptyset}$.
Every row then has the same key, the empty tuple, so all rows form one group.

When the input has no rows, the definition above produces no row at all, because there are no keys.
SQL returns one row instead.
`count(*)` over no rows is 0, and `sum`, `min` and `max` over no rows are NULL.
Nobody took an ML exam, for example:

<div class="tri">
<figure>
<figcaption>SQL</figcaption>

```sql
SELECT count(*) AS n
FROM exams e
WHERE e.course = 'ML'
```

</figure>
<figure class="alg">
<figcaption>Algebra</figcaption>

<div class="f">$\Gamma_{\emptyset ; n : \mathrm{count}(\text{*})}(\sigma_{\mathrm{e.course} = \str{ML}}(\mathrm{exams}))$</div>

</figure>
<figure>
<figcaption>Rust</figcaption>

```rust
let ml = col("e.course").eq(lit("ML"));
group_by(select(exams(), ml),
         attrs(&[]), vec![("n", Agg::CountStar)])
```

</figure>
</div>

<p class="tri-note">One row: <code>[n: 0]</code>.</p>

The algebra follows SQL here.
Write $f(\emptyset)$ for the value of an aggregate on no rows: 0 for `count`, NULL for `sum`, `min` and `max`.
`cod` computes it with `Agg::empty_value()`.
The definition gets one more case, for $\Gamma_{\emptyset}$ on an empty input:

<div class="law"><span class="lf">$\Gamma_{\emptyset; a:f}(T) \coloneqq \{ [a: f(\emptyset)] \}$</span><span class="cond">if $T$ is empty</span></div>

The code in the previous section inserts that one empty group by hand.
Grouping by at least one attribute keeps the general definition: an empty input has no keys, so the result is empty.

## Filters and grouping

SQL can filter groups after grouping, with `HAVING`, or rows before grouping, with `WHERE`.
For a condition on the grouping attributes, the two give the same result:

<div class="law"><span class="lname">filter through grouping</span><span class="lf">$\sigma_{p}(\Gamma_{A; a:f}(T)) \equiv \Gamma_{A; a:f}(\sigma_{p}(T))$</span><span class="cond">if $p$ reads only $A$</span></div>

Filtering before grouping means fewer rows to sort into groups.
The law holds because the rows of one group agree on $A$.
A predicate that reads only $A$ is therefore true for all of a group's rows or for none of them.
If it's true, the right side keeps the whole group, which produces the same row $g \circ [a: f(G(g))]$ as on the left.
If it isn't, the left side drops the group's row, and the right side drops all of the group's input rows, so the group never forms.
Follow Bob with $p$ as $\mathrm{e.sid} = 2$.
On the left, his group produces `[e.sid: 2, n: 2]`, and the filter keeps it.
On the right, the filter keeps his two exams, which form the same group.

```rust
// σ_p(Γ_{A; a:f}(T)) ≡ Γ_{A; a:f}(σ_p(T))   if p reads only A
let sid = attrs(&["e.sid"]);
let count = || vec![("n", Agg::CountStar)];
let p = col("e.sid").eq(lit(2));
let lhs = select(group_by(exams(), sid.clone(), count()), p.clone());
let rhs = group_by(select(exams(), p), sid, count());
assert_equivalent(&lhs, &rhs);
```

A filter that reads an aggregate, such as `n`, can't move below $\Gamma$, because the aggregate doesn't exist there.

## Grouping by one key

When every row of the input has the same value in $A$, grouping by $A$ forms a single group.
Dropping $A$ from the grouping then changes nothing but the key attributes of the result:

<div class="law"><span class="lname">single group</span><span class="lf">$\Pi_{a}(\Gamma_{A; a:f}(T)) \equiv \Gamma_{\emptyset; a:f}(T)$</span><span class="cond">if every row of $T$ has the same value in $A$, and $T$ is not empty</span></div>

Both sides then compute $f$ over all rows of $T$, in one row.
The second part of the condition is easy to miss.
On an empty $T$, every row trivially has the same value in $A$, because there are no rows.
The left side then has no group and returns nothing, while the right side returns $[a: f(\emptyset)]$.

A plausible rewrite reads the law from right to left to count the exams of one course from the counts per course.
The counts per course can be computed once and then serve every course that a query asks about.
After the filter $\mathrm{e.course} = \str{ML}$, every remaining row has the same course, so the first part of the condition holds:

<div class="f">$\Gamma_{\emptyset; n:\mathrm{count}(\text{*})}(\sigma_{\mathrm{e.course} = \str{ML}}(\mathrm{exams})) \not\equiv \Pi_{n}(\Gamma_{\mathrm{e.course}; n:\mathrm{count}(\text{*})}(\sigma_{\mathrm{e.course} = \str{ML}}(\mathrm{exams})))$</div>

Nobody took an ML exam, so the filtered input is empty.
The left side returns `[n: 0]`, as the previous section showed.
The right side returns no row, because there is no ML group.
A test checks the difference:

```rust
let ml = col("e.course").eq(lit("ML"));
let n = || vec![("n", Agg::CountStar)];
let lhs = group_by(select(exams(), ml.clone()), attrs(&[]), n());
let per_course = group_by(select(exams(), ml), attrs(&["e.course"]), n());
let rhs = project(per_course, attrs(&["n"]));
assert_not_equivalent(&lhs, &rhs);
```

<div class="code out">
<div class="lab">Output</div>

```text
only in lhs:
[n: 0]
only in rhs:
```

</div>

The empty input is to this law what $x = 0$ is to cancelling $x$ in [chapter 2](integers-and-iterators.md).
On every course that has exams, such as DB, both sides return the same count, so a test on those courses alone would miss the difference.

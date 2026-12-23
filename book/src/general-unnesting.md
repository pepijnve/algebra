# The domain D

[Chapter 13](simple-unnesting.md) ended with the introduction's `count(*)` query, which predicate pull-up can't unnest:

```sql
SELECT s.name FROM students s
WHERE (SELECT count(*) FROM exams e WHERE e.sid = s.id) = 0
```

As a dependent join, the subquery becomes the right side.
Its count becomes an attribute $n$, which the outer query filters on:

<div class="f">$\Pi_{\mathrm{s.name}}(\sigma_{n = 0}(\mathrm{students} \bowtie^{\mathrm{dep}} \Gamma_{\emptyset; n:\mathrm{count}(\text{*})}(\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(\mathrm{exams}))))$</div>

{{#include diagrams/count-query.svg}}

The query returns Cid and Dee, the two students without exams.
The filter on `s.id` sits below the $\Gamma$, where the count needs it.
This chapter unnests the query with a technique from Neumann and Kemper's 2015 paper that doesn't need to move the filter.
Instead, it moves the dependent join down, past the $\Gamma$ and the filter, to the scan of `exams`, where the dependency ends.

## The domain

The right side reads only some attributes of a left row: here only `s.id`, not `s.name` or `s.major`.
Two left rows with the same `s.id` get the same result from the right side.
Neumann and Kemper call the distinct values of those attributes the *domain* $D$ [[Neumann and Kemper 2015, §3.2](bibliography.md#ref-neumann2015)]:

<div class="law"><span class="lf">$D \coloneqq \Pi^{\mathrm{set}}_{F(R) \cap A(L)}(L)$</span></div>

$F(R) \cap A(L)$ is the set of free variables of $R$ that the left side binds.
For the count query, that's $\{\mathrm{s.id}\}$.
$D$ is then $\Pi^{\mathrm{set}}_{\mathrm{s.id}}(\mathrm{students})$: the four values 1, 2, 3 and NULL.

The dependent join can evaluate its right side once for every value in $D$, rather than once for every left row, and join each left row to the result for its value:

<div class="law"><span class="lname">introduce the domain</span><span class="lf">$L \bowtie^{\mathrm{dep}}_{p} R \equiv L \bowtie_{p \land \mathrm{natural}\ D} (D \bowtie^{\mathrm{dep}} R)$</span><span class="cond">with $D \coloneqq \Pi^{\mathrm{set}}_{F(R) \cap A(L)}(L)$</span></div>

$\mathrm{natural}\ D$ is a predicate that holds when the left row and the right row have the same values for the attributes of $D$.
Both sides have these attributes: the left side because $D$ comes from it, the right side because $D \bowtie^{\mathrm{dep}} R$ keeps the attributes of $D$.
The comparison uses IS semantics, from [chapter 6](projection.md), so NULL equals NULL.
In `cod`, a join's `natural` field holds these attributes.

Count copies.
Take a left row $l$, and write $d$ for its values of the attributes of $D$.
$R(l)$ reads nothing else of $l$, so it's the same bag as $R(d)$.
On the right-hand side, $D$ contains $d$ once, so $D \bowtie^{\mathrm{dep}} R$ contains $d \circ r$ for each row $r$ of $R(d)$, as many times as $r$ is in $R(d)$.
$\mathrm{natural}\ D$ pairs $l$ with exactly those rows, so $l$ gets the same matches on both sides, and the same output.

Follow Dee.
Her id is NULL.
$\Pi^{\mathrm{set}}$ keeps one NULL, so $D$ contains NULL, and $D \bowtie^{\mathrm{dep}} R$ contains the count for NULL.
With IS semantics, $\mathrm{natural}\ D$ pairs Dee with that row.
With $\mathrm{s.id} = \mathrm{s.id}$ in its place, the comparison would be unknown, so Dee would have no match.

The law needs the set projection.
With $\Pi$ instead, $D$ would contain a value once for every left row that has it.
The join on $\mathrm{natural}\ D$ would then pair $l$ with each row of $R(d)$ that many times.
For `s.id`, this makes no difference, because `s.id` is a key of `students`, so $\Pi_{\mathrm{s.id}}$ has no duplicates.
Take instead a subquery that returns, for each student, the students with the same major.
Ann and Dee both study CS, so $\Pi_{\mathrm{s.major}}(\mathrm{students})$ contains CS twice.
With that $D$, Ann and Dee each get both of their rows twice.
A test checks this.

The domain is older than Neumann and Kemper's paper.
In 1996, Seshadri, Pirahesh and Leung described *magic decorrelation*, which they built into Starburst, a research database at IBM [[Seshadri et al. 1996, §2.1](bibliography.md#ref-seshadri1996)].
It first computes the distinct values of the outer attributes that a subquery reads, in what the paper calls the *magic table*.
It then computes the subquery once for each of those values.
A join on the same attributes gives each outer row the result for its own values.
The magic table plays the role of $D$.
That join plays the role of the join on $\mathrm{natural}\ D$ in the law above.
The name refers to *magic sets*, an earlier IBM technique that restricts the input of a join in a similar way [[Seshadri et al. 1996, §7](bibliography.md#ref-seshadri1996)].

The two approaches differ in what happens to $D \bowtie^{\mathrm{dep}} R$, the dependent join that is left.
Magic decorrelation removes it completely for a `count(*)` subquery like this chapter's, which is the paper's own example [[Seshadri et al. 1996, §4.3](bibliography.md#ref-seshadri1996)].
For subqueries under `EXISTS` or `IN`, it keeps extra steps in the plan, which "perform repeated correlated selections on the result of the decorrelated subquery" [[Seshadri et al. 1996, §4.4](bibliography.md#ref-seshadri1996)].
Neumann and Kemper's laws, which the next section starts on, remove the dependent join from every query [[Neumann and Kemper 2015, §3.2](bibliography.md#ref-neumann2015)].

## Pushing D down

The new dependent join $D \bowtie^{\mathrm{dep}} R$ still evaluates $R$ once for every value of $D$.
Its left side, though, is $D$ and nothing else, so laws can move it down into $R$ one operator at a time.
Where it reaches an expression that doesn't read the attributes of $D$, it becomes a regular join, by the trivial dependent join law from [chapter 13](simple-unnesting.md).
The join predicate is true, so that's a cross product:

<div class="law"><span class="lname">trivial dependent join</span><span class="lf">$D \bowtie^{\mathrm{dep}} T \equiv D \times T$</span><span class="cond">if $F(T) \cap A(D) = \emptyset$</span></div>

The count query needs two more laws, one for $\sigma$ and one for $\Gamma_{\emptyset}$.
A selection filters rows one at a time, so it can filter before or after they are paired with $D$:

<div class="law"><span class="lname">filter below D</span><span class="lf">$D \bowtie^{\mathrm{dep}} \sigma_{p}(T) \equiv \sigma_{p}(D \bowtie^{\mathrm{dep}} T)$</span></div>

On the left, $p$ reads the free variables of $T$ from $d$, and the other attributes from a row $t$ of $T(d)$.
On the right, $p$ reads all of them from $d \circ t$, which holds the same values.
Each pair $d \circ t$ is kept on one side if and only if it's kept on the other.

For the count query, the law turns $D \bowtie^{\mathrm{dep}} \sigma_{\mathrm{e.sid} = \mathrm{s.id}}(\mathrm{exams})$ into $\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(D \bowtie^{\mathrm{dep}} \mathrm{exams})$.
`exams` reads nothing of $D$, so the trivial dependent join law makes that $\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(D \times \mathrm{exams})$.
That leaves the $\Gamma$.

## Grouping by the domain

$\Gamma_{\emptyset; n:\mathrm{count}(\text{*})}$ counts all rows of its input.
Below $D$, the input holds the rows for every value of $D$ at once, so the count has to be per value.
Grouping by the attributes of $D$ does that.
It's also the step that the introduction's `GROUP BY` rewrite takes.
The step is incorrect:

<div class="f">$D \bowtie^{\mathrm{dep}} \Gamma_{\emptyset; a:f}(T) \not\equiv \Gamma_{A(D); a:f}(D \bowtie^{\mathrm{dep}} T)$</div>

The two sides agree on every value $d$ that has rows in $T(d)$.
For such a value, the group of $d$ on the right holds the rows of $T(d)$, so the aggregate is the same on both sides.
It fails for a value without rows.
Follow Cid, with id 3.
On the left, $T(3)$ is empty, so $\Gamma_{\emptyset}$ returns $[n: 0]$, the case of the definition in [chapter 10](grouping.md).
On the right, no row has the value 3, so there's no group for 3 and no row.
[Chapter 10](grouping.md) showed the same failure for the single group law, which needs $T$ to be non-empty.

The introduction's rewrite counts the exams per `e.sid` and joins the counts to the students on `s.id = e.sid`.
Cid and Dee have no count to join with, so the join drops them.
The rewrite returns nobody, where the query returns Cid and Dee.
That answers the introduction's question: the two queries don't return the same students.
This mistake is known as the *count bug*.

<!-- REVIEW: Proposed citation for the count bug, not yet added, for the author to confirm.
[Neumann 2025, §6]: "Famously, the original rules proposed by Kim contained the count bug, which led to wrong results for empty inputs. This was corrected by Kiessling [Ki85]."
The previous version of the book also mentioned Ganski and Wong 1987, as cited by DataFusion; that needs its own source. -->

The correct law keeps every value of $D$ with a left outer join from [chapter 11](more-joins.md).
Where a value has no group, it uses $f(\emptyset)$, the aggregate's value on no rows from [chapter 10](grouping.md):

<div class="law"><span class="lname">aggregate below D</span><span class="lf">$D \bowtie^{\mathrm{dep}} \Gamma_{\emptyset; a:f}(T) \equiv \Pi_{A(D) \cup \{a\}}(\chi_{a : \mathrm{coalesce}(a', f(\emptyset))}(D \leftouterjoin_{\mathrm{natural}\ D} \Gamma_{A(D); a':f}(D \bowtie^{\mathrm{dep}} T)))$</span></div>

Read it from the inside out.
$\Gamma_{A(D); a':f}$ is the right side of the incorrect rewrite, with the aggregate under a temporary name $a'$.
The left outer join from $D$ keeps each value of $D$ that has no group, with $a'$ padded with NULL.
$\mathrm{coalesce}(x, y)$ is $x$ unless $x$ is NULL, and $y$ otherwise, like SQL's `COALESCE`.
The map computes $a$ as $a'$, or as $f(\emptyset)$ where $a'$ is padding.
The projection drops $a'$.

Follow Cid again.
The grouping has no group for 3, so the outer join pads Cid's value: $[\mathrm{s.id}: 3, n': \mathrm{NULL}]$.
The map computes $n$ as $\mathrm{coalesce}(\mathrm{NULL}, 0)$, which is 0, as on the left side.
Dee's NULL gets no group either, because $\mathrm{e.sid} = \mathrm{s.id}$ is unknown for every exam when `s.id` is NULL, so her count is 0 too.

The padding is NULL, not $f(\emptyset)$, which is why the map is needed.
For `count`, $f(\emptyset)$ is 0.
For `sum`, `min` and `max`, $f(\emptyset)$ is NULL, so the padding is already correct.
For those, the map in `cod` copies $a'$ to $a$ unchanged.

## Example

`decorrelate` applies the laws of this chapter to the count query.
First, introduce the domain turns the dependent join into $\mathrm{students} \bowtie_{\mathrm{natural}\ D} (D \bowtie^{\mathrm{dep}} R)$, where $R$ is the subquery.
The other laws then push $D$ down into $R$:

<div class="ladders one">
<div class="ladder">
<ol>
<li><span class="ex">$D \bowtie^{\mathrm{dep}} \Gamma_{\emptyset; n:\mathrm{count}(\text{*})}(\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(\mathrm{exams}))$</span><span class="why">start</span></li>
<li><span class="ex">$\ldots\ \Gamma_{\mathrm{s.id}; n':\mathrm{count}(\text{*})}(D \bowtie^{\mathrm{dep}} \sigma_{\mathrm{e.sid} = \mathrm{s.id}}(\mathrm{exams}))$</span><span class="why">aggregate below D</span></li>
<li><span class="ex">$\ldots\ \Gamma_{\mathrm{s.id}; n':\mathrm{count}(\text{*})}(\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(D \bowtie^{\mathrm{dep}} \mathrm{exams}))$</span><span class="why">filter below D</span></li>
<li><span class="ex">$\ldots\ \Gamma_{\mathrm{s.id}; n':\mathrm{count}(\text{*})}(\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(D \times \mathrm{exams}))$</span><span class="why">trivial dependent join</span></li>
</ol>
</div>
</div>

The $\ldots$ stands for the projection, map and outer join from $D$ that the aggregate below D law puts above the grouping.
With them, and with $\Pi_{\mathrm{s.name}}$ and $\sigma_{n = 0}$ above the join, the result is:

{{#include diagrams/count-decorrelated.svg}}

```rust
let flat = decorrelate(&nested);
assert!(!contains_dependent_join(&flat));
assert_equivalent(&nested, &flat); // Cid and Dee
```

$D$ appears twice in the tree: in the outer join and in the cross product with `exams`.
Both places read the same domain node, which `cod` builds with `domain(set_project(...))`.
The tree names it after its attribute, $D_{\mathrm{s.id}}$.
It draws the domain in full the first time, and as $\rightarrow D_{\mathrm{s.id}}$, a reference to the first, the second time.
Each place still computes $D$ from `students`.
An implementation can compute $D$ once and let both places read the result.
`materialise` rewrites an expression that way.

## In Rust

`unnest_dependent_join` from [chapter 13](simple-unnesting.md) tries predicate pull-up first.
When the right side still reads the left side after that, it introduces the domain and pushes it down:

```rust
// 2. General unnesting: introduce D and push it down.
let d_attrs: Attrs = right.free().intersection(&outer).cloned().collect();
let d = domain(set_project(dj.left.clone(), d_attrs.clone()));
let mut natural = dj.natural.clone();
natural.extend(d_attrs);                      // natural D
let right = push_down(&d, &right);            // D ⋈dep R
join_with(dj.kind.clone(), dj.left.clone(), right, pred, natural)
```

`push_down` applies the laws of this chapter, and of the next one, one operator at a time.
`downcast::<Select>(t)` returns the node as a `Select` if it is one:

```rust
pub fn push_down(d: &Rel, t: &Rel) -> Rel {
    let da = d.attrs();
    // D ⋈dep T  ≡  D × T                          if F(T) ∩ A(D) = ∅
    if !depends_on(t, &da) {
        return join(d.clone(), t.clone(), Expr::always());
    }
    // D ⋈dep σ_p(T)  ≡  σ_p(D ⋈dep T)
    if let Some(s) = downcast::<Select>(t) {
        return select(push_down(d, &s.input), s.pred.clone());
    }
    if let Some(g) = downcast::<GroupBy>(t) {
        let input = push_down(d, &g.input);
        return if g.group.is_empty() {
            push_down_scalar_aggregate(d, input, &g.aggs)
        } else {
            // ... the next chapter
        };
    }
    // ... the next chapter
}
```

`push_down_scalar_aggregate` builds the right side of the aggregate below D law.
`regroup` is `group_by` for aggregates whose names are `String`s.
`empty_value()` returns $f(\emptyset)$:

```rust
fn push_down_scalar_aggregate(d: &Rel, pushed_input: Rel,
                              aggs: &[(String, Agg)]) -> Rel {
    let da = d.attrs();
    let tmp = |n: &str| format!("{n}'");
    let tmp_aggs: Vec<_> =
        aggs.iter().map(|(n, f)| (tmp(n), f.clone())).collect();
    // Γ_{A(D); a':f}(D ⋈dep T)
    let grouped = regroup(pushed_input, da.clone(), &tmp_aggs);
    // D ⟕_{natural D} ...
    let mut rel = join_with(JoinKind::LeftOuter, d.clone(), grouped,
                            Expr::always(), da.clone());
    let mut keep = da;
    for (n, f) in aggs {
        // χ_{a: coalesce(a', f(∅))}
        let padded = col(&tmp(n));
        let fixed = match f.empty_value() {
            Value::Null => padded, // NULL padding is already right
            v => padded.coalesce(Expr::Lit(v)),
        };
        rel = map(rel, n, fixed);
        keep.insert(n.clone());
    }
    project(rel, keep) // Π_{A(D) ∪ {a}}
}
```

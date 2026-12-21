# General unnesting

When pull-up isn't enough, the 2015 algorithm builds on two observations.
First, the subquery doesn't need to run once per outer *row*, only once per distinct *value of its free variables*.
Second, because that set of values has no duplicates, a set of laws becomes valid that pushes the dependent join down into the subquery until it disappears.

## Step 1: introduce the domain D

Neumann calls this set of values the *domain* $D$ [[Neumann and Kemper 2015, §3.2](bibliography.md#ref-neumann2015)], in the same sense as chapter 2: the values the subquery can be asked about.
It holds the distinct values of the left side's attributes that the subquery reads:

<!-- REVIEW: Misleading analogy: in chapter 2 the domain is the set of all values an algebra works with (all integers).
Neumann's D is the specific bindings that occur in L. Drop the analogy, or say that the word is used differently here. -->

<div class="law"><span class="lf">$D \coloneqq \Pi^{\mathrm{set}}_{F(R) \cap A(L)}(L)$</span></div>

<div class="law"><span class="lf">$L \bowtie^{\mathrm{dep}}_{p} R \equiv L \bowtie_{p \land \mathrm{natural}\ D} (D \bowtie^{\mathrm{dep}} R)$</span></div>

Read the right-hand side as: evaluate the subquery once for every value in $D$, then join the results back to $L$ on $D$'s attributes.
The result is the same as before, because a left row $l$ only influences the subquery through its values for $D$'s attributes.
The subquery result computed for those values is therefore exactly the result the original dependent join would have computed for $l$.
*natural $D$* means "join on the attributes of $D$, which occur on both sides".
It uses IS semantics, so a NULL outer key finds its own subquery result.
Without that, Dee, with her NULL id, would disappear.
In the library, these attributes go in the join's `natural` field, and `combine` compares them with Rust's `==`, where `Null == Null`.

## Step 2: push the dependent join down until it disappears

The new dependent join $D \bowtie^{\mathrm{dep}} R$ still runs $R$ once per value, but now it can be moved down into $R$, one operator at a time.
When it reaches a subtree that doesn't read $D$'s attributes, it becomes a plain cross product and the dependency is gone.
Each step uses one of these laws:

<div class="laws">
<div class="law"><span class="lf">$D \bowtie^{\mathrm{dep}} T \equiv D \times T$</span><span class="cond">if $F(T) \cap A(D) = \emptyset$</span></div>
<div class="law"><span class="lf">$D \bowtie^{\mathrm{dep}} \sigma_{p}(T) \equiv \sigma_{p}(D \bowtie^{\mathrm{dep}} T)$</span></div>
<div class="law"><span class="lf">$D \bowtie^{\mathrm{dep}} \chi_{a:e}(T) \equiv \chi_{a:e}(D \bowtie^{\mathrm{dep}} T)$</span></div>
<div class="law"><span class="lf">$D \bowtie^{\mathrm{dep}} \Pi_{A}(T) \equiv \Pi_{A \cup A(D)}(D \bowtie^{\mathrm{dep}} T)$</span></div>
<div class="law"><span class="lf">$D \bowtie^{\mathrm{dep}} \Gamma_{A; a:f}(T) \equiv \Gamma_{A \cup A(D); a:f}(D \bowtie^{\mathrm{dep}} T)$</span><span class="cond">if $A \neq \emptyset$</span></div>
<div class="law"><span class="lf">$D \bowtie^{\mathrm{dep}} (T_{1} \bowtie_{p} T_{2}) \equiv T_{1} \bowtie_{p} (D \bowtie^{\mathrm{dep}} T_{2})$</span><span class="cond">if $F(T_{1}) \cap A(D) = \emptyset$</span></div>
<div class="law"><span class="lf">$D \bowtie^{\mathrm{dep}} (T_{1} \bowtie_{p} T_{2}) \equiv (D \bowtie^{\mathrm{dep}} T_{1}) \bowtie_{p \land \mathrm{natural}\ D} (D \bowtie^{\mathrm{dep}} T_{2})$</span><span class="cond">if both sides read $D$</span></div>
</div>

The first law is the trivial dependent join from chapter 13.
$\sigma$ and $\chi$ work on each row by itself, so it makes no difference whether they run before or after the rows are paired with $D$.
$\Pi$ has to keep $D$'s attributes, or the later join back on $D$ would have nothing to join on.
$\Gamma$ has to add $D$'s attributes to its grouping, so that each value of $D$ gets its own groups.
Its condition $A \neq \emptyset$ excludes the aggregate without `GROUP BY`, which gets its own law below.
For a join, if only one side reads $D$, $D$ only needs to go into that side.

The last law is the one that needs $D$ to be a set.
It copies $D$ into both sides and then joins them on $D$.
If a value appeared twice in $D$, each side would contain every row for that value twice, and joining the two sides would produce four copies of each match instead of one.
Duplicates in $D$ are to this law what $x = 0$ is to cancelling $x$.
For semi, anti and outer joins, $D$ always goes into the left side, because their output *is* the left side, and into both sides if the right side reads $D$.

<!-- REVIEW: Too compressed: seven push-down laws get one paragraph of explanation between them.
The semi, anti and outer join cases are one sentence, with no law written out.
Ideas: give each law a tiny example with a concrete D such as {1, 2, NULL}, write out the laws for the other join kinds, and consider splitting the chapter (step 1 and the easy laws, then joins and the count bug).
The count-bug example below could be shown as a step-by-step derivation, like chapter 9. -->

The code reads almost exactly like the laws.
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
    // D ⋈dep χ_{a:e}(T)  ≡  χ_{a:e}(D ⋈dep T)
    if let Some(m) = downcast::<Map>(t) {
        return map(push_down(d, &m.input), &m.name, m.expr.clone());
    }
    // ... Π, Γ and the join rules, each a few lines
}
```

## The count bug, and its fix

One law is missing from the list: $\Gamma$ with an empty group list, the aggregate without `GROUP BY`.
$\Gamma_{\emptyset}$ returns one row even for an empty input, but grouping by $A(D)$ returns nothing for a value of $D$ with no input rows.
That value would silently go missing.
For `count`, it should have produced 0.
The fix is a left outer join from $D$, which keeps every value of $D$, then replacing the NULL padding with $f(\emptyset)$:

<div class="law"><span class="lf">$D \bowtie^{\mathrm{dep}} \Gamma_{\emptyset; a:f}(T) \equiv \Pi_{A(D), a}(\chi_{a : \mathrm{coalesce}(a', f(\emptyset))}(D \leftouterjoin_{\mathrm{natural}\ D} \Gamma_{A(D); a':f}(D \bowtie^{\mathrm{dep}} T)))$</span></div>

Read the law from the inside out.
$\Gamma_{A(D); a':f}$ computes the aggregate per value of $D$, under a temporary name $a'$.
The left outer join $\leftouterjoin$ from $D$ keeps the values of $D$ that have no group, with $a'$ set to NULL.
$\chi$ then computes $a$ as `coalesce(a′, f(∅))`, which is $a'$ unless it's NULL, and $f(\emptyset)$ otherwise.
Finally, $\Pi$ drops $a'$.

Here's the count query from the end of chapter 13, before and after `decorrelate`:

<div class="two">

<div class="code out">
<div class="lab">Before</div>

```text
Π[s.name]
  σ[n = 0]
    ⋈dep[true]
      scan s
      Γ[; n: count(*)]    F={s.id}
        σ[e.sid = s.id]    F={s.id}
          scan e
```

</div>

<div class="code out">
<div class="lab">After</div>

```text
Π[s.name]
  σ[n = 0]
    ⋈[true; natural s.id]
      scan s
      Π[n, s.id]
        χ[n: COALESCE(n', 0)]
          ⟕[true; natural s.id]
            domain#1
              Π_set[s.id]
                scan s
            Γ[s.id; n': count(*)]
              σ[e.sid = s.id]
                ⋈[true]
                  domain#1
                    Π_set[s.id]
                      scan s
                  scan e
```

</div>

</div>

Both plans return Cid and Dee.
Cid has no exams.
Dee's id is NULL, so `e.sid = s.id` never holds for her and her count is 0 as well.
Each piece of the "after" plan comes from one law: $D = \Pi^{\mathrm{set}}_{\mathrm{s.id}}(\mathrm{students})$ from step 1, pushed through $\sigma$, then the $\Gamma_{\emptyset}$ law, and finally $D \times \mathrm{exams}$ where the dependency ends.
The library's tests also check that the $\Gamma_{\emptyset}$ law is needed: if it's replaced by the ordinary $\Gamma$ law, the count-bug tests fail.

`explain_short` prints $D$ as `domain#1`, with the plan that computes it below.
$D$ appears twice in the "after" plan: in the left outer join and in the cross product with `exams`.
The number shows that both places read the same domain.
Each place still computes it from `scan s`.
Computing it once and letting both places read the result is a choice an implementation can make.
The library's `materialise` rewrites a plan that way: it replaces both places with one node that computes $D$ once.

> A final optional step, from the 2015 paper [[Neumann and Kemper 2015, §3.3](bibliography.md#ref-neumann2015)]: when every attribute of $D$ is bound by an equality like `e.sid = s.id`, the join with $D$ can be replaced by computing `s.id` from `e.sid`.
> Whether that's faster depends on how selective $D$ is, so it's an optimizer choice.
> `decorrelate` doesn't do it.
> The library's `decorrelate_with` does, when it's given the option `Substitute::Always`.
>
> In the count query, the substitution replaces $D \times \mathrm{exams}$ at the bottom of the "after" plan with $\chi_{\mathrm{s.id}:\mathrm{e.sid}}(\mathrm{exams})$.
> The filter `e.sid = s.id` above it now compares `e.sid` with a copy of itself, so it looks safe to drop.
> It isn't, because of the exam without a student id.
> That exam's copy of `s.id` is NULL.
> Without the filter, $\Gamma$ puts the exam in a group of its own, with a NULL `s.id` and a count of 1.
> The left outer join on natural $D$ above it uses IS semantics, so it matches Dee's NULL id to that group.
> Dee's count becomes 1 instead of 0, so she drops out of the result.
>
> With the filter, the exam never reaches $\Gamma$, because `e.sid = s.id` is unknown when `e.sid` is NULL.
> After the substitution, that's all the filter still does: it checks that `e.sid` isn't NULL.
> It can only be dropped when `e.sid` can't be NULL, as Neumann and Kemper point out.
> The test `substitution_needs_the_filter_for_null` in `tests/unnesting.rs` builds the plan both ways.
> With the filter, the result is Cid and Dee, as before.
> Without it, Dee is missing.

The same machinery handles query Q2 from the 2015 paper [[Neumann and Kemper 2015, §1](bibliography.md#ref-neumann2015)], whose correlation is a disjunction over three outer columns: `tests/unnesting.rs`, `paper_q2_disjunctive_correlation`.

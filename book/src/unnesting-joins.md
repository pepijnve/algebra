# Unnesting through joins

<div class="law"><span class="lf">$D \bowtie^{\mathrm{dep}} (T_{1} \bowtie_{p} T_{2}) \equiv T_{1} \bowtie_{p} (D \bowtie^{\mathrm{dep}} T_{2})$</span><span class="cond">if $F(T_{1}) \cap A(D) = \emptyset$</span></div>

<div class="law"><span class="lf">$D \bowtie^{\mathrm{dep}} (T_{1} \bowtie_{p} T_{2}) \equiv (D \bowtie^{\mathrm{dep}} T_{1}) \bowtie_{p \land \mathrm{natural}\ D} (D \bowtie^{\mathrm{dep}} T_{2})$</span><span class="cond">if both sides read $D$</span></div>

For a join, if only one side reads $D$, $D$ only needs to go into that side.

The last law is the one that needs $D$ to be a set.
It copies $D$ into both sides and then joins them on $D$.
If a value appeared twice in $D$, each side would contain every row for that value twice, and joining the two sides would produce four copies of each match instead of one.
Duplicates in $D$ are to this law what $x = 0$ is to cancelling $x$.
For semi, anti and outer joins, $D$ always goes into the left side, because their output *is* the left side, and into both sides if the right side reads $D$.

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

# Nesting deeper

A subquery can contain a subquery of its own.
We need one to find the CS students with a course they sat only once: for each of a student's exams, an inner subquery counts how often the student sat that course.

```sql
SELECT s.name FROM students s
WHERE s.major = 'CS' AND EXISTS (
  SELECT * FROM exams e
  WHERE e.sid = s.id AND (
    SELECT count(*) FROM exams e2
    WHERE e2.course = e.course AND e2.sid = s.id) < 2)
```

The innermost subquery counts a student's attempts at one course.
It reads `e.course` from the middle level and `s.id` from the outer level.
Ann sat DB twice and OS once, so she has a course she sat only once.
Dee, the other CS student, has no exams.
The query returns Ann.

As an expression, the query has two dependent joins, one in the right side of the other:

{{#include diagrams/nested.svg}}

The laws of [chapters 13](simple-unnesting.md) to [15](unnesting-joins.md) unnest both, in either order.
Both orders give a correct expression, but they can differ a lot in how many rows they produce.
Neumann's 2025 paper describes a case where the order of the 2015 algorithm leads to a cross product of two domains [[Neumann 2025, §2.3](bibliography.md#ref-neumann2025)].
This chapter shows how that happens on this query, and the order the paper proposes instead.

## Unnesting bottom-up

The 2015 algorithm unnests the innermost dependent join first, and `decorrelate` follows it.
The inner join's left side is $\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(\mathrm{exams})$.
Its right side reads `e.course` and `s.id`, but only `e.course` comes from that left side.
Introduce the domain builds $D$ from the free variables of the right side that the left side binds, so the inner domain has only `e.course`:

<div class="f">$D_{\mathrm{e.course}} \coloneqq \Pi^{\mathrm{set}}_{\mathrm{e.course}}(\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(\mathrm{exams}))$</div>

The domain still reads `s.id`, because of the filter in its input.
The subscript names the domain after its attributes.

The outer pass then builds $D_{\mathrm{s.id}} \coloneqq \Pi^{\mathrm{set}}_{\mathrm{s.id}}(\sigma_{\mathrm{s.major} = \str{CS}}(\mathrm{students}))$, which holds Ann's id and Dee's NULL.
It pushes $D_{\mathrm{s.id}}$ down through the result of the first pass, and reaches $D_{\mathrm{e.course}}$, which reads `s.id`.
A domain is a set projection, so projection below D from [chapter 15](unnesting-joins.md) applies to it and adds `s.id` to its attributes.
The inner domain becomes the pairs of a CS student and a course that student sat: for this data, $(\mathrm{DB}, 1)$ and $(\mathrm{OS}, 1)$.

{{#include diagrams/nested-bottom-up.svg}}

The tree shows the domains materialised: a materialised node computes its input once, where it first appears, and an arrow marks a place that reads the computed result.
`decorrelate` returns domain nodes, and `materialise` turns them into materialised nodes after unnesting.

## Materialising a domain early

Each domain in the tree is read in two places, so an implementation computes it once and lets both places read the result.
Suppose it does that as soon as it builds the domain, before the outer pass.
The outer pass then reaches a domain that both places already read with the attributes they were built against.
It can't add `s.id` to them.

`cod` models this with `Materialise::Immediately`.
The outer pass can still push $D_{\mathrm{s.id}}$ into the domain's input, which removes the free variable.
The domain keeps its one attribute, and becomes the courses that any CS student sat: DB and OS.
To pair each course with a student again, the outer pass joins $D_{\mathrm{s.id}}$ in next to each place that reads the domain:

<div class="f">$D_{\mathrm{s.id}} \times D_{\mathrm{e.course}}$</div>

{{#include diagrams/nested-bottom-up-early.svg}}

That's correct.
A domain may hold more values than the ones that occur, as long as it has no duplicates, because a join further up removes the extra ones.
But the cross product pairs every CS student with every course that any CS student sat.
For this data, that's 4 pairs, where 2 occur.
With a thousand CS students and a hundred courses that any of them sat, it would be a hundred thousand pairs, where each student needs only the few courses they sat.

`cod` builds this cross product only in the bottom-up order with early materialisation, and a test checks that.
The cross product that Neumann's paper describes has the same shape: the inner domain keeps its attributes, and the outer domain is joined in again above it.
The paper doesn't say why its engine keeps the inner domain's attributes, so early materialisation is our reading of it.

<!-- REVIEW: Proposed citations for this chapter, not yet added, for the author to confirm.
Top-down order: [Neumann 2025, §3], "It can be seen as a top-down variant of [NK15], as it uses the same idea of pushing down the domain D of the free variable bindings."
"A domain may hold more values than the ones that occur, as long as it has no duplicates": [Neumann 2024, Theorem 4.1], which requires "a duplicate free relation D with A(D) = A_D and D ⊇ Π_{A_D}(R1)". Neumann 2024 (A Formalization of Top-Down Unnesting, arXiv) isn't in the bibliography yet. -->

<!-- REVIEW: The paper-shape claim rests on the figure in Neumann 2025 §2.3 after "if we now run the algorithm again, to eliminate the topmost dependent join, we conceptually evaluate the right-hand side of the lower join for the full cross product of the domains of T1.a and T2.b": it joins Π_{T1.a} with Π_{T2.b}(…) below the group by. Check that the text claims no more than that figure shows. -->

## Unnesting top-down

Neumann's 2025 paper unnests the outermost dependent join first.
The outer pass builds $D_{\mathrm{s.id}}$ and pushes it down until it reaches the inner dependent join.
None of the laws so far applies there.
The new law puts $D$ into the inner join's left side only:

<div class="law"><span class="lname">nested dependent join</span><span class="lf">$D \bowtie^{\mathrm{dep}} (R_{1} \bowtie^{\mathrm{dep}} R_{2}) \equiv (D \bowtie^{\mathrm{dep}} R_{1}) \bowtie^{\mathrm{dep}} R_{2}$</span></div>

The law has the shape of join associativity from [chapter 8](joins.md).
On the left, for a value $d$, the inner dependent join evaluates $R_{2}$ once for every row $r_{1}$ of $R_{1}(d)$, with both $d$ and $r_{1}$ in scope.
On the right, the outer dependent join evaluates $R_{2}$ once for every row $d \circ r_{1}$ of $D \bowtie^{\mathrm{dep}} R_{1}$, with the same values in scope.
Each pair gets the same rows of $R_{2}$, so each output row has the same number of copies on both sides.
The law holds in the same way when the inner dependent join is a semi, anti or outer join, because each kind decides its output for one left row at a time.

<!-- REVIEW: Proposed citation for the law, not yet added, for the author to confirm: [Neumann 2024, Lemma 4.18], "Given a duplicate free relation D and a relational expression T := R1 ⋈dep_p R2 with A(D) ∩ (A(R1) ∪ A(R2)) = ∅, and F(T) ⊆ A(D). Then D ⋈dep (R1 ⋈dep_p R2) ≡ (D ⋈dep R1) ⋈dep_p R2." The lemma is stated for the inner dependent join; the text's claim for the other kinds rests on cod's tests (rule_nested_dependent_join). -->

In the query, $D_{\mathrm{s.id}}$ goes into the inner join's left side, where it meets `exams`: $\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(D_{\mathrm{s.id}} \times \mathrm{exams})$.
That left side now produces `s.id` itself.
The inner pass then builds its domain from it, with both of the attributes that the inner right side reads:

<div class="f">$D_{\mathrm{e.course}, \mathrm{s.id}} \coloneqq \Pi^{\mathrm{set}}_{\mathrm{e.course}, \mathrm{s.id}}(\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(D_{\mathrm{s.id}} \times \mathrm{exams}))$</div>

These are the same pairs that bottom-up unnesting got by widening the domain.
The difference is that the domain has them from the start.
It has no free variables when it's built, so no later pass pushes another $D$ into it, and it can be materialised right away:

{{#include diagrams/nested-top-down.svg}}

## Substitution

Every tree in this chapter has a cross product of a domain with a table, under a filter that compares them, such as $\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(D_{\mathrm{s.id}} \times \mathrm{exams})$.
The filter says that `s.id` equals `e.sid`.
Instead of joining with $D_{\mathrm{s.id}}$ to get `s.id`, the expression can compute it from `e.sid` with a map, and keep the filter: $\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(\chi_{\mathrm{s.id}:\mathrm{e.sid}}(\mathrm{exams}))$.
Neumann and Kemper call this substitution [[Neumann and Kemper 2015, §3.3](bibliography.md#ref-neumann2015)].

The map gives an `s.id` for every exam, not only for the exams of CS students.
Like the cross product of two domains, that's more values than the ones that occur, and a join further up removes the extra ones.
Whether substitution is faster depends on how many values $D$ removes, so it's a choice for the optimizer.

The filter has to stay.
After the substitution, it compares `e.sid` with a copy of itself, so it looks safe to drop.
Follow the exam without a student id in the count query from [chapter 14](general-unnesting.md).
Its copy of `s.id` is NULL.
Without the filter, $\Gamma$ puts that exam in a group of its own, with a NULL `s.id` and a count of 1.
The left outer join on $\mathrm{natural}\ D$ above it uses IS semantics, so it pairs Dee's NULL with that group.
Dee's count becomes 1 instead of 0, and she drops out of the result.
With the filter, the exam never reaches $\Gamma$, because $\mathrm{e.sid} = \mathrm{s.id}$ is unknown when `e.sid` is NULL.
The filter can only be dropped when `e.sid` can't be NULL.

## In Rust

`decorrelate_with` takes the choices of this chapter as arguments, and `decorrelate` is its default:

```rust
// q is the query of this chapter.
let flat = decorrelate_with(&q, Order::TopDown,
                            Materialise::Afterwards, Substitute::Never);
let flat = materialise(&flat);
assert_equivalent(&q, &flat);
```

`Order` is `BottomUp` or `TopDown`.
`Materialise` is `Afterwards`, which leaves the domains as domain nodes for `materialise` to replace, or `Immediately`.
`Substitute` is `Never` or `Always`, which substitutes wherever the equalities allow it, without weighing the cost.
A test runs the query with every combination, checks that each gives Ann, and checks which ones cross two domains.

`decorrelate_steps` takes the same arguments and returns the expression after each dependent join it unnests, one at a time.
Bottom-up, the first step has the inner dependent join unnested and the outer one left.
Top-down, the first step has the outer one unnested and $D_{\mathrm{s.id}}$ in the left side of the inner one.

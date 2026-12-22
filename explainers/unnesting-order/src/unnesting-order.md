<header style="display:flex;flex-direction:column;gap:0.6rem">
  <h1>Unnesting order and the domain cross product</h1>
  <p class="lede">With two levels of correlated subqueries, the bottom-up unnesting algorithm of Neumann and Kemper (2015) can build the cross product of two domains, which grows with the data. Whether it does depends on when each domain is materialised. Top-down unnesting (Neumann, 2025) avoids the cross product without having to change a domain after it is built.</p>
  <p class="meta">All plans and row counts on this page come from <code>cod</code>, our teaching model of the algebra, and the diagrams from its <code>diagram</code> crate, both at commit <code>0b88d52</code>. Statements about Umbra and HyPer are marked as hypotheses where we haven't checked them.</p>
</header>

## Summary

- Unnesting a dependent join computes a *domain* $D$: the distinct values of the outer attributes that the subquery reads.
  An engine computes $D$ once and lets several places read it.
- Bottom-up unnests the innermost subquery first.
  Its domain can still read an outer attribute whose values only the outer pass supplies.
  When the outer pass reaches that domain, what it can do depends on whether the domain's definition is still open.
  With *late materialisation* it is, and the outer pass adds the outer attribute to the domain.
  With *early materialisation* it was frozen when the domain was built, and the outer pass can only cross the domain with the outer one.
- Keeping the definition open gives a good plan but means changing a shared node under every reader, which we think is impractical in an engine.
  Freezing it is easy to implement and builds the cross product.
  That is the shape the 2025 paper shows in §2.3.
- Top-down unnests the outermost subquery first.
  Every domain has all the outer columns it needs when it is built, so no domain ever has to change and there is no cross product.

## The query

CS students with a course they sat only once, on the usual tables `students(id, name, major)` and `exams(sid, course, grade)`, with one row in `exams` per attempt:

```sql
select s.name from students s
where s.major = 'CS' and exists (
  select * from exams e
  where e.sid = s.id and (
    select count(*) from exams e2
    where e2.course = e.course and e2.sid = s.id) < 2)
```

The innermost subquery counts a student's attempts at one course.
It uses `e.course`, a column of the middle level's `exams`, and `s.id`, a column of the outermost level's `students`.
The middle level's filter uses `s.id` as well, but the middle level has no `students` of its own, so it can't supply values of `s.id` to the subquery inside it.
That is the shape that causes the problem.
The query has the structure of the example in §2.3 of the 2025 paper, with an `EXISTS` in the middle.

The example data is generated to have many courses, each taken by a few students:

- `students`: 12 students, 6 of them in CS.
- `exams`: there are 24 courses, and each student sits 3 consecutive ones, so each student shares one course with the next.
  Ann retakes all three of hers, and Cid, Gus and Kim retake their first: 42 rows.

The query returns Cid, Eva, Gus, Ida and Kim: every CS student except Ann, who retook all her courses.
Every plan below returns the same 5 rows.

The filter `count(*) < 2` also holds for a count of 0.
That matters for the plans below: the count-bug fix of unnesting gives a count of 0 to every pair of a student and a course without attempts, and this filter keeps those rows, so an optimizer can't drop them early.
A filter such as `1 < count(*)` would let it.

### Notation in the diagrams

<dl class="legend">
  <dt>$\bowtie^{\mathrm{dep}}$, $\ltimes^{\mathrm{dep}}$</dt><dd>Dependent join and dependent semi join: the right side is evaluated once for every left row, and may read the left row's attributes.</dd>
  <dt>$\bowtie$, $\ltimes$, $\leftouterjoin$, $\times$</dt><dd>Join, semi join, left outer join, cross product.</dd>
  <dt>$\mathrm{natural}\ A$</dt><dd>A join on $\mathrm{natural}\ A$ matches a left row and a right row when they have the same values for the attributes $A$, where NULL matches NULL. $A$ appears once in the result. Both inputs have attributes named $A$ because a domain keeps the names of the attributes it holds: $D_{\mathrm{e.course}}$ has an attribute <code>e.course</code>, a copy of the one in <code>exams e</code>. In SQL, a derived table can't have a column called e.course, so the domain would get its own alias, say <code>d</code>, and the join would be written <code>e.course IS NOT DISTINCT FROM d.course</code>.</dd>
  <dt>$\sigma$, $\Pi$, $\Pi^{\mathrm{set}}$, $\chi$, $\Gamma$</dt><dd>Selection, projection, duplicate-eliminating projection, map (computes a new attribute), group by with aggregates.</dd>
  <dt>$D_{\mathrm{s.id}}$</dt><dd>A domain: a $\Pi^{\mathrm{set}}$ marked as the domain of a dependent join, named after the attributes it holds. Every place that reads a domain holds the same node.</dd>
  <dt>$\to D_{\mathrm{s.id}}$</dt><dd>A second place that reads the same domain node. The domain is drawn in full where it first appears. Each place still evaluates it.</dd>
  <dt>$\mathrm{materialised}\ D_{\mathrm{s.id}}$</dt><dd>A domain computed once. $\to \mathrm{materialised}\ D_{\mathrm{s.id}}$ is a second place that reads the computed result.</dd>
</dl>

<figure>
  <div class="diagram">{{#include diagrams/base.svg}}</div>
  <figcaption><b>The base plan.</b> Two dependent joins, one inside the other. The inner one's right side reads <code>s.id</code> and <code>e.course</code>; only <code>e.course</code> comes from its own left side.</figcaption>
</figure>

## Early and late materialisation

A domain is read in more than one place.
In this query, the scalar `count(*)` reads its domain twice, and a join whose two sides both read the outer attributes does the same.
An engine computes the domain once and lets every place read the result, so a domain is a shared node with several readers.
Materialisation is the step that turns a domain into such a computed, shared result.
The two approaches differ in what they allow afterwards.

- **Late materialisation** keeps each domain an ordinary expression until unnesting is complete, and only then materialises it.
  Until that last moment, the domain's definition stays open: a later rewrite may still change it, including its columns.
  A change to it is a change for every reader at once.
  cod models this as `Materialise::Afterwards`.
  DuckDB also materialises its domains only after unnesting, but because it uses the top-down strategy, it never has to choose between the two options: no later pass changes a domain, so an open and a frozen definition give the same plan.
- **Early materialisation** materialises each domain as soon as it is built, and freezes its definition.
  Its columns are fixed, because its readers were built against them.
  A later rewrite that needs more from the domain can't change it; it can only add something next to each reader.
  cod models this as `Materialise::Immediately`.

Early materialisation is the best hypothesis we have found for the cross product of two domains that Neumann describes in §2.3 of the 2025 paper.
We haven't checked it in Umbra or HyPer; the section on them below gives the reasoning.

cod's first implementation of bottom-up unnesting was implicitly the late variant.
It copied each domain instead of sharing it, so every domain stayed an ordinary expression that later rewrites could widen.
The problem from the 2025 paper therefore never showed up in its plans, until we modelled early materialisation explicitly.

Both approaches compute each domain once, so when the computation happens is not what sets them apart.
The difference is whether a domain's definition can still change after other parts of the plan depend on it.
That only matters if a later pass needs to change a domain an earlier pass built.
Bottom-up unnesting does, as the next section shows; top-down never does.

## Bottom-up: innermost first

This is the 2015 algorithm.
For each dependent join, from the inside out, it computes the domain from the join's left side, $D = \Pi^{\mathrm{set}}_{F(\mathrm{right}) \cap A(\mathrm{left})}(\mathrm{left})$, and pushes $D$ down into the right side until nothing there reads the left side any more.
$F(\mathrm{right})$ are the free attributes of the right side: those it reads but doesn't produce itself.
$A(\mathrm{left})$ are the attributes the left side produces.
The domain holds the free attributes that the left side can supply.

Below, the stages are worked out first with late materialisation, then with early materialisation, which is compared with the late plan at each stage.

### Bottom-up with late materialisation

#### Stage 1: the inner dependent join

The inner join's left side is $\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(\mathrm{exams}\ e)$.
`e.course` is a column of `exams`, so this input supplies its values itself.
`s.id` is different: the filter uses it, but it is a column of `students` in the outer query, and it has no value until the outer dependent join supplies one.
The right side's free attributes are $F(\mathrm{right}) = \{\mathrm{e.course}, \mathrm{s.id}\}$, and the left side produces $A(\mathrm{left}) = \{\mathrm{e.sid}, \mathrm{e.course}, \mathrm{e.grade}\}$.
Their intersection is $\{\mathrm{e.course}\}$, so the domain is built from `e.course` alone: $D_{\mathrm{e.course}} = \Pi^{\mathrm{set}}_{\mathrm{e.course}}(\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(e))$.
It still has `s.id` free, because its input's filter uses it.
The scalar `count(*)` needs $D_{\mathrm{e.course}}$ twice: once to group by, and once on the left of an outer join, so that a course with no matching attempts still gets a count of 0 instead of no row (the count-bug fix).

<figure>
  <div class="diagram">{{#include diagrams/bu1-late.svg}}</div>
  <figcaption><b>Bottom-up after stage 1, late materialisation.</b> $D_{\mathrm{e.course}}$ is an ordinary node that two places read: the left side of the outer join, and the cross product with <code>e2</code>, which holds the reference "$\to D_{\mathrm{e.course}}$". Its definition is still open. The outer dependent semi join is still there.</figcaption>
</figure>

#### Stage 2: the outer dependent join

The outer pass first tries *simple unnesting*: it moves filters that read the outer query out of the right side and into the outer join's predicate, where they become an ordinary join condition.
It only looks through selections and regular joins.
Before stage 1, the middle level was a dependent join, which it doesn't look through.
After stage 1 it is a regular join, so the filter `e.sid = s.id` on the middle level's `exams e` moves up into the predicate of the outer semi join.
The other places that read `s.id` stay: the filter under the group by, and $D_{\mathrm{e.course}}$, whose input filters on it.
Both sit below the left outer join that the count-bug fix added, which simple unnesting doesn't look through.
Because the right side still reads `s.id`, the outer pass builds $D_{\mathrm{s.id}} = \Pi^{\mathrm{set}}_{\mathrm{s.id}}(\sigma_{\mathrm{major} = \str{CS}}(\mathrm{students}))$, the 6 CS students, and pushes it down through the whole tree that stage 1 produced.
On the way it reaches $D_{\mathrm{e.course}}$, which still reads `s.id`.
Its definition is still open, so the push-down rules treat it like any set projection and widen it to $D_{\mathrm{e.course}, \mathrm{s.id}}$: the 18 pairs of a CS student and a course that student sat.

Both places that read the domain get the same widened domain, but in cod that follows from how it is implemented.
Plan nodes in cod are immutable and shared by reference counting: two places can hold the same domain node, and a rewrite never changes a node but builds a new one.
The left outer join of the count-bug fix reads $D_{\mathrm{e.course}}$ on both sides, so the outer pass pushes $D_{\mathrm{s.id}}$ into both sides.
The push into the left side builds the widened domain and records it in a memo, keyed by the old domain node and the pushed domain.
The push into the right side finds that entry and reuses the same node, so the two places still share one domain after stage 2.
Without the memo, the right push would build a second, equal domain, and the domain would no longer be shared.
We don't expect other engines to work this way: it relies on plan nodes that several parents can hold and that can be compared by identity.
DuckDB's plan, for example, is a tree in which every operator owns its children.
DuckDB gets similar sharing in another way: the delim join that computes a domain owns its definition, and each place that reads the domain is a dedicated `DelimGet` node that refers to it by a numeric id, its table index.
DuckDB uses the top-down strategy, so no later pass ever widens a domain, and it never needs what cod's memo does here.

<figure>
  <div class="diagram">{{#include diagrams/bu2-late-open.svg}}</div>
  <figcaption><b>Bottom-up after stage 2, late materialisation.</b> No dependent join is left. Both readers of the inner domain read the widened $D_{\mathrm{e.course}, \mathrm{s.id}}$. Each domain is still an ordinary expression: both readers of $D_{\mathrm{e.course}, \mathrm{s.id}}$ hold the same node, and each of them evaluates it.</figcaption>
</figure>

#### Stage 3: materialising the domains

Until now, each domain has been an ordinary expression.
In the diagram above, two places read $D_{\mathrm{e.course}, \mathrm{s.id}}$, and each of them evaluates it, with $D_{\mathrm{s.id}}$ inside it.
Nothing has computed a domain once for all its readers yet, and that is what kept the definition of $D_{\mathrm{e.course}}$ open in stage 2.
Once no dependent join is left, no rewrite will change a domain any more, so the last step materialises each one: it is computed once, and every other place that reads it gets a reference to that result.

<figure>
  <div class="diagram">{{#include diagrams/bu2-late.svg}}</div>
  <figcaption><b>Bottom-up after stage 3, late materialisation.</b> The same plan as after stage 2, but each domain is computed once: materialised at the first place that reads it, and a reference at the second.</figcaption>
</figure>

### Bottom-up with early materialisation

#### Stage 1: the inner dependent join

Early materialisation has no separate third stage, because it materialises each domain in the stage that builds it.
The inner pass builds the same domain, $D_{\mathrm{e.course}}$, but materialises it at once.
From here on its definition is frozen: it is one producer with the fixed schema $\{\mathrm{e.course}\}$, and the second place that reads it holds a reference to it.

<figure>
  <div class="diagram">{{#include diagrams/bu1-early.svg}}</div>
  <figcaption><b>Bottom-up after stage 1, early materialisation.</b> The same plan as with late materialisation, except that $D_{\mathrm{e.course}}$ is materialised.</figcaption>
</figure>

#### Stage 2: the outer dependent join

The outer pass starts as with late materialisation: it moves the filter `e.sid = s.id` into the outer join's predicate, builds $D_{\mathrm{s.id}}$, and pushes it down until it reaches $D_{\mathrm{e.course}}$.
This time the domain's definition is frozen: its readers were built against the schema $\{\mathrm{e.course}\}$, so its columns can't change.
The rewriter binds `s.id` inside it and projects back to `e.course`: the 18 courses that any CS student sat.
Where late materialisation widened the domain, early materialisation joins $D_{\mathrm{s.id}}$ in again next to every reader.

<figure>
  <div class="diagram">{{#include diagrams/bu2-early.svg}}</div>
  <figcaption><b>Bottom-up after stage 2, early materialisation.</b> Where the late plan reads $D_{\mathrm{e.course}, \mathrm{s.id}}$, 18 pairs, this plan reads $D_{\mathrm{s.id}} \times D_{\mathrm{e.course}}$, which pairs each of the 6 CS students with each of the 18 courses: 108 pairs. Every operator above it carries the 108 pairs, and the join back to the 42 exam rows of <code>e</code> on <code>e.course</code> produces 216 rows, where the late plan's produces 36.</figcaption>
</figure>

Keeping the domain's columns is correct, because a domain may be any duplicate-free superset of the bindings it supplies (Neumann 2024, Theorem 4.1).
It pairs every CS student with every course that any CS student sat.
The count-bug fix keeps every pair, with a count of 0 for a pair that doesn't occur, and only the operators above the count remove those pairs.
The factor grows with the data: at a real university, with thousands of CS students and hundreds of courses, that is hundreds of thousands of pairs, where each student needs only the handful of courses they took.

## Top-down: outermost first

This is the 2025 algorithm.
The 2024 formalization report shows that it is the same push-down rules applied from the outside in, plus one law for a domain that reaches a nested dependent join:

<div class="law"><span class="lname">Neumann 2024, Lemma 4.18</span><span class="lf">$D \bowtie^{\mathrm{dep}} (R_{1} \bowtie^{\mathrm{dep}} R_{2}) \equiv (D \bowtie^{\mathrm{dep}} R_{1}) \bowtie^{\mathrm{dep}} R_{2}$</span></div>

### Stage 1: the outer dependent join

The outer pass builds $D_{\mathrm{s.id}}$ and pushes it into the right side.
When it reaches the inner dependent join, it goes into that join's left side only, where it meets `exams e` like any leaf: $\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(D_{\mathrm{s.id}} \times e)$.
The inner join's left side now produces `s.id` itself.

<figure>
  <div class="diagram">{{#include diagrams/td1.svg}}</div>
  <figcaption><b>Top-down after stage 1.</b> The outer join is a regular semi join on <code>s.id</code>. The inner dependent join is untouched apart from its left side.</figcaption>
</figure>

### Stage 2: the inner dependent join

The inner domain is built from the new left side, so it has `s.id` as well as `e.course`: $D_{\mathrm{e.course}, \mathrm{s.id}} = \Pi^{\mathrm{set}}_{\mathrm{e.course}, \mathrm{s.id}}(\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(D_{\mathrm{s.id}} \times e))$, the 18 pairs of a CS student and a course they sat.
It has no free attributes when it is built, so nothing later ever pushes another domain into it, and it can be materialised right away.

<figure>
  <div class="diagram">{{#include diagrams/td2.svg}}</div>
  <figcaption><b>Top-down after stage 2,</b> shown with its domains materialised. Top-down gives the same plan whether they are materialised early or late, because no rewrite changes a domain after it is built. The same inner domain as bottom-up with late materialisation, built once, with no node changed after it was built.</figcaption>
</figure>

## Substitution

In every plan so far, where a domain meets a subtree that doesn't read it, the push-down rules write a cross product $D \times T$.
An example is $\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(D_{\mathrm{s.id}} \times e)$ in top-down stage 1.
*Substitution* replaces such a cross product with a map.
When a filter above $T$ declares each attribute of the domain equal to an attribute of $T$, the plan computes the domain's attribute from $T$ instead, and keeps the filter: $\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(D_{\mathrm{s.id}} \times e)$ becomes $\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(\chi_{\mathrm{s.id} : \mathrm{e.sid}}(e))$.
The 2015 paper describes this (§3.3), and the 2025 paper finds the equal attributes with equivalence classes (§3.2).
cod applies it with `Substitute::Always` wherever it can, without a cost decision.

The map produces more than the domain: $\chi_{\mathrm{s.id} : \mathrm{e.sid}}(e)$ gives an `s.id` for every exam, not only for the exams of CS students.
That is allowed, because a domain may be any duplicate-free superset of the bindings it supplies (Neumann 2024, Theorem 4.1), and a join further up removes the extra rows.
It also means that the plan below the map works on more rows: in the plans below, the inner domain holds the 36 pairs of every student and the courses they sat, where without substitution it held the 18 pairs of CS students.
Whether to substitute is a cost decision.

<figure>
  <div class="diagram">{{#include diagrams/td-subst.svg}}</div>
  <figcaption><b>Top-down with substitution.</b> No cross product is left. $\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(D_{\mathrm{s.id}} \times e)$ became a map over <code>e</code>, and the cross product of the inner domain with <code>e2</code> became two maps over <code>e2</code>. $D_{\mathrm{s.id}}$ doesn't appear at all: the semi join with the CS students at the top removes the other students' rows. 736 rows.</figcaption>
</figure>

<figure>
  <div class="diagram">{{#include diagrams/bu-late-subst.svg}}</div>
  <figcaption><b>Bottom-up with late materialisation and substitution.</b> The same inner part as top-down. The difference is above it: the filter <code>e.sid = s.id</code> sits in the outermost join's predicate, so the middle join matches on <code>e.course</code> alone and produces 71 rows. 705 rows.</figcaption>
</figure>

<figure>
  <div class="diagram">{{#include diagrams/bu-early-subst.svg}}</div>
  <figcaption><b>Bottom-up with early materialisation and substitution.</b> The cross product with <code>e2</code> under the group by became two maps, but $D_{\mathrm{s.id}} \times D_{\mathrm{e.course}}$ stays. Substitution only replaces a cross product of a domain with a subtree that doesn't read it. This one comes from the rule for a frozen domain, which joins $D_{\mathrm{s.id}}$ in next to it. It is larger than without substitution, 144 pairs, because the frozen domain is now computed from every student's exams and holds all 24 courses. 1,541 rows.</figcaption>
</figure>

## The work each plan does

<span class="tag measured">Measured in cod</span>cod runs each plan on the example data and adds up the rows that every operator produces.
That number is a rough approximation of the work a plan does, meant to show how the plans differ from each other, not what any of them would cost in an engine.
The rows are counted exactly, but rows are not the only cost: a hash join also builds a hash table, a group by hashes its input, and an engine's costs depend on its operators, its memory and how the data is distributed, none of which the count sees.
The data is also small: 12 students and 42 exams.
A materialised node and everything below it count once, because they are computed once.
A domain that isn't materialised counts at every place that reads it, because each of them evaluates it.
Small differences in the count say little; a difference of several times, or one that grows with the data, is what the count can show.

The diagrams show the plans as the unnesting rules produce them.
Where a domain meets a subtree that doesn't read it, the rules write a cross product, and leave the query's filter above it, as in $\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(D_{\mathrm{s.id}} \times e)$.
An engine doesn't compute that cross product: a later optimizer pass moves the filter into the join, which then produces only the 24 matching rows instead of 252.
Before counting, cod runs such a pass, `eliminate_cross_join`, named after the DataFusion rule that does the same.
It turns every filter directly on a cross product into a join.
A cross product with no filter on it, such as $D_{\mathrm{s.id}} \times D_{\mathrm{e.course}}$ in the early-materialisation plan, stays.

| Plan | Rows, all nodes | Largest node | With substitution |
|---|---:|---:|---:|
| Bottom-up, late materialisation | 395 | 42 | 705 |
| Bottom-up, early materialisation | 1,241 | 216 | 1,541 |
| Top-down | 400 | 42 | 736 |

Without substitution, bottom-up with late materialisation and top-down produce about the same number of rows, 395 and 400.
Both carry only the 18 pairs of a CS student and a course that student sat.
They differ in how they join the levels back together.
Top-down joins the inner result to the exams of CS students on both `e.course` and `s.id`, which produces 24 rows.
Bottom-up moved the filter `e.sid = s.id` into the outermost join's predicate, so its middle join matches on `e.course` alone and produces 36.
Early materialisation produces about three times as many rows, 1,241.
It carries the 108 pairs of $D_{\mathrm{s.id}} \times D_{\mathrm{e.course}}$ through the count and into the join back to `exams e`, which produces 216 rows.

With substitution, each plan produces more rows than without it: 705, 736 and 1,541.
Substitution computes `s.id` from `e.sid` for every exam, so the plan below the maps works on the exams of all 12 students, where the join with $D_{\mathrm{s.id}}$ kept only those of the 6 CS students.
As the section on substitution says, the inner domain then holds 36 pairs instead of 18.
On this data, with half the students in CS, joining with the domain looks cheaper than substituting; with fewer students in the domain it would look cheaper still, and with nearly all of them substitution could win.
Whether to substitute is a cost decision, which cod doesn't make.

The difference that matters is how the work grows.
The table below runs the three plans without substitution on the same kind of data at three sizes: twice as many courses as students, each student sitting 3 consecutive courses, and half the students in CS.

| Students | Courses | Bottom-up, late | Bottom-up, early | Top-down | Early ÷ top-down |
|---:|---:|---:|---:|---:|---:|
| 12 | 24 | 395 | 1,241 | 400 | 3.1 |
| 24 | 48 | 779 | 4,349 | 784 | 5.5 |
| 48 | 96 | 1,547 | 16,181 | 1,552 | 10.4 |

Late materialisation and top-down double when the data doubles: they carry the pairs of a CS student and a course that student sat, 3 for each CS student.
Early materialisation grows about 3.5 times: its cross product pairs every CS student with every course any CS student sat, so it grows with the number of CS students times the number of courses.
At 48 students that is 24 × 72 = 1,728 pairs, where 72 occur.
The ratio between the plans depends on the data more than on the query, and it keeps growing with the data.
That is the problem the 2025 paper describes.

## Why bottom-up with late materialisation is impractical

<span class="tag hypothesis">Our reasoning</span>cod shows that the late-materialisation plan is correct and cheap.
It doesn't show what producing it costs a real optimizer, because cod builds new nodes in every rewrite anyway and computes each node's attributes on demand.
In an engine, widening $D_{\mathrm{e.course}}$ in stage 2 means changing the schema of a node that several places already read:

- **Rewrites stop being local.** With early materialisation, the rewriter handles each reader of $D_{\mathrm{e.course}}$ on its own: it puts $D_{\mathrm{s.id}} \times$ next to the reference, and the reference's columns stay $\{\mathrm{e.course}\}$.
  With late materialisation, what every reader produces depends on one decision taken at the shared node: once it is widened to $D_{\mathrm{e.course}, \mathrm{s.id}}$, every reader produces `s.id` too.
  Compare the two bottom-up stage 2 diagrams: late, both readers get $D_{\mathrm{e.course}, \mathrm{s.id}}$; early, each reader keeps $D_{\mathrm{e.course}}$ and gets its own cross product with $D_{\mathrm{s.id}}$.
- **All readers must get the same new node.** The rewriter reaches the shared node once per reader, and has to give each the same widened node.
  A reader it rewrote before deciding to widen has to be revisited.
  cod avoids this with a memo keyed by the shared node and the domain being pushed.
- **Readers outside the rewritten region.** A reader that isn't inside the dependent join being unnested doesn't receive the outer domain, and still needs the narrow node.
  Then the rewriter has to keep both versions, and the node is no longer shared.
  It can't know whether this happens until it has seen every reader.
- **References with their own column lists.** In an engine where a reader of a shared domain is a leaf that refers to it and lists its columns, such as DuckDB's `DelimGet`, widening changes the column list of every reference and everything resolved against it.
  With fixed columns, no reference changes.

Early materialisation avoids all of this: a materialised domain is a producer with a fixed schema, and the rewriter only adds a cross product next to each reference, one reference at a time.
That is why we think it is the natural choice for a bottom-up implementation, and why bottom-up leads to the cross product in practice.
Top-down needs neither: each domain is complete when it is built, so it can be materialised at once and is never touched again.

DuckDB fits this reading.
<span class="tag source">DuckDB source</span>It uses the top-down strategy and has done so since nested subqueries were added in 2019.
In v1.5.6, pushing a domain into an already built domain (a delim join) throws "Nested lateral joins or lateral joins in correlated subqueries are not (yet) supported": there is no rule for it.
Since v2.0 it turns each domain into a materialised CTE, but only after unnesting is complete, so nothing is ever pushed into one.
Neither the code nor the commit says why it chose this order.

## What we think Umbra and HyPer do

<span class="tag source">From the papers</span>The 2015 algorithm is bottom-up and was built in HyPer.
Its §3.2 recommends computing $D$ once and, where possible, reading it from the hash table of the join that builds on the outer side.
The 2025 paper, evaluated on Umbra only, describes the cross product of two domains with nested dependent joins in §2.3.
Its figure for the second pass keeps the inner domain as $\Pi_{\mathrm{T2.b}}(\ldots)$, the counterpart of $\Pi_{\mathrm{e.course}}$ here, and joins the outer domain in again above it, which is the early-materialisation shape above.
The paper doesn't say why its engine keeps the inner domain's columns.
It credits Sam Arch with reporting the problem.
Its motivating query, `crash.sql`, has six nested dependent joins.

<span class="tag hypothesis">Hypothesis</span>The engine materialises each domain as soon as its dependent join is unnested, so a later pass can't widen it.
Several reasonable choices lead there, each our inference and none checked in Umbra or HyPer:

- Computing $D$ once, or reading it from a join's hash table, turns $D$ from an expression into an object tied to a physical join and its input.
- Translating SQL recursively finishes the innermost subquery first, so bottom-up is the natural order for a translator.
- Plan nodes that store resolved column references make adding a column to a finished, shared node an awkward rewrite, so crossing it with $D$ is the easy and correct option.
- If plan nodes can't be shared, the only way for several places to read one $D$ during the rewrite is a reference to a materialised producer with a fixed schema.
  That is early materialisation.
  We don't know how Umbra represents its plans.

Each choice is reasonable on its own, and together they give the cross product.
The problem lives in the interaction between the 2015 rules and sensible implementation choices, not in the rules: the algebra proves the rewrites correct, but says nothing about whether they stay cheap.
It surfaced with SQL generated from user-defined functions, nested deeper than hand-written benchmark queries usually go.

Only the paper's author or Umbra's code can confirm or refute the hypothesis.

## Sources

- T. Neumann and A. Kemper, *Unnesting Arbitrary Queries*, BTW 2015: the bottom-up algorithm, the push-down rules, and computing $D$ once (§3.2).
- T. Neumann, *A Formalization of Top-Down Unnesting*, 2024: a domain may be a superset (Theorem 4.1), substitution (Lemma 4.2), nested dependent joins (Lemma 4.18), and the top-down algorithm as push-down rules (§5).
- T. Neumann, *Improving Unnesting of Complex Queries*, BTW 2025: the cross product (§2.3), the top-down algorithm and equivalence classes (§3), evaluation on Umbra (§5).
- DuckDB's source, read on 21 December 2026 at commit `7a68f04` and the tags v2.0.1 and v1.5.6: `flatten_dependent_join.cpp`, `delim_join_cte_rewriter.cpp` and `plan_subquery.cpp`.
- cod at commit `fe58568`: `decorrelate_with` with `Order::BottomUp` or `Order::TopDown` and `Materialise::Afterwards` or `Materialise::Immediately`.
  The example data is generated by a small program next to the diagrams.
  The stage 1 plans were checked against cod: each gives the query's rows, and decorrelating it gives the same final plan as decorrelating the base query.

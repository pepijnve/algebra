<header style="display:flex;flex-direction:column;gap:0.6rem">
  <h1>Unnesting order and the domain cross product</h1>
  <p class="lede">With two levels of correlated subqueries, the bottom-up unnesting algorithm of Neumann and Kemper (2015) can build the cross product of two domains, which grows with the data. Whether it does depends on when each domain is materialised. Top-down unnesting (Neumann, 2025) avoids the cross product without having to change a domain after it is built.</p>
  <p class="meta">All plans and row counts on this page come from <code>cod</code>, our teaching model of the algebra, and the diagrams from its <code>diagram</code> crate, both at commit <code>0b88d52</code>. Statements about Umbra and HyPer are marked as hypotheses where we haven't checked them.</p>
</header>

<h2>Summary</h2>
<ul>
  <li>Unnesting a dependent join computes a <em>domain</em> <code>D</code>: the distinct values of the outer attributes that the subquery reads. An engine computes <code>D</code> once and lets several places read it.</li>
  <li>Bottom-up unnests the innermost subquery first. Its domain can still read an outer attribute whose values only the outer pass supplies. When the outer pass reaches that domain, what it can do depends on whether the domain's definition is still open. With <em>late materialisation</em> it is, and the outer pass adds the outer attribute to the domain. With <em>early materialisation</em> it was frozen when the domain was built, and the outer pass can only cross the domain with the outer one.</li>
  <li>Keeping the definition open gives a good plan but means changing a shared node under every reader, which we think is impractical in an engine. Freezing it is easy to implement and builds the cross product. That is the shape the 2025 paper shows in §2.3.</li>
  <li>Top-down unnests the outermost subquery first. Every domain has all the outer columns it needs when it is built, so no domain ever has to change and there is no cross product.</li>
</ul>

<h2>The query</h2>
<p>CS students with a course they sat only once, on the usual tables <code>students(id, name, major)</code> and <code>exams(sid, course, grade)</code>, with one row in <code>exams</code> per attempt:</p>
<pre><code>select s.name from students s
where s.major = 'CS' and exists (
  select * from exams e
  where e.sid = s.id and (
    select count(*) from exams e2
    where e2.course = e.course and e2.sid = s.id) &lt; 2)</code></pre>
<p>The innermost subquery counts a student's attempts at one course. It uses <code>e.course</code>, a column of the middle level's <code>exams</code>, and <code>s.id</code>, a column of the outermost level's <code>students</code>. The middle level's filter uses <code>s.id</code> as well, but the middle level has no <code>students</code> of its own, so it can't supply values of <code>s.id</code> to the subquery inside it. That is the shape that causes the problem. The query has the structure of the example in §2.3 of the 2025 paper, with an <code>EXISTS</code> in the middle.</p>
<p>The example data is generated to have many courses, each taken by a few students:</p>
<ul>
  <li><code>students</code>: 12 students, 6 of them in CS.</li>
  <li><code>exams</code>: there are 24 courses, and each student sits 3 consecutive ones, so each student shares one course with the next. Ann retakes all three of hers, and Cid, Gus and Kim retake their first: 42 rows.</li>
</ul>
<p>The query returns Cid, Eva, Gus, Ida and Kim: every CS student except Ann, who retook all her courses. Every plan below returns the same 5 rows.</p>
<p>The filter <code>count(*) &lt; 2</code> also holds for a count of 0. That matters for the plans below: the count-bug fix of unnesting gives a count of 0 to every pair of a student and a course without attempts, and this filter keeps those rows, so an optimizer can't drop them early. A filter such as <code>1 &lt; count(*)</code> would let it.</p>

<h3>Notation in the diagrams</h3>
<dl class="legend">
  <dt>⋈<sup>dep</sup>, ⋉<sup>dep</sup></dt><dd>Dependent join and dependent semi join: the right side is evaluated once for every left row, and may read the left row's attributes.</dd>
  <dt>⋈, ⋉, ⟕, ×</dt><dd>Join, semi join, left outer join, cross product.</dd>
  <dt>natural A</dt><dd>A join "natural A" matches a left row and a right row when they have the same values for the attributes A, where NULL matches NULL. A appears once in the result. Both inputs have attributes named A because a domain keeps the names of the attributes it holds: D<sub>e.course</sub> has an attribute e.course, a copy of the one in <code>exams e</code>. In SQL, a derived table can't have a column called e.course, so the domain would get its own alias, say <code>d</code>, and the join would be written <code>e.course IS NOT DISTINCT FROM d.course</code>.</dd>
  <dt>σ, Π, Π<sup>set</sup>, χ, Γ</dt><dd>Selection, projection, duplicate-eliminating projection, map (computes a new attribute), group by with aggregates.</dd>
  <dt>D<sub>s.id</sub></dt><dd>A domain: a Π<sup>set</sup> marked as the domain of a dependent join, named after the attributes it holds. Every place that reads a domain holds the same node.</dd>
  <dt>→ D<sub>s.id</sub></dt><dd>A second place that reads the same domain node. The domain is drawn in full where it first appears. Each place still evaluates it.</dd>
  <dt>materialised D<sub>s.id</sub></dt><dd>A domain computed once. "→ materialised D<sub>s.id</sub>" is a second place that reads the computed result.</dd>
</dl>

<figure>
  <div class="diagram">{{#include diagrams/base.svg}}</div>
  <figcaption><b>The base plan.</b> Two dependent joins, one inside the other. The inner one's right side reads <code>s.id</code> and <code>e.course</code>; only <code>e.course</code> comes from its own left side.</figcaption>
</figure>

<h2>Early and late materialisation</h2>
<p>A domain is read in more than one place. In this query, the scalar <code>count(*)</code> reads its domain twice, and a join whose two sides both read the outer attributes does the same. An engine computes the domain once and lets every place read the result, so a domain is a shared node with several readers. Materialisation is the step that turns a domain into such a computed, shared result. The two approaches differ in what they allow afterwards.</p>
<ul>
  <li><strong>Late materialisation</strong> keeps each domain an ordinary expression until unnesting is complete, and only then materialises it. Until that last moment, the domain's definition stays open: a later rewrite may still change it, including its columns. A change to it is a change for every reader at once. cod models this as <code>Materialise::Afterwards</code>. DuckDB also materialises its domains only after unnesting, but because it uses the top-down strategy, it never has to choose between the two options: no later pass changes a domain, so an open and a frozen definition give the same plan.</li>
  <li><strong>Early materialisation</strong> materialises each domain as soon as it is built, and freezes its definition. Its columns are fixed, because its readers were built against them. A later rewrite that needs more from the domain can't change it; it can only add something next to each reader. cod models this as <code>Materialise::Immediately</code>.</li>
</ul>
<p>Early materialisation is the best hypothesis we have found for the cross product of two domains that Neumann describes in §2.3 of the 2025 paper. We haven't checked it in Umbra or HyPer; the section on them below gives the reasoning.</p>
<p>cod's first implementation of bottom-up unnesting was implicitly the late variant. It copied each domain instead of sharing it, so every domain stayed an ordinary expression that later rewrites could widen. The problem from the 2025 paper therefore never showed up in its plans, until we modelled early materialisation explicitly.</p>
<p>Both approaches compute each domain once, so when the computation happens is not what sets them apart. The difference is whether a domain's definition can still change after other parts of the plan depend on it. That only matters if a later pass needs to change a domain an earlier pass built. Bottom-up unnesting does, as the next section shows; top-down never does.</p>

<h2>Bottom-up: innermost first</h2>
<p>This is the 2015 algorithm. For each dependent join, from the inside out, it computes the domain from the join's left side, <code>D = Π<sup>set</sup><sub>F(right) ∩ A(left)</sub>(left)</code>, and pushes <code>D</code> down into the right side until nothing there reads the left side any more. <code>F(right)</code> are the free attributes of the right side: those it reads but doesn't produce itself. <code>A(left)</code> are the attributes the left side produces. The domain holds the free attributes that the left side can supply.</p>

<p>Below, the stages are worked out first with late materialisation, then with early materialisation, which is compared with the late plan at each stage.</p>

<h3>Bottom-up with late materialisation</h3>
<h4>Stage 1: the inner dependent join</h4>
<p>The inner join's left side is <code>σ<sub>e.sid = s.id</sub>(exams e)</code>. <code>e.course</code> is a column of <code>exams</code>, so this input supplies its values itself. <code>s.id</code> is different: the filter uses it, but it is a column of <code>students</code> in the outer query, and it has no value until the outer dependent join supplies one. The right side's free attributes are <code>F(right) = {e.course, s.id}</code>, and the left side produces <code>A(left) = {e.sid, e.course, e.grade}</code>. Their intersection is <code>{e.course}</code>, so the domain is built from <code>e.course</code> alone: <code>D<sub>e.course</sub> = Π<sup>set</sup><sub>e.course</sub>(σ<sub>e.sid = s.id</sub>(e))</code>. It still has <code>s.id</code> free, because its input's filter uses it. The scalar <code>count(*)</code> needs <code>D<sub>e.course</sub></code> twice: once to group by, and once on the left of an outer join, so that a course with no matching attempts still gets a count of 0 instead of no row (the count-bug fix).</p>
<figure>
  <div class="diagram">{{#include diagrams/bu1-late.svg}}</div>
  <figcaption><b>Bottom-up after stage 1, late materialisation.</b> <code>D<sub>e.course</sub></code> is an ordinary node that two places read: the left side of the outer join, and the cross product with <code>e2</code>, which holds the reference "→ D<sub>e.course</sub>". Its definition is still open. The outer dependent semi join is still there.</figcaption>
</figure>
<h4>Stage 2: the outer dependent join</h4>
<p>The outer pass first tries <em>simple unnesting</em>: it moves filters that read the outer query out of the right side and into the outer join's predicate, where they become an ordinary join condition. It only looks through selections and regular joins. Before stage 1, the middle level was a dependent join, which it doesn't look through. After stage 1 it is a regular join, so the filter <code>e.sid = s.id</code> on the middle level's <code>exams e</code> moves up into the predicate of the outer semi join. The other places that read <code>s.id</code> stay: the filter under the group by, and <code>D<sub>e.course</sub></code>, whose input filters on it. Both sit below the left outer join that the count-bug fix added, which simple unnesting doesn't look through. Because the right side still reads <code>s.id</code>, the outer pass builds <code>D<sub>s.id</sub> = Π<sup>set</sup><sub>s.id</sub>(σ<sub>major = 'CS'</sub>(students))</code>, the 6 CS students, and pushes it down through the whole tree that stage 1 produced. On the way it reaches <code>D<sub>e.course</sub></code>, which still reads <code>s.id</code>. Its definition is still open, so the push-down rules treat it like any set projection and widen it to <code>D<sub>e.course, s.id</sub></code>: the 18 pairs of a CS student and a course that student sat.</p>
<p>Both places that read the domain get the same widened domain, but in cod that follows from how it is implemented. Plan nodes in cod are immutable and shared by reference counting: two places can hold the same domain node, and a rewrite never changes a node but builds a new one. The left outer join of the count-bug fix reads <code>D<sub>e.course</sub></code> on both sides, so the outer pass pushes <code>D<sub>s.id</sub></code> into both sides. The push into the left side builds the widened domain and records it in a memo, keyed by the old domain node and the pushed domain. The push into the right side finds that entry and reuses the same node, so the two places still share one domain after stage 2. Without the memo, the right push would build a second, equal domain, and the domain would no longer be shared. We don't expect other engines to work this way: it relies on plan nodes that several parents can hold and that can be compared by identity. DuckDB's plan, for example, is a tree in which every operator owns its children. DuckDB gets similar sharing in another way: the delim join that computes a domain owns its definition, and each place that reads the domain is a dedicated <code>DelimGet</code> node that refers to it by a numeric id, its table index. DuckDB uses the top-down strategy, so no later pass ever widens a domain, and it never needs what cod's memo does here.</p>
<figure>
  <div class="diagram">{{#include diagrams/bu2-late-open.svg}}</div>
  <figcaption><b>Bottom-up after stage 2, late materialisation.</b> No dependent join is left. Both readers of the inner domain read the widened <code>D<sub>e.course, s.id</sub></code>. Each domain is still an ordinary expression: both readers of <code>D<sub>e.course, s.id</sub></code> hold the same node, and each of them evaluates it.</figcaption>
</figure>
<h4>Stage 3: materialising the domains</h4>
<p>Until now, each domain has been an ordinary expression. In the diagram above, two places read <code>D<sub>e.course, s.id</sub></code>, and each of them evaluates it, with <code>D<sub>s.id</sub></code> inside it. Nothing has computed a domain once for all its readers yet, and that is what kept the definition of <code>D<sub>e.course</sub></code> open in stage 2. Once no dependent join is left, no rewrite will change a domain any more, so the last step materialises each one: it is computed once, and every other place that reads it gets a reference to that result.</p>
<figure>
  <div class="diagram">{{#include diagrams/bu2-late.svg}}</div>
  <figcaption><b>Bottom-up after stage 3, late materialisation.</b> The same plan as after stage 2, but each domain is computed once: materialised at the first place that reads it, and a reference at the second.</figcaption>
</figure>

<h3>Bottom-up with early materialisation</h3>
<h4>Stage 1: the inner dependent join</h4>
<p>Early materialisation has no separate third stage, because it materialises each domain in the stage that builds it. The inner pass builds the same domain, <code>D<sub>e.course</sub></code>, but materialises it at once. From here on its definition is frozen: it is one producer with the fixed schema <code>{e.course}</code>, and the second place that reads it holds a reference to it.</p>
<figure>
  <div class="diagram">{{#include diagrams/bu1-early.svg}}</div>
  <figcaption><b>Bottom-up after stage 1, early materialisation.</b> The same plan as with late materialisation, except that <code>D<sub>e.course</sub></code> is materialised.</figcaption>
</figure>
<h4>Stage 2: the outer dependent join</h4>
<p>The outer pass starts as with late materialisation: it moves the filter <code>e.sid = s.id</code> into the outer join's predicate, builds <code>D<sub>s.id</sub></code>, and pushes it down until it reaches <code>D<sub>e.course</sub></code>. This time the domain's definition is frozen: its readers were built against the schema <code>{e.course}</code>, so its columns can't change. The rewriter binds <code>s.id</code> inside it and projects back to <code>e.course</code>: the 18 courses that any CS student sat. Where late materialisation widened the domain, early materialisation joins <code>D<sub>s.id</sub></code> in again next to every reader.</p>
<figure>
  <div class="diagram">{{#include diagrams/bu2-early.svg}}</div>
  <figcaption><b>Bottom-up after stage 2, early materialisation.</b> Where the late plan reads <code>D<sub>e.course, s.id</sub></code>, 18 pairs, this plan reads <code>D<sub>s.id</sub> × D<sub>e.course</sub></code>, which pairs each of the 6 CS students with each of the 18 courses: 108 pairs. Every operator above it carries the 108 pairs, and the join back to the 42 exam rows of <code>e</code> on <code>e.course</code> produces 216 rows, where the late plan's produces 36.</figcaption>
</figure>
<p>Keeping the domain's columns is correct, because a domain may be any duplicate-free superset of the bindings it supplies (Neumann 2024, Theorem 4.1). It pairs every CS student with every course that any CS student sat. The count-bug fix keeps every pair, with a count of 0 for a pair that doesn't occur, and only the operators above the count remove those pairs. The factor grows with the data: at a real university, with thousands of CS students and hundreds of courses, that is hundreds of thousands of pairs, where each student needs only the handful of courses they took.</p>

<h2>Top-down: outermost first</h2>
<p>This is the 2025 algorithm. The 2024 formalization report shows that it is the same push-down rules applied from the outside in, plus one law for a domain that reaches a nested dependent join:</p>
<pre><code>D ⋈dep (R1 ⋈dep R2)  ≡  (D ⋈dep R1) ⋈dep R2        (Neumann 2024, Lemma 4.18)</code></pre>

<h3>Stage 1: the outer dependent join</h3>
<p>The outer pass builds <code>D<sub>s.id</sub></code> and pushes it into the right side. When it reaches the inner dependent join, it goes into that join's left side only, where it meets <code>exams e</code> like any leaf: <code>σ<sub>e.sid = s.id</sub>(D<sub>s.id</sub> × e)</code>. The inner join's left side now produces <code>s.id</code> itself.</p>
<figure>
  <div class="diagram">{{#include diagrams/td1.svg}}</div>
  <figcaption><b>Top-down after stage 1.</b> The outer join is a regular semi join on <code>s.id</code>. The inner dependent join is untouched apart from its left side.</figcaption>
</figure>

<h3>Stage 2: the inner dependent join</h3>
<p>The inner domain is built from the new left side, so it has <code>s.id</code> as well as <code>e.course</code>: <code>D<sub>e.course, s.id</sub> = Π<sup>set</sup><sub>e.course, s.id</sub>(σ<sub>e.sid = s.id</sub>(D<sub>s.id</sub> × e))</code>, the 18 pairs of a CS student and a course they sat. It has no free attributes when it is built, so nothing later ever pushes another domain into it, and it can be materialised right away.</p>
<figure>
  <div class="diagram">{{#include diagrams/td2.svg}}</div>
  <figcaption><b>Top-down after stage 2,</b> shown with its domains materialised. Top-down gives the same plan whether they are materialised early or late, because no rewrite changes a domain after it is built. The same inner domain as bottom-up with late materialisation, built once, with no node changed after it was built.</figcaption>
</figure>

<h2>Substitution</h2>
<p>In every plan so far, where a domain meets a subtree that doesn't read it, the push-down rules write a cross product <code>D × T</code>. An example is <code>σ<sub>e.sid = s.id</sub>(D<sub>s.id</sub> × e)</code> in top-down stage 1. <em>Substitution</em> replaces such a cross product with a map. When a filter above <code>T</code> declares each attribute of the domain equal to an attribute of <code>T</code>, the plan computes the domain's attribute from <code>T</code> instead, and keeps the filter: <code>σ<sub>e.sid = s.id</sub>(D<sub>s.id</sub> × e)</code> becomes <code>σ<sub>e.sid = s.id</sub>(χ<sub>s.id: e.sid</sub>(e))</code>. The 2015 paper describes this (§3.3), and the 2025 paper finds the equal attributes with equivalence classes (§3.2). cod applies it with <code>Substitute::Always</code> wherever it can, without a cost decision.</p>
<p>The map produces more than the domain: <code>χ<sub>s.id: e.sid</sub>(e)</code> gives an <code>s.id</code> for every exam, not only for the exams of CS students. That is allowed, because a domain may be any duplicate-free superset of the bindings it supplies (Neumann 2024, Theorem 4.1), and a join further up removes the extra rows. It also means that the plan below the map works on more rows: in the plans below, the inner domain holds the 36 pairs of every student and the courses they sat, where without substitution it held the 18 pairs of CS students. Whether to substitute is a cost decision.</p>
<figure>
  <div class="diagram">{{#include diagrams/td-subst.svg}}</div>
  <figcaption><b>Top-down with substitution.</b> No cross product is left. <code>σ<sub>e.sid = s.id</sub>(D<sub>s.id</sub> × e)</code> became a map over <code>e</code>, and the cross product of the inner domain with <code>e2</code> became two maps over <code>e2</code>. <code>D<sub>s.id</sub></code> doesn't appear at all: the semi join with the CS students at the top removes the other students' rows. 736 rows.</figcaption>
</figure>
<figure>
  <div class="diagram">{{#include diagrams/bu-late-subst.svg}}</div>
  <figcaption><b>Bottom-up with late materialisation and substitution.</b> The same inner part as top-down. The difference is above it: the filter <code>e.sid = s.id</code> sits in the outermost join's predicate, so the middle join matches on <code>e.course</code> alone and produces 71 rows. 705 rows.</figcaption>
</figure>
<figure>
  <div class="diagram">{{#include diagrams/bu-early-subst.svg}}</div>
  <figcaption><b>Bottom-up with early materialisation and substitution.</b> The cross product with <code>e2</code> under the group by became two maps, but <code>D<sub>s.id</sub> × D<sub>e.course</sub></code> stays. Substitution only replaces a cross product of a domain with a subtree that doesn't read it. This one comes from the rule for a frozen domain, which joins <code>D<sub>s.id</sub></code> in next to it. It is larger than without substitution, 144 pairs, because the frozen domain is now computed from every student's exams and holds all 24 courses. 1,541 rows.</figcaption>
</figure>

<h2>The work each plan does</h2>
<p><span class="tag measured">Measured in cod</span>cod runs each plan on the example data and adds up the rows that every operator produces. That number is a rough approximation of the work a plan does, meant to show how the plans differ from each other, not what any of them would cost in an engine. The rows are counted exactly, but rows are not the only cost: a hash join also builds a hash table, a group by hashes its input, and an engine's costs depend on its operators, its memory and how the data is distributed, none of which the count sees. The data is also small: 12 students and 42 exams. A materialised node and everything below it count once, because they are computed once. A domain that isn't materialised counts at every place that reads it, because each of them evaluates it. Small differences in the count say little; a difference of several times, or one that grows with the data, is what the count can show.</p>
<p>The diagrams show the plans as the unnesting rules produce them. Where a domain meets a subtree that doesn't read it, the rules write a cross product, and leave the query's filter above it, as in <code>σ<sub>e.sid = s.id</sub>(D<sub>s.id</sub> × e)</code>. An engine doesn't compute that cross product: a later optimizer pass moves the filter into the join, which then produces only the 24 matching rows instead of 252. Before counting, cod runs such a pass, <code>eliminate_cross_join</code>, named after the DataFusion rule that does the same. It turns every filter directly on a cross product into a join. A cross product with no filter on it, such as <code>D<sub>s.id</sub> × D<sub>e.course</sub></code> in the early-materialisation plan, stays.</p>
<div class="table-wrap">
<table>
  <thead><tr><th>Plan</th><th class="num">Rows, all nodes</th><th class="num">Largest node</th><th class="num">With substitution</th></tr></thead>
  <tbody>
    <tr><td>Bottom-up, late materialisation</td><td class="num">395</td><td class="num">42</td><td class="num">705</td></tr>
    <tr class="bad"><td>Bottom-up, early materialisation</td><td class="num">1,241</td><td class="num">216</td><td class="num">1,541</td></tr>
    <tr><td>Top-down</td><td class="num">400</td><td class="num">42</td><td class="num">736</td></tr>
  </tbody>
</table>
</div>
<p>Without substitution, bottom-up with late materialisation and top-down produce about the same number of rows, 395 and 400. Both carry only the 18 pairs of a CS student and a course that student sat. They differ in how they join the levels back together. Top-down joins the inner result to the exams of CS students on both <code>e.course</code> and <code>s.id</code>, which produces 24 rows. Bottom-up moved the filter <code>e.sid = s.id</code> into the outermost join's predicate, so its middle join matches on <code>e.course</code> alone and produces 36. Early materialisation produces about three times as many rows, 1,241. It carries the 108 pairs of <code>D<sub>s.id</sub> × D<sub>e.course</sub></code> through the count and into the join back to <code>exams e</code>, which produces 216 rows.</p>
<p>With substitution, each plan produces more rows than without it: 705, 736 and 1,541. Substitution computes <code>s.id</code> from <code>e.sid</code> for every exam, so the plan below the maps works on the exams of all 12 students, where the join with <code>D<sub>s.id</sub></code> kept only those of the 6 CS students. As the section on substitution says, the inner domain then holds 36 pairs instead of 18. On this data, with half the students in CS, joining with the domain looks cheaper than substituting; with fewer students in the domain it would look cheaper still, and with nearly all of them substitution could win. Whether to substitute is a cost decision, which cod doesn't make.</p>
<p>The difference that matters is how the work grows. The table below runs the three plans without substitution on the same kind of data at three sizes: twice as many courses as students, each student sitting 3 consecutive courses, and half the students in CS.</p>
<div class="table-wrap">
<table>
  <thead><tr><th class="num">Students</th><th class="num">Courses</th><th class="num">Bottom-up, late</th><th class="num">Bottom-up, early</th><th class="num">Top-down</th><th class="num">Early ÷ top-down</th></tr></thead>
  <tbody>
    <tr><td class="num">12</td><td class="num">24</td><td class="num">395</td><td class="num">1,241</td><td class="num">400</td><td class="num">3.1</td></tr>
    <tr><td class="num">24</td><td class="num">48</td><td class="num">779</td><td class="num">4,349</td><td class="num">784</td><td class="num">5.5</td></tr>
    <tr><td class="num">48</td><td class="num">96</td><td class="num">1,547</td><td class="num">16,181</td><td class="num">1,552</td><td class="num">10.4</td></tr>
  </tbody>
</table>
</div>
<p>Late materialisation and top-down double when the data doubles: they carry the pairs of a CS student and a course that student sat, 3 for each CS student. Early materialisation grows about 3.5 times: its cross product pairs every CS student with every course any CS student sat, so it grows with the number of CS students times the number of courses. At 48 students that is 24 × 72 = 1,728 pairs, where 72 occur. The ratio between the plans depends on the data more than on the query, and it keeps growing with the data. That is the problem the 2025 paper describes.</p>

<h2>Why bottom-up with late materialisation is impractical</h2>
<p><span class="tag hypothesis">Our reasoning</span>cod shows that the late-materialisation plan is correct and cheap. It doesn't show what producing it costs a real optimizer, because cod builds new nodes in every rewrite anyway and computes each node's attributes on demand. In an engine, widening <code>D<sub>e.course</sub></code> in stage 2 means changing the schema of a node that several places already read:</p>
<ul>
  <li><strong>Rewrites stop being local.</strong> With early materialisation, the rewriter handles each reader of <code>D<sub>e.course</sub></code> on its own: it puts <code>D<sub>s.id</sub> ×</code> next to the reference, and the reference's columns stay <code>{e.course}</code>. With late materialisation, what every reader produces depends on one decision taken at the shared node: once it is widened to <code>D<sub>e.course, s.id</sub></code>, every reader produces <code>s.id</code> too. Compare the two bottom-up stage 2 diagrams: late, both readers get <code>D<sub>e.course, s.id</sub></code>; early, each reader keeps <code>D<sub>e.course</sub></code> and gets its own cross product with <code>D<sub>s.id</sub></code>.</li>
  <li><strong>All readers must get the same new node.</strong> The rewriter reaches the shared node once per reader, and has to give each the same widened node. A reader it rewrote before deciding to widen has to be revisited. cod avoids this with a memo keyed by the shared node and the domain being pushed.</li>
  <li><strong>Readers outside the rewritten region.</strong> A reader that isn't inside the dependent join being unnested doesn't receive the outer domain, and still needs the narrow node. Then the rewriter has to keep both versions, and the node is no longer shared. It can't know whether this happens until it has seen every reader.</li>
  <li><strong>References with their own column lists.</strong> In an engine where a reader of a shared domain is a leaf that refers to it and lists its columns, such as DuckDB's <code>DelimGet</code>, widening changes the column list of every reference and everything resolved against it. With fixed columns, no reference changes.</li>
</ul>
<p>Early materialisation avoids all of this: a materialised domain is a producer with a fixed schema, and the rewriter only adds a cross product next to each reference, one reference at a time. That is why we think it is the natural choice for a bottom-up implementation, and why bottom-up leads to the cross product in practice. Top-down needs neither: each domain is complete when it is built, so it can be materialised at once and is never touched again.</p>
<p>DuckDB fits this reading. <span class="tag source">DuckDB source</span>It uses the top-down strategy and has done so since nested subqueries were added in 2019. In v1.5.6, pushing a domain into an already built domain (a delim join) throws "Nested lateral joins or lateral joins in correlated subqueries are not (yet) supported": there is no rule for it. Since v2.0 it turns each domain into a materialised CTE, but only after unnesting is complete, so nothing is ever pushed into one. Neither the code nor the commit says why it chose this order.</p>

<h2>What we think Umbra and HyPer do</h2>
<p><span class="tag source">From the papers</span>The 2015 algorithm is bottom-up and was built in HyPer. Its §3.2 recommends computing <code>D</code> once and, where possible, reading it from the hash table of the join that builds on the outer side. The 2025 paper, evaluated on Umbra only, describes the cross product of two domains with nested dependent joins in §2.3. Its figure for the second pass keeps the inner domain as <code>Π<sub>T2.b</sub>(…)</code>, the counterpart of <code>Π<sub>e.course</sub></code> here, and joins the outer domain in again above it, which is the early-materialisation shape above. The paper doesn't say why its engine keeps the inner domain's columns. It credits Sam Arch with reporting the problem. Its motivating query, <code>crash.sql</code>, has six nested dependent joins.</p>
<p><span class="tag hypothesis">Hypothesis</span>The engine materialises each domain as soon as its dependent join is unnested, so a later pass can't widen it. Several reasonable choices lead there, each our inference and none checked in Umbra or HyPer:</p>
<ul>
  <li>Computing <code>D</code> once, or reading it from a join's hash table, turns <code>D</code> from an expression into an object tied to a physical join and its input.</li>
  <li>Translating SQL recursively finishes the innermost subquery first, so bottom-up is the natural order for a translator.</li>
  <li>Plan nodes that store resolved column references make adding a column to a finished, shared node an awkward rewrite, so crossing it with <code>D</code> is the easy and correct option.</li>
  <li>If plan nodes can't be shared, the only way for several places to read one <code>D</code> during the rewrite is a reference to a materialised producer with a fixed schema. That is early materialisation. We don't know how Umbra represents its plans.</li>
</ul>
<p>Each choice is reasonable on its own, and together they give the cross product. The problem lives in the interaction between the 2015 rules and sensible implementation choices, not in the rules: the algebra proves the rewrites correct, but says nothing about whether they stay cheap. It surfaced with SQL generated from user-defined functions, nested deeper than hand-written benchmark queries usually go.</p>
<p>Only the paper's author or Umbra's code can confirm or refute the hypothesis.</p>

<h2>Sources</h2>
<ul>
  <li>T. Neumann and A. Kemper, <em>Unnesting Arbitrary Queries</em>, BTW 2015: the bottom-up algorithm, the push-down rules, and computing <code>D</code> once (§3.2).</li>
  <li>T. Neumann, <em>A Formalization of Top-Down Unnesting</em>, 2024: a domain may be a superset (Theorem 4.1), substitution (Lemma 4.2), nested dependent joins (Lemma 4.18), and the top-down algorithm as push-down rules (§5).</li>
  <li>T. Neumann, <em>Improving Unnesting of Complex Queries</em>, BTW 2025: the cross product (§2.3), the top-down algorithm and equivalence classes (§3), evaluation on Umbra (§5).</li>
  <li>DuckDB's source, read on 21 December 2026 at commit <code>7a68f04</code> and the tags v2.0.1 and v1.5.6: <code>flatten_dependent_join.cpp</code>, <code>delim_join_cte_rewriter.cpp</code> and <code>plan_subquery.cpp</code>.</li>
  <li>cod at commit <code>fe58568</code>: <code>decorrelate_with</code> with <code>Order::BottomUp</code> or <code>Order::TopDown</code> and <code>Materialise::Afterwards</code> or <code>Materialise::Immediately</code>. The example data is generated by a small program next to the diagrams. The stage 1 plans were checked against cod: each gives the query's rows, and decorrelating it gives the same final plan as decorrelating the base query.</li>
</ul>

<header style="display:flex;flex-direction:column;gap:0.6rem">
  <h1>Magic decorrelation, Apply and the domain D</h1>
  <p class="lede">Neumann and Kemper's 2015 unnesting algorithm rests on two ideas. It computes the subquery once for every distinct value it reads from the outer query, rather than once for every outer row. It then moves the correlation down through the subquery, one operator at a time, until nothing depends on the outer query any more. Both ideas are older. IBM's magic decorrelation (1996) has the first, and Microsoft's Apply operator (2001) has the second. This page shows what each of them does, and why Microsoft's group, which knew IBM's approach, didn't adopt the first idea.</p>
  <p class="meta">The plans, results and row counts on this page come from <code>cod</code>, our teaching model of the algebra, and the diagrams from its <code>diagram</code> crate, both at commit <code>e34381f</code>. Claims about the papers cite the section they come from. Where the page interprets rather than reports, it says so.</p>
</header>

## The query

The examples use the exam table of the book *Relational algebra for Rust developers*, with one row per exam taken.
Grades run from 1, the best, to 5, a fail.

| sid  | course | grade |
|------|--------|-------|
| 1    | DB     | 2     |
| 1    | DB     | 2     |
| 1    | OS     | 4     |
| 2    | DB     | 1     |
| 2    | AI     | 5     |
| NULL | AI     | 3     |

Student 1 is Ann, and student 2 is Bob.
Ann took DB twice and got a 2 both times, so the table has two identical rows.
The section on Apply shows why that pair of rows matters.
The AI exam with grade 3 has no student id.

This query finds the exams with the worst grade of their course:

```sql
select e.* from exams e
where e.grade = (select max(e2.grade) from exams e2 where e2.course = e.course)
```

It returns four rows: both of Ann's DB exams, because no one did worse in DB than her 2; Ann's OS exam, the only OS exam; and Bob's AI exam, with a 5 against the 3 of the exam without a student.

The subquery is *correlated*: it reads `e.course`, a column of the outer query.
A database that runs the query as written evaluates the subquery again for each row of `exams e`.
That is six evaluations.
Three of them are for DB, with the same answer each time.

## The dependent join

The relational algebra writes a correlated subquery with a *dependent join*, $\bowtie^{\mathrm{dep}}$.
Its right side is evaluated once for each row of its left side.
The right side may read that row's attributes.
The query becomes:

<div class="law"><span class="lf">$\sigma_{\mathrm{e.grade} = m}(\mathrm{exams}\ e \bowtie^{\mathrm{dep}} \Gamma_{\emptyset; m:\mathrm{max}(\mathrm{e2.grade})}(\sigma_{\mathrm{e2.course} = \mathrm{e.course}}(\mathrm{exams}\ e2)))$</span></div>

The other operators are those of ordinary query plans.
$\sigma_p$ is a selection: it keeps the rows for which $p$ holds.
$\Gamma_{\emptyset; m:\mathrm{max}(\mathrm{e2.grade})}$ is an aggregation without grouping attributes, like SQL's `max` without `GROUP BY`.
It always returns one row, with the maximum in an attribute $m$.
The diagram draws the same expression as a tree, with the inputs of each operator below it.

<figure>
  <div class="diagram">{{#include diagrams/worst-grade.svg}}</div>
  <figcaption><b>The query as a dependent join.</b> The right side reads <code>e.course</code>, which only the left side provides.</figcaption>
</figure>

Unnesting is the rewrite that removes the dependent joins from such an expression.
What's left is ordinary joins and aggregations, which a query engine can run on whole tables at once and reorder freely.
The book's chapter [Correlated subqueries](../../subqueries.html) introduces the dependent join in more detail.

## The domain D

The subquery reads one attribute of the outer row, `e.course`, and nothing else.
Two outer rows with the same course therefore get the same result.
Neumann and Kemper call the distinct values of the attributes a subquery reads its *domain* $D$ (2015, §3.2).
For this query, that is the set of courses:

<div class="law"><span class="lf">$D \coloneqq \Pi^{\mathrm{set}}_{\mathrm{e.course}}(\mathrm{exams}\ e)$</span></div>

$\Pi^{\mathrm{set}}$ is a projection that removes duplicates, like `SELECT DISTINCT`.
$D$ has three rows, DB, OS and AI, where `exams` has six.

The dependent join can then evaluate its right side once for every value in $D$.
It joins each outer row to the result for its own value:

<div class="law"><span class="lname">introduce the domain</span><span class="lf">$L \bowtie^{\mathrm{dep}} R \equiv L \bowtie_{\mathrm{natural}\ D} (D \bowtie^{\mathrm{dep}} R)$</span></div>

$\equiv$ says that both sides return the same rows for every content of the tables.
$\mathrm{natural}\ D$ is a join predicate that holds when both rows have the same values for the attributes of $D$, where NULL counts as equal to NULL.
Both inputs have those attributes: $L$ because $D$ comes from it, and $D \bowtie^{\mathrm{dep}} R$ because it keeps the attributes of $D$.

<figure>
  <div class="diagram">{{#include diagrams/with-domain.svg}}</div>
  <figcaption><b>The query after introducing the domain.</b> The dependent join on the right now runs three times, once per course. The join above it gives every exam the worst grade of its own course.</figcaption>
</figure>

Follow Ann's OS exam.
$D \bowtie^{\mathrm{dep}} R$ computes the worst OS grade once.
Its result has the row (OS, 4).
The join on $\mathrm{natural}\ D$ pairs Ann's OS exam with that row and no other, so the exam gets $m = 4$, as before.
The selection keeps it, because its own grade is 4.

The expression still has a dependent join, but its left side is now only $D$, which is small and has no duplicates.
Neumann and Kemper remove it with laws that move $D \bowtie^{\mathrm{dep}}$ down through the subquery, one operator at a time (2015, §3.2).
For this query, two laws are enough.
The first moves it below the aggregation:

<div class="law"><span class="lname">aggregate below D</span><span class="lf">$D \bowtie^{\mathrm{dep}} \Gamma_{\emptyset; a:f}(T) \equiv \Pi_{A(D) \cup \{a\}}(\chi_{a : \mathrm{coalesce}(a', f(\emptyset))}(D \leftouterjoin_{\mathrm{natural}\ D} \Gamma_{A(D); a':f}(D \bowtie^{\mathrm{dep}} T)))$</span></div>

The aggregation now groups by the attributes of $D$, written $A(D)$, so that it computes one maximum per course instead of one per evaluation.
A grouped aggregation returns no row for a course without exams, where the original returned one row with the maximum of nothing.
The left outer join $\leftouterjoin$ brings that row back: it keeps every value of $D$, with NULL where the aggregation has no row.
The map $\chi$ then replaces that NULL by the value that $f$ gives for an empty input, which is NULL for `max` and 0 for `count(*)`.
$a'$ is a temporary name for the aggregate's result, and the projection $\Pi$ at the top keeps only the attributes of $D$ and $a$.
This step is the fix for the "count bug" of early unnesting rules.

The second law applies where $D \bowtie^{\mathrm{dep}}$ reaches the scan of `exams e2`, which reads nothing from $D$.
There it becomes a cross product $D \times \mathrm{exams}\ e2$.
The selection above it turns that into a join on the course.

<figure>
  <div class="diagram">{{#include diagrams/with-domain-unnested.svg}}</div>
  <figcaption><b>The query unnested with the domain.</b> D appears twice, once in the left outer join and once below the aggregation. Both places read the same node, which the diagram draws once and refers to the second time.</figcaption>
</figure>

The group by in the "aggregate below D" law relies on $D$ having no duplicates.
Each value of $D$ forms one group, so every course gets one maximum.
The join above then gives each exam one row.
Neumann and Kemper's version of the law for a grouped aggregation says so in a sentence of its own: "this makes use of the fact that D is a set" (2015, §3.2).
The section on Apply below shows what goes wrong with the same kind of law when its left side isn't a set.

The book's chapter [The domain D](../../general-unnesting.html) builds up these laws step by step, with the reasons they hold.

## Magic sets

*Magic sets* compute a set of distinct values first, and use it to restrict another computation.
The idea comes from logic programming: Seshadri, Pirahesh and Leung cite Beeri and Ramakrishnan's *On the Power of Magic* (1991).
IBM brought it to SQL in the Starburst research system.
Mumick and Pirahesh (1994) describe that implementation.
Seshadri, Hellerstein and others (1996) recast it as an operator, a semijoin, that a cost-based optimizer can choose.

Magic sets in this sense restrict a join, not a correlated subquery.
For a join between a table and a view, the optimizer computes the distinct join values of the table first and computes the view only for those values.
Seshadri, Pirahesh and Leung put the difference in one sentence: "magic rewriting propagates join bindings, magic decorrelation propagates correlation bindings" (1996, §7).

Neumann and Kemper compare HyPer's domain to the magic sets paper of Seshadri, Hellerstein and others (2015, §6).
Neumann cites the same paper for "semi joins with the domain of the outer bindings" (2025, §6).
That paper mentions correlation once, to point to another paper for it: magic decorrelation, by Seshadri, Pirahesh and Leung.
Neumann and Kemper list magic decorrelation among the related work as well, in one sentence (2015, §6).

## Magic decorrelation

Seshadri, Pirahesh and Leung (1996) apply the magic idea to correlated subqueries.
They call it *magic decorrelation*.
Their §2.1 explains it with a SQL example in views.
For the worst-grade query, it looks like this:

```sql
-- Everything the outer query computes before the subquery.
create view supp as select * from exams e;
-- The distinct values the subquery reads.
create view magic as select distinct course from supp;
-- The subquery, once for each value.
create view decorr(course, m) as
  select mg.course, max(e2.grade) from magic mg, exams e2
  where e2.course = mg.course group by mg.course;
-- Every value keeps a row, as the subquery did.
create view bugremoval(course, m) as
  select mg.course, d.m from magic mg left join decorr d on mg.course = d.course;
select s.* from supp s, bugremoval b
where s.course = b.course and s.grade = b.m;
```

Every view has a counterpart in the plan that the section on the domain arrived at:

| Magic decorrelation (1996) | Unnesting with the domain |
|---|---|
| supplementary table `supp` | the left input $L$, here `exams e` |
| magic table `magic` | the domain $D$ |
| decoupled subquery `decorr` | $\Gamma_{A(D); a':f}(D \bowtie^{\mathrm{dep}} T)$, computed for each value of $D$ |
| `bugremoval`, a left outer join with COALESCE for a count | the left outer join with $D$ and the map $\chi$ |
| the final join on `course` | the join on $\mathrm{natural}\ D$ |

In the paper's own example, the outer query filters departments by budget, so the supplementary table is more than a scan.
In general it is everything the outer query computes before the subquery, such as a join of several tables.

The paper doesn't work on the algebra.
It rewrites Starburst's Query Graph Model, where every SELECT block, aggregation or union is a box.
"The magic decorrelation rewrite rule is applied to the QGM in a top-down fashion, transforming one box at a time" (§4).
A parent box hands the magic table to the child box that reads it, which the paper calls the FEED stage.
The child then absorbs it, which the paper calls the ABSORB stage (§4.2, §4.3).
A SELECT block absorbs the magic table by adding it to its FROM clause.
An aggregation absorbs it by adding the correlation column to its GROUP BY.
Where a count needs it, the join above the aggregation becomes a left outer join.
These two steps do what the "aggregate below D" law and the join laws do in Neumann and Kemper's version.

Three details set magic decorrelation apart from the later algorithm.

- Magic decorrelation leaves some correlations in place. For subqueries under EXISTS, IN, ANY and ALL, the rewrite adds boxes that "perform repeated correlated selections on the result of the decorrelated subquery" (§4.4). The paper calls the choice whether to decorrelate a knob: a system may leave such a subquery correlated, or leave an aggregation correlated when it has no left outer join (§4.4). The paper's conclusion claims that the algorithm "correctly handles arbitrarily structured SQL queries" (§8). Neumann's remark that the IBM technique "does not provide a mechanism to fully eliminate dependent joins" (2025, §6) fits these quantified subqueries. We read both statements as true: every query can be decorrelated as far as the knobs allow, but not every correlation disappears.
- Starburst computes the supplementary table more than once. The supplementary table is read by the outer query and by the magic table, so it is a shared part of the plan. "The version of Starburst on which the experiments were run always recomputes common sub-expressions" (§5.1). On the paper's first TPC-D query, that made magic decorrelation slower than Dayal's method, and the authors add that it "would be comparable to Dayal's method if the system materialized the common sub-expression instead" (§5.3).
- Magic decorrelation isn't cost-based. The paper calls it "a heuristic optimization that is not based on statistical cost estimates", which depends on the join order the optimizer chose without it (§7).

## The Apply operator

Galindo-Legaria and Joshi (2001) describe how Microsoft SQL Server removes correlated subqueries.
Their main tool is the *Apply* operator, which "takes a relational input R and a parameterized expression E(r); it evaluates expression E for each row r ∈ R, and collects the results" (§1.3).
That is the dependent join under another name.
Apply comes in variants for the joins that subqueries need.
One of them is a dependent left outer join, $\leftouterjoin^{\mathrm{dep}}$, which keeps every left row, with NULLs where the right side returns nothing for it.

Removing Apply works like pushing the domain down.
The process "consists of pushing down Apply in the operator tree, towards the leaves, until the right child of Apply is no longer parameterized off the left child" (§2.3).
The paper's Figure 4 lists the laws.
Two of them unnest the worst-grade query, here written in the notation of this page with the paper's numbers:

<div class="law"><span class="lname">(9) aggregate below Apply</span><span class="lf">$R \bowtie^{\mathrm{dep}} \Gamma_{\emptyset; a:f}(E) \equiv \Gamma_{A(R); a:f}(R \leftouterjoin^{\mathrm{dep}} E)$</span><span class="cond">if $R$ has a key</span></div>

<div class="law"><span class="lname">(2) selection below Apply</span><span class="lf">$R \leftouterjoin^{\mathrm{dep}} \sigma_{p}(E) \equiv R \leftouterjoin_{p} E$</span><span class="cond">if $E$ reads nothing from $R$</span></div>

The paper writes (9) with an aggregate $F'$ that differs from $F$ for `count(*)`, which has to count a column of $E$ instead.
For `max`, $F'$ is $F$.

Law (9) groups by every attribute of the outer input $R$, so that each outer row forms one group.
The left outer join keeps an outer row without matches.
That row's aggregate is then the value for an empty input.
Law (2) then turns the dependent left outer join into an ordinary one, because the selection's predicate is the only part of $E$ that reads $R$.
For the worst-grade query, the result is the plan below.
Galindo-Legaria and Joshi note that this is exactly the strategy Dayal proposed in 1987 (§1.2).

<figure>
  <div class="diagram">{{#include diagrams/with-apply.svg}}</div>
  <figcaption><b>The query unnested with Apply's laws (9) and (2).</b> Every exam is paired with every exam of its course, then grouped by all attributes of <code>exams e</code>.</figcaption>
</figure>

The plan is plausible.
It removes the dependent join with one outer join and one aggregation, without a domain.
On the example table it is incorrect, though: it returns Ann's DB exam once instead of twice.
The group by puts Ann's two identical DB rows into one group, because they agree on every attribute.
Three rows come out where the query returns four.

Law (9) has a condition for this reason: "Identities 7 through 9 require that R contain a key" (§2.3).
`exams` has no key, as Ann's two DB rows show.
The paper notes elsewhere that a key "can always be manufactured during execution" (§3.1), for example by numbering the rows.
`cod` has no operator for that, so the page doesn't show the corrected plan.

The domain version of the law needs no key, because $D$ is a set by construction.
Both versions group by the attributes of their left input.
Both need a left input without duplicates.
The difference is that $R$ has to be given a key, while $D$ has one from the start.

The two plans also differ in how much they compute.
Dayal's outer join pairs every exam with every exam of the same course: 14 rows, nine of them for the three DB exams.
The join of $D$ with `exams e2` pairs every course once with each of its exams: 6 rows.
The numbers are for this table only, but the difference grows with the number of exams per course.
Seshadri, Pirahesh and Leung make the same point about Dayal's method: "whenever the correlated column (in this case, Dept.building) is not a key, there may be repeated computation" (1996, §2).

## A subquery with a union

The laws for a union show the second difference between Apply and the domain.
This subquery returns the exams of the same course as the outer exam, followed by the exams of the same student:

```sql
select * from exams e2 where e2.course = e.course
union all
select * from exams e2 where e2.sid = e.sid
```

A query might use it inside an aggregation, for example to compare an exam with all the exams of its course and of its student.
The two branches read different attributes of the outer row, `e.course` and `e.sid`.
As a dependent join, with $\cup$ for `UNION ALL`:

<figure>
  <div class="diagram">{{#include diagrams/pairs.svg}}</div>
  <figcaption><b>A dependent join over a union.</b> The left branch reads <code>e.course</code>, the right branch <code>e.sid</code>.</figcaption>
</figure>

On the example table, the expression returns 27 rows.
Apply's law for a union moves the dependent join into both branches (Galindo-Legaria and Joshi, 2001, Figure 4):

<div class="law"><span class="lname">(5) union below Apply</span><span class="lf">$R \bowtie^{\mathrm{dep}} (E_{1} \cup E_{2}) \equiv (R \bowtie^{\mathrm{dep}} E_{1}) \cup (R \bowtie^{\mathrm{dep}} E_{2})$</span></div>

Law (2) then removes the dependent join from each branch.
The result returns the same 27 rows:

<figure>
  <div class="diagram">{{#include diagrams/pairs-with-apply.svg}}</div>
  <figcaption><b>The union unnested with Apply's laws (5) and (2).</b> The outer input <code>exams e</code> appears in both branches.</figcaption>
</figure>

Here the outer input is a single scan, so reading it twice costs little.
In a real query it is everything the outer query computes before the subquery, like the supplementary table of magic decorrelation.
Each copy computes it again, unless the engine computes it once and lets both places read the result.
A union inside a union copies it again.
Elhemali and others observe that the expression "can be increased exponentially as a result of Apply removal, in particular when dealing with parameterized union and difference" (2007, §4.1).

Galindo-Legaria and Joshi sort subqueries into three classes for this reason (2001, §2.5).
Class 1 can be unnested without copying anything.
Class 2 needs copies, like the union above.
Class 3 can't be unnested at all, for example a scalar subquery that has to raise an error when it returns more than one row.
About class 2 they write: "Achieving optimality and syntax-independence in this class requires an understanding of the plan space and mechanisms to generate plans of interest, for queries with common subexpressions, which we believe requires additional research."
SQL Server therefore doesn't unnest class 2 subqueries when it normalises a query.
Its cost-based optimizer considers unnesting them for "a number of important special cases" (Elhemali and others, 2007, §4.1).

Neumann and Kemper's law for a union has the same shape, with $D$ in place of $R$ (2015, §3.2):

<div class="law"><span class="lname">union below D</span><span class="lf">$D \bowtie^{\mathrm{dep}} (T_{1} \cup T_{2}) \equiv (D \bowtie^{\mathrm{dep}} T_{1}) \cup (D \bowtie^{\mathrm{dep}} T_{2})$</span></div>

The plan that `cod` builds with it returns the same 27 rows:

<figure>
  <div class="diagram">{{#include diagrams/pairs-with-domain.svg}}</div>
  <figcaption><b>The union unnested with the domain.</b> D holds the distinct pairs of course and student id. Both branches read the same D node.</figcaption>
</figure>

The copies are now copies of $D$, not of the outer input.
Here $D$ is $\Pi^{\mathrm{set}}_{\mathrm{e.course}, \mathrm{e.sid}}(\mathrm{exams}\ e)$, which has five rows, because Ann's two DB exams give one pair.
$D$ is never larger than the outer input it comes from (Neumann and Kemper, 2015, §3.2).
$D$ is still computed from the outer input, so the outer input is read twice: once for $D$ and once by the join at the top.
An engine still needs to compute a result once and share it, but the result it shares is $D$, the same node in every branch.

## Microsoft's view of magic decorrelation

Elhemali, Galindo-Legaria, Grabs and Joshi (2007) restate magic decorrelation with Apply (§5.1).
In the notation of this page, their restatement is the "introduce the domain" law:

<div class="law"><span class="lf">$R \bowtie^{\mathrm{dep}} E \equiv R \bowtie_{\mathrm{natural}\ D} (D \bowtie^{\mathrm{dep}} E)$</span><span class="cond">with $D \coloneqq \Pi^{\mathrm{set}}_{F(E) \cap A(R)}(R)$</span></div>

$F(E) \cap A(R)$ are the attributes of $R$ that $E$ reads.
The paper calls $D$ the "magic set" and $D \bowtie^{\mathrm{dep}} E$ the "decoupled query".
It then rejects the law as a way to remove dependent joins:

> "The intent of [8] is that DS has a decorrelated form, which when plugged above yields a fully decorrelated expression. However, this does not really address decorrelation, in the sense we use in this paper. Removing Apply in the original expression is the same algebraic problem as removing it in the computation of DS."

Here [8] is the magic decorrelation paper.
DS is $D \bowtie^{\mathrm{dep}} E$.

Within Microsoft's approach, the objection is correct.
Whether the laws can remove an Apply depends on the operators in $E$, not on what the left input contains.
The union law applies to $D$ as it applies to $R$.
The aggregate law applies to $R$ once $R$ has a key.
The paper's own view is that Apply adds no expressive power: "any expression containing standard operators plus Apply can be rewritten in terms of standard operators only" (Galindo-Legaria and Joshi, 2001, §1.3).
Replacing $R$ by $D$ therefore makes no subquery removable that wasn't removable before.

The law also adds what SQL Server tries to avoid.
$R$ appears twice on the right-hand side: as the left input of the join, and inside $D$.
For the worst-grade query, Apply's laws need no copy at all, as the plan with one outer join showed.
With magic decorrelation, the same query gets a shared subexpression.
Shared subexpressions are the reason SQL Server keeps class 2 subqueries out of normalisation.
In the paper's §5.2, magic decorrelation becomes one cost-based alternative for queries with a join and a group by.
It wins only under three conditions, "which is not a very common scenario, in practice".
Like Apply removal over a union, "magic set reduction requires the duplication of subexpressions, which introduces additional complications during optimization".

## Apply's laws with D in place of R

The rest of this section is our reading.
Neither Microsoft's papers nor Neumann's frame the difference this way.

Neumann and Kemper's algorithm introduces the domain as magic decorrelation does.
It then pushes $D$ down with laws like Apply's, where Apply's laws push $R$.
That changes two things.

The first is the key.
Apply's laws (7) to (9), for products and aggregations, need a key on $R$, which a plan may have to manufacture.
$D$ is a set, so the same laws hold for it without a condition, as the "aggregate below D" law showed.

The second is the copies.
For a class 2 subquery, Apply's laws copy $R$, which is the outer query up to the subquery.
The domain laws copy $D$, which is one node with at most as many rows as $R$.
Every copy of $D$ is the same node, so an engine that lets several places read one computed result computes $D$ once.
With that, a class 2 subquery unnests the same way as a class 1 subquery.
The copying problem that Galindo-Legaria and Joshi left open becomes a question of computing $D$ once.
Neumann and Kemper quote that open question.
They write: "We are confident that our paper closes this cited 'research gap'" (2015, §6).

Both points depend on sharing.
Without it, the copies of $D$ recompute the outer input, which is what Starburst did with its supplementary table.
Neumann (2025, §4.3) discusses unnesting when the plan "is not actually a tree, but a DAG", that is, when operators are shared, which suggests that Umbra shares them.
Microsoft's optimizer descends from Cascades (Galindo-Legaria and Joshi, 2001, §1.3).
The papers name common subexpression detection as the missing piece (2001, §2.5; 2007, §4.1).
We haven't checked how that optimizer represents shared subexpressions.

The [unnesting-order explainer](../unnesting-order/unnesting-order.html) shows what sharing a domain means when subqueries nest two levels deep.

## Other work

A few more papers from the same period touch the same problem.

- Kim (1982) gave the first rewrite rules for nested queries. As Neumann notes, they "contained the count bug, which led to wrong results for empty inputs" (2025, §6). Ganski and Wong (1987) projected the distinct correlation values into a temporary table and joined it with an outer join. Seshadri, Pirahesh and Leung call that method "a special case of the magic decorrelation algorithm" (1996, §2). Dayal (1987) introduced the outer-join-then-aggregate plan that Apply's law (9) produces (Galindo-Legaria and Joshi, 2001, §1.1).
- At Tandem, Celis and Zeller wrote *Subquery Elimination: A Complete Unnesting Algorithm for an Extended Relational Algebra* (1997). The conference paper is listed with a single page, and we haven't read it. A patent on the same work (US 5,724,570) describes seven transformation rules that it says generalise "to all types of nested subqueries in SQL". The rules express a subquery with a "nested join", which allows "one subtree of the JOIN to reference values of the other subtree", like a dependent join. Two special aggregates finish the job. `any_true` returns true, false or NULL, like SQL's three-valued `IN`. `once` returns its input's value when the input has exactly one row, NULL when it has none, and raises an error when it has more. These look like early forms of HyPer's mark join, which marks each left row with true, false or NULL, and its single join, which fails when a left row has two matches. The patent's text is hard to follow in the copy we have, and we couldn't check how its rules then remove the nested join.
- Zuzarte and others (2003) describe WinMagic, which removes some aggregate subqueries in DB2 with window aggregates. It targets subqueries that read a table the outer query also reads, so that the table isn't read a second time.

## Open questions

- Which engines besides HyPer, Umbra and DuckDB push a domain down? Neumann (2025, §1) mentions "several other systems" with prototypes. The papers on this page don't say, so this needs the engines' source code.
- The IBM research report behind magic decorrelation (Seshadri, Pirahesh and Leung, 1994, RJ 9846) has the details the conference paper leaves out, such as common subexpressions and quantified subqueries. We haven't read it.

## Sources

- T. Neumann and A. Kemper, *Unnesting Arbitrary Queries*, BTW 2015: the domain and the push-down laws (§3.2), the comparison with magic sets and Apply (§6).
- T. Neumann, *Improving Unnesting of Complex Queries*, BTW 2025: shared operators (§4.3), related work (§6).
- P. Seshadri, H. Pirahesh and T. Y. C. Leung, *Complex Query Decorrelation*, ICDE 1996: magic decorrelation, its views (§2.1), FEED and ABSORB (§4), its limits (§4.4, §7) and measurements (§5).
- P. Seshadri, J. M. Hellerstein, H. Pirahesh and others, *Cost-Based Optimization for Magic: Algebra and Implementation*, SIGMOD 1996: magic sets as a semijoin in a cost-based optimizer.
- I. S. Mumick and H. Pirahesh, *Implementation of Magic-sets in a Relational Database System*, SIGMOD 1994: magic sets in Starburst.
- C. A. Galindo-Legaria and M. M. Joshi, *Orthogonal Optimization of Subqueries and Aggregation*, SIGMOD 2001: Apply (§1.3), its laws (§2.3, Figure 4), the three classes (§2.5).
- M. Elhemali, C. A. Galindo-Legaria, T. Grabs and M. M. Joshi, *Execution Strategies for SQL Subqueries*, SIGMOD 2007: the categories of Apply removal (§4.1), magic decorrelation restated with Apply (§5.1, §5.2).
- C. Zuzarte, H. Pirahesh, W. Ma and others, *WinMagic: Subquery Elimination Using Window Aggregation*, SIGMOD 2003.
- P. Celis and H. Zeller, *Method and apparatus for a complete SQL subquery elimination process*, US patent 5,724,570, 1998.
- `cod` at commit `e34381f`: `decorrelate` for the plans with the domain. The plans with Apply are built by hand from Galindo-Legaria and Joshi's laws. A small program next to the diagrams builds every plan.
  Its tests check the results and row counts quoted on this page.

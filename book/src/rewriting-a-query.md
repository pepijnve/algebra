# Rewriting a query

[Chapter 2](integers-and-iterators.md) simplified an integer expression with a ladder of small rewrites, each justified by a law.
[Chapter 6](projection.md) did the same for a nested query over one table.
The iterator laws of [chapter 2](integers-and-iterators.md) stop at code that combines two collections.
This chapter rewrites a query that combines two tables, with only the operators and laws of [chapters 5](selection.md) to [8](joins.md) and two laws that follow from them.
A test checks every line of the ladder.

## The query

The query finds the names of CS students who passed some exam, with a grade of 5 or more.
Its SQL lists both tables in `FROM` and puts every condition in `WHERE`:

```sql
SELECT s.name
FROM students s, exams e
WHERE s.id = e.sid
  AND s.major = 'CS'
  AND e.grade >= 5
```

Read literally, the SQL becomes the expression below.
Two tables in `FROM` are a cross product $\times$, which [chapter 8](joins.md) defined as a join with the predicate true.
The `WHERE` clause is one selection on top of it, and the `SELECT` list is a projection:

<div class="f">$\Pi_{\mathrm{s.name}}(\sigma_{\mathrm{s.id} = \mathrm{e.sid} \land \mathrm{s.major} = \str{CS} \land \mathrm{e.grade} \geq 5}(\mathrm{students} \times \mathrm{exams}))$</div>

As a tree, which "[Reading nested formulas and trees](notation.md#reading-nested-formulas-and-trees)" in chapter 3 showed how to read:

{{#include diagrams/rewrite-start.svg}}

Read from the bottom up, the expression pairs every student with every exam, $4 \cdot 6 = 24$ pairs.
Only then does it filter them.
It returns `[s.name: 'Ann']` twice.
Ann is the only CS student who passed an exam, and she passed two: her second DB attempt and her OS exam.

## Two more laws

The ladder below needs two laws that [chapter 8](joins.md) didn't state.
Both follow from laws and definitions already in the book.

<div class="law"><span class="lname">filter pushdown, right side</span><span class="lf">$\sigma_{p}(L \bowtie_{q} R) \equiv L \bowtie_{q} \sigma_{p}(R)$</span><span class="cond">if $p$ reads only $A(R)$</span></div>

The filter pushdown law from [chapter 8](joins.md) moves a filter into the left side of a join.
Commutativity, also from [chapter 8](joins.md), swaps the two sides of a join.
Applying commutativity, then filter pushdown, then commutativity again moves a filter into the right side.

<div class="law"><span class="lname">filter into join</span><span class="lf">$\sigma_{p}(L \bowtie_{q} R) \equiv L \bowtie_{p \land q} R$</span></div>

By the definition of the join, a pair $l \circ r$ is in $L \bowtie_{q} R$ when $q$ holds.
The filter then keeps it when $p$ holds as well.
One join that keeps a pair when $p \land q$ holds keeps the same pairs, with the same $m_{L}(l) \cdot m_{R}(r)$ copies.
For a cross product, $q$ is true, and $p \land \mathrm{true}$ is $p$.

## Pushing the filters down

Each line below is equivalent to the line above it, by the law named under it:

<div class="ladder long">
<ol class="equiv">
<li><span class="ex">$\Pi_{\mathrm{s.name}}(\sigma_{\mathrm{s.id} = \mathrm{e.sid} \land \mathrm{s.major} = \str{CS} \land \mathrm{e.grade} \geq 5}(\mathrm{students} \times \mathrm{exams}))$</span><span class="why">start: the SQL read literally</span></li>
<li><span class="ex">$\Pi_{\mathrm{s.name}}(\sigma_{\mathrm{s.id} = \mathrm{e.sid}}(\sigma_{\mathrm{s.major} = \str{CS}}(\sigma_{\mathrm{e.grade} \geq 5}(\mathrm{students} \times \mathrm{exams}))))$</span><span class="why">filters merge (<a href="selection.html">chapter 5</a>), read from right to left</span></li>
<li><span class="ex">$\Pi_{\mathrm{s.name}}(\sigma_{\mathrm{s.id} = \mathrm{e.sid}}(\sigma_{\mathrm{s.major} = \str{CS}}(\mathrm{students} \times \sigma_{\mathrm{e.grade} \geq 5}(\mathrm{exams}))))$</span><span class="why">filter pushdown, right side: e.grade ≥ 5 reads only A(exams)</span></li>
<li><span class="ex">$\Pi_{\mathrm{s.name}}(\sigma_{\mathrm{s.id} = \mathrm{e.sid}}(\sigma_{\mathrm{s.major} = \str{CS}}(\mathrm{students}) \times \sigma_{\mathrm{e.grade} \geq 5}(\mathrm{exams})))$</span><span class="why">filter pushdown (<a href="joins.html">chapter 8</a>): s.major = 'CS' reads only A(students)</span></li>
<li><span class="ex">$\Pi_{\mathrm{s.name}}(\sigma_{\mathrm{s.major} = \str{CS}}(\mathrm{students}) \bowtie_{\mathrm{s.id} = \mathrm{e.sid}} \sigma_{\mathrm{e.grade} \geq 5}(\mathrm{exams}))$</span><span class="why">filter into join</span></li>
</ol>
</div>

Every step looks at one small part of the expression and checks one condition.
Steps 3 and 4 only ask which attributes a predicate reads, and `attrs()` answers that.

The last line does much less work than the first.
It filters each table first, which leaves two CS students, Ann and Dee, and four exams with a grade of 5 or more.
The join then looks at $2 \cdot 3 = 6$ pairs instead of 24.
Its predicate compares an attribute of the left side with one of the right side for equality, which is what a hash join needs.
`cod` always uses nested loops, but a query engine can use a hash join here.

## Pushing the projections down

The join in the last line still carries every attribute of both tables, although the query reads only `s.id`, `s.name` and `e.sid`.
A projection can move into the inputs of a join, so that each input keeps only what the join and the projection above it read:

<div class="law"><span class="lname">projection pushdown</span><span class="lf">$\Pi_{A}(L \bowtie_{p} R) \equiv \Pi_{A}(\Pi_{A_{L}}(L) \bowtie_{p} \Pi_{A_{R}}(R))$</span><span class="cond">if $A_{L}$ holds every attribute of $L$ that $A$ or $p$ reads, and $A_{R}$ every attribute of $R$ that they read</span></div>

Count copies.
$\Pi$ keeps one row for every input row, so every pair $l \circ r$ on the left has one counterpart $l.A_{L} \circ r.A_{R}$ on the right.
The predicate $p$ reads only attributes that both versions of the pair have, so it gives the same answer on both.
The outer $\Pi_{A}$ then turns both versions into the same row, because $A$ reads only attributes that both have.
Each output row is produced by the same pairs on both sides, so it has the same number of copies.

Applied to the last line, with $A_{L} = \{\mathrm{s.id}, \mathrm{s.name}\}$ and $A_{R} = \{\mathrm{e.sid}\}$, it gives one more step:

<div class="ladder long">
<ol class="equiv">
<li><span class="ex">$\Pi_{\mathrm{s.name}}(\sigma_{\mathrm{s.major} = \str{CS}}(\mathrm{students}) \bowtie_{\mathrm{s.id} = \mathrm{e.sid}} \sigma_{\mathrm{e.grade} \geq 5}(\mathrm{exams}))$</span><span class="why">the last line of the ladder above</span></li>
<li><span class="ex">$\Pi_{\mathrm{s.name}}(\Pi_{\mathrm{s.id}, \mathrm{s.name}}(\sigma_{\mathrm{s.major} = \str{CS}}(\mathrm{students})) \bowtie_{\mathrm{s.id} = \mathrm{e.sid}} \Pi_{\mathrm{e.sid}}(\sigma_{\mathrm{e.grade} \geq 5}(\mathrm{exams})))$</span><span class="why">projection pushdown: s.name, s.id and e.sid are kept</span></li>
</ol>
</div>

As a tree:

{{#include diagrams/rewrite-end.svg}}

The join now pairs rows of two attributes with rows of one.
In `cod`, where a row is a map, that saves little.
In an engine that copies rows or columns between buffers, the join can copy less data.

In Rust, the last line reads:

```rust
let on = col("s.id").eq(col("e.sid"));
let cs = col("s.major").eq(lit("CS"));
let passed = col("e.grade").ge(lit(5));
project(
    join(project(select(students(), cs), attrs(&["s.id", "s.name"])),
         project(select(exams(), passed), attrs(&["e.sid"])),
         on),
    attrs(&["s.name"]))
```

A test builds every line of both ladders as a `cod` expression and checks each against the next with `assert_equivalent`.
Both ends return `[s.name: 'Ann']` twice.

## Removing duplicates too early

The right input of the join now produces one student id per passed exam: 1 twice for Ann's DB and OS exams, 2 for Bob's DB exam, and NULL for the exam without a student id.
A plausible next step replaces $\Pi_{\mathrm{e.sid}}$ there with $\Pi^{\mathrm{set}}_{\mathrm{e.sid}}$, which keeps each id once.
The join would then have fewer right rows to pair, and the reasoning sounds right: the join only needs to know which student ids have a passed exam.

<div class="f">$\Pi_{\mathrm{s.name}}(\Pi_{\mathrm{s.id}, \mathrm{s.name}}(\sigma_{\mathrm{s.major} = \str{CS}}(\mathrm{students})) \bowtie_{\mathrm{s.id} = \mathrm{e.sid}} \Pi^{\mathrm{set}}_{\mathrm{e.sid}}(\sigma_{\mathrm{e.grade} \geq 5}(\mathrm{exams})))$</div>

Follow Ann.
On the original right input, her id appears twice, once for each of her passed exams, so the join pairs her twice.
After $\Pi^{\mathrm{set}}$, her id appears once, so the join pairs her once.
The query returns `[s.name: 'Ann']` once instead of twice.
`assert_not_equivalent` from [chapter 6](projection.md) shows the missing row, with the last line of the ladder as `lhs`:

<div class="code out">
<div class="lab">Output</div>

```text
only in lhs:
[s.name: 'Ann']
only in rhs:
```

</div>

The original query returns one row for every pair of a CS student and a passed exam, so its duplicates count.
The reasoning above describes a different query, one that keeps each student who has a passed exam once: an `IN` subquery, as in the introduction.
[Chapter 11](more-joins.md) gives that query its own operator.

## The rewrite in SQL

SQL can express the last line of the ladder, but only by giving each pushed-down filter and projection a `SELECT` block of its own:

```sql
SELECT s.name
FROM (SELECT s.id, s.name FROM students s
      WHERE s.major = 'CS') AS s
JOIN (SELECT e.sid FROM exams e
      WHERE e.grade >= 5) AS e
  ON s.id = e.sid
```

Each step of the ladder changed one operator in one place.
In SQL, the same steps move conditions and columns between blocks, and each move has to keep the shape of every block intact.
The query engine has to undo that shape before it can apply the laws, which is why engines turn SQL into an operator tree first, as the [about page](about.md) described.

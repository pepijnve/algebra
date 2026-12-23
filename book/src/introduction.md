# Introduction

A SQL query describes the answer it asks for.
It names the tables to read and the conditions the rows must meet, but doesn't say in which order to read the tables or how to find matching rows.
A query engine is free to choose those steps itself, as long as the answer stays the same.
Its optimizer applies rules that rewrite the query into a plan that should give the same answer more efficiently.
Some rules move or simplify one part of the plan, such as filtering rows before a join rather than after it, or skipping a sort when the rows already arrive in the order that `ORDER BY` asks for.
Others restructure a larger part of the query, such as turning a subquery into a join.

If you work on a query engine, you may write or review optimizer rules.
People who write SQL queries may also rewrite slow queries by hand to make them faster.
Either way, the rewritten query has to return the same rows as the original for every possible content of the tables, not only for the data at hand.
A rewrite may return the same rows as the original on the current data, but not on data its author didn't take into account, such as a NULL or a duplicate value.
If that happens, the rewritten query still raises no error: it returns incorrect rows that look like any other result.
A person reading the result, or the next step in a pipeline, gets no sign that anything went wrong.

Running the original query and the rewritten one on some example tables can show whether a rewrite is correct or incorrect for that data, but never that it's correct for every possible table.
For an optimizer rule, example tables say even less, because the rule rewrites every query that matches its pattern, on tables its author has never seen.
Showing that a rewrite is correct for every possible input requires an argument that holds whatever the tables contain, the way $2 \cdot x + 3 \cdot x = 5 \cdot x$ holds whatever integer value $x$ has.
Before we turn to such arguments, the next section shows a rewrite that returns the correct answer on some example data, but is incorrect in general.

## Rewriting an IN subquery as a join

The examples in this book use two small tables, `students` and `exams`.
Each exam row records the id of the student who took it.
[Chapter 4](relations.md) shows both tables in full.
Here are the columns this chapter needs:

<div class="tables">
<div>

| id   | name |
|------|------|
| 1    | Ann  |
| 2    | Bob  |
| 3    | Cid  |
| NULL | Dee  |

<p class="cap">The <code>students</code> table.</p>
</div>
<div>

| sid  | course |
|------|--------|
| 1    | DB     |
| 1    | DB     |
| 1    | OS     |
| 2    | DB     |
| 2    | AI     |
| NULL | AI     |

<p class="cap">The <code>exams</code> table.</p>
</div>
</div>

An `IN` subquery can find the students who took at least one exam:

```sql
SELECT s.name
FROM students s
WHERE s.id IN (SELECT e.sid FROM exams e)
```

It returns two rows: Ann and Bob.
Dee isn't in the result: comparing her NULL id with an exam's student id gives unknown rather than true.

A plausible manual rewrite eliminates the subquery by turning it into a join.
The optimizer can then choose a join algorithm and the order in which to join the tables:

```sql
SELECT s.name
FROM students s JOIN exams e ON s.id = e.sid
```

This returns five rows: Ann three times and Bob twice.
The join produces one row for every matching exam, where `IN` produced one row for every student.
Testing the rewritten query will likely catch this mistake.
A plausible fix adds `DISTINCT`, which removes the extra copies of each name:

```sql
SELECT DISTINCT s.name
FROM students s JOIN exams e ON s.id = e.sid
```

Now the result is Ann and Bob again, but the query is still not equivalent to the original `IN` query.
Suppose a second student called Ann, with id 4, has taken one exam.
The `IN` query returns Ann twice, once for each student, and Bob once.
The `DISTINCT` query returns Ann once, because `DISTINCT` removes copies by name and can't tell the two students apart.
On the tables above, the two queries return the same rows only because no two students happen to share a name.

## SELECT blocks and iterator code

The `IN` query and the `DISTINCT` query are both short and look reasonable.
On the example tables, they return the same rows.
To find the difference, you had to run both queries in your head on data the tables don't contain yet.
You also had to put three facts about SQL together: `IN` keeps each student once, the join keeps a row for every matching exam, and `DISTINCT` compares only the columns that the `SELECT` list keeps, here the names.
Each fact is familiar to someone who reads SQL.
Seeing the difference meant combining them for this particular query.

Running a SQL query in your head takes more than knowing what each clause does.
Each `SELECT` block combines several operations: joins in `FROM`, filters in `WHERE`, grouping in `GROUP BY`, a second filter in `HAVING`, and the columns to keep or compute in the `SELECT` list.
The query evaluates them in a different order than it writes them: `FROM`, `WHERE`, `GROUP BY`, `HAVING`, and only then `SELECT` and `DISTINCT`.
To follow the rows, you first reorder the query in your head.
In the rewritten query, `DISTINCT` at the start of the text removes the copies that the join in `FROM` adds, so a change to either has to be checked against the other.

The shape of a `SELECT` block is fixed.
Each clause appears at most once, always in the same position.
Queries combine by nesting one block inside another, the way the `IN` query nests its subquery.
Turning that subquery into a join meant restructuring the whole block rather than replacing one part of it.
Nested subqueries add to the reordering in your head, because they're read from the inside out.

Rust code, by contrast, states the exact order in which it runs, so a query written in Rust leaves nothing to reorder.
Does that make a rewrite easier to check?
The `IN` query becomes nested loops over the students and their exams, or a hash map from student ids to students.
Running that code in your head means tracing loops, early exits and the contents of the map.
Rewriting the loops as a hash map changes all of these at once.
[Chapter 11](more-joins.md) shows two such versions, which differ in ways that the example tables only partly reveal.

An iterator chain is another way to write the query in Rust: a `filter` over the students, whose closure uses `any` to look for a matching exam.
The chain splits the work into steps such as `filter` and `map`, which you can rewrite separately.
Whether a step can move past another depends on their closures, though: on which fields they read, and on whether they have side effects.
To check such a rewrite, you read the closures of the steps it swaps.

With experience, you learn to make rewrites like the `IN` rewrite correctly.
You think of a second Ann before the data contains one.
Describing precisely what makes such a rewrite correct, and when it may be applied, is much harder.
That takes a way of writing queries in which each operation stands on its own, in the order it's evaluated.
A rewrite could then state its condition next to the operations it changes.

## Relational algebra and its laws

Relational algebra writes a query so that each operation stands on its own, in the order it's evaluated.
It has one operator for each part of a `SELECT` block.
Every operator takes any expression as its input, so operators combine without a fixed shape.
A *law* of the algebra says that two such expressions return the same rows for every possible content of the tables.
Each law describes a pattern precisely, the way $a \cdot (b + c) = a \cdot b + a \cdot c$ does for integers.
Some laws for integers have a condition: $x \cdot a = x \cdot b$ implies $a = b$ only if $x \neq 0$.
Many laws for queries have conditions as well, which they state next to the pattern.

Using laws, a rewrite becomes a chain of small steps.
Each step applies a law, after checking the law's condition.
You check each step on its own.
If every step is correct, the whole chain is correct.

The `IN` rewrite shows what such a condition looks like.
In the algebra, `IN` is a *semi join*: it keeps each student who has at least one matching exam, once.
A join followed by `DISTINCT` is a different expression: it keeps a row for every matching exam, then removes copies among the columns that are left.
A law relates the two expressions.
Its condition is that the columns `DISTINCT` keeps identify each student, for example by keeping `s.id` next to `s.name`.
The `DISTINCT` query keeps only `s.name`, so it breaks the condition as soon as two students share a name, as the second Ann does.
We'll come back to this rewrite in [chapter 11](more-joins.md), where we show the law and apply it.

## Correlated subqueries

The subquery in the `IN` query can be run on its own: `SELECT e.sid FROM exams e` doesn't depend on the student.
The same question can also be written with a subquery that refers to the outer query:

```sql
SELECT s.name
FROM students s
WHERE EXISTS (SELECT * FROM exams e WHERE e.sid = s.id)
```

The subquery now mentions `s.id`, the id of the student that the outer query is looking at.
A subquery like that is *correlated*.
It has no result on its own, only for a given student.
You can read the query as a loop: for each student, run the subquery with that student's id, and keep the student if it returns a row.
Running the query in your head takes one more step than the `IN` query did: you can't work out the subquery's result once, but have to work it out again for every student.
The query returns Ann and Bob, like the `IN` query.

A correlated subquery can do more than check for a match.
It can also count each student's exams.
Keeping the students whose count is zero gives the students who took no exams:

```sql
SELECT s.name
FROM students s
WHERE (SELECT count(*) FROM exams e WHERE e.sid = s.id) = 0
```

It returns Cid and Dee, because no exam row has their id.
Read as a loop, the query runs the count once for every student.
A plausible rewrite counts the exams of all students in one pass, with `GROUP BY`, and joins the counts to the students:

```sql
SELECT s.name
FROM students s
  JOIN (SELECT e.sid, count(*) AS n FROM exams e GROUP BY e.sid) c
    ON s.id = c.sid
WHERE c.n = 0
```

Does it return the same students?
We'll leave that question unanswered for now.
[Chapter 14](general-unnesting.md) comes back to it.

## Unnesting correlated subqueries

The `IN` query needed only one law, because its subquery can be run on its own.
A correlated subquery can't.
Read literally, it runs once for every row of the outer query, which is slow on large tables.
Rewriting the query so that it no longer runs the subquery for every row is called *unnesting*.
Unnesting has been a practical problem for a long time.
Codd wrote in 1990 that when IBM built its database products from the System R prototype, the translation of nested queries "was found too difficult to handle in the optimizer", and that "the first three releases of DB2 perform poorly on nested queries compared with non-nested queries" [[Codd 1990, §23.3.2](bibliography.md#ref-codd1990)].
The `GROUP BY` rewrite above is an attempt at unnesting by hand.

Thomas Neumann and colleagues, the group behind the HyPer database, developed a technique that unnests any subquery.
Three papers describe it:

- *Unnesting Arbitrary Queries* [[Neumann and Kemper 2015](bibliography.md#ref-neumann2015)]
- *The Complete Story of Joins (in HyPer)* [[Neumann et al. 2017](bibliography.md#ref-neumann2017)]
- *Improving Unnesting of Complex Queries* [[Neumann 2025](bibliography.md#ref-neumann2025)]

The last chapters of this book follow that technique, built from the operators and laws of the earlier chapters.
[Chapter 14](general-unnesting.md) uses it to answer the question about the `count(*)` query.
After reading this book, we hope you'll have a good grasp of how these techniques work, and be able to read these papers and others like them on your own.
[Chapter 17](datafusion.md) shows what the ideas could look like in DataFusion.

## Chapter overview

- **[Chapter 2](integers-and-iterators.md)** shows what makes an algebra useful, using plain integers and Rust iterators.
- **[Chapter 3](notation.md)** introduces the mathematical notation the rest of the book uses.
  The notation is terse and takes some getting used to.
  You can skip the chapter and come back to it when a formula proves hard to read.
- **[Chapters 4](relations.md) to [11](more-joins.md)** introduce relations and the operators.
  [Chapter 6](projection.md) ends with a first rewrite of a query.
  [Chapter 9](rewriting-a-query.md) rewrites a query with a join, the way [chapter 2](integers-and-iterators.md) rewrites an integer expression.
  Each concept appears three ways: the SQL, how the algebra writes it, and the Rust code that implements it.
- **[Chapters 12](subqueries.md) to [16](nesting-deeper.md)** cover correlated subqueries and Neumann's unnesting.
- **[Chapter 17](datafusion.md)** maps everything back onto DataFusion's `LogicalPlan`.
- **The bibliography** lists the papers and other sources the book cites.

Before we get to relational algebra, the next chapter starts with two algebras that are probably more familiar: integer arithmetic and Rust's iterator adaptors.

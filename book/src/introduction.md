# Introduction

Rewriting queries is everyday work, both for a query engine's optimizer and for the people who write queries.
An optimizer rule replaces a plan with a faster one that should give the same answer.
A developer rewrites a slow query by hand for the same reason.
Either way, the rewritten query has to return the same rows as the original for every possible content of the tables, not only for the data at hand.

Running the original query and the rewritten one on some example tables can show whether a rewrite is correct or incorrect for that data, but never that it's correct for every possible table.
That requires an argument that holds whatever the tables contain, the way $2 \cdot x + 3 \cdot x = 5 \cdot x$ holds whatever integer value $x$ has.
The next section shows a rewrite that returns the correct answer on some example data, but is incorrect in general.

## Rewriting an IN subquery as a join

The examples in this book use two small tables, `students` and `exams`.
Each exam row records the id of the student who took it.
Chapter 4 shows both tables in full.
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

This query finds the students who took at least one exam:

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
Most readers will catch this mistake, and the routine fix is `DISTINCT`:

```sql
SELECT DISTINCT s.name
FROM students s JOIN exams e ON s.id = e.sid
```

Now the result is Ann and Bob again, but the query is still not equivalent to the `IN` query.
Suppose a second student called Ann, with id 4, has taken one exam.
The `IN` query returns Ann twice, once for each student, and Bob once.
The `DISTINCT` query returns Ann once, because `DISTINCT` removes copies by name and can't tell the two students apart.
On the tables above, the two queries return the same rows only because no two students share a name.

## SELECT blocks and iterator code

The `IN` query and the `DISTINCT` query are both short and look reasonable.
On the example tables, they return the same rows.
To find the difference, you had to think of data the tables don't contain.
You also had to know three things that the text of the queries doesn't show: `IN` keeps each student once, the join keeps a row for every matching exam, and `DISTINCT` compares names rather than students.

The way a `SELECT` block is written is part of the reason.
`DISTINCT` comes first in the text of the query, but it's applied last.
The join in `FROM` pairs each student with each of their exams.
The `SELECT` list then keeps only `s.name`.
Only after that does `DISTINCT` remove copies.
By then the student ids are gone, so `DISTINCT` can only compare names.
In general, a `SELECT` block is written `SELECT`, `FROM`, `WHERE`, but evaluated `FROM`, `WHERE`, `GROUP BY`, `HAVING`, `SELECT`.
To check a change, you first reorder the query in your head.

Each `SELECT` block mixes several operations: joins in `FROM`, filters in `WHERE`, grouping in `GROUP BY`, a second filter in `HAVING`, and the columns to keep or compute in the `SELECT` list.
Because they share one block, a change to one of them has to be reasoned about together with the others.
In the `DISTINCT` query, the join in `FROM` multiplies the rows.
`DISTINCT` in the `SELECT` list has to remove the extra copies again, but it sees only the columns that the list keeps.

The shape of a `SELECT` block is fixed.
It's the template that the [about page](about.md) mentions: each clause appears at most once, in a set order.
Queries combine by nesting one block inside another, the way the `IN` query nests its subquery.
Turning that subquery into a join meant restructuring the whole block rather than replacing one part of it.
Common table expressions (CTEs) and `LATERAL` make this kind of composition easier to write.
They don't make a rewrite easier to check, because the rewrite still has to be checked against the whole query.
Nested subqueries add to the reordering in your head, because they're read from the inside out.

With experience, you start to recognise patterns in SQL rewrites, such as turning an `IN` subquery into a join.
Describing such a pattern precisely is much harder.
In the `IN` rewrite, the pattern is spread over the nested block of the original query and the `FROM` clause and `SELECT` list of the rewritten one.
The condition that makes it correct, that the columns `DISTINCT` keeps identify each student, appears nowhere in the text of the query.

Writing the query as Rust code instead removes the template, but not the problem.
The `IN` query becomes nested loops or a hash map.
Chapter 2 shows that no short list of laws covers code like that.
The steps of an iterator chain do have laws, but each step is a closure.
Rust code can't look inside a closure without resorting to macros, so a rewrite can't tell which fields a condition reads.
A closure can also have side effects, which makes even swapping two `filter` calls depend on what the closures do.

## Laws and their conditions

Relational algebra has one operator for each part of a `SELECT` block.
Every operator takes any expression as its input, so operators combine without a fixed shape.
A *law* of the algebra says that two such expressions return the same rows for every possible content of the tables.
Each law describes a pattern precisely, the way $2 \cdot x + 3 \cdot x = 5 \cdot x$ does for numbers.
Many laws for queries also have a condition, which they state next to the pattern.

A rewrite in the algebra is a chain of small steps.
Each step applies a law, after checking the law's condition.
You check each step on its own.
If every step is correct, the whole chain is correct.

The `IN` rewrite shows what such a condition looks like.
In the algebra, `IN` is a *semi join*: it keeps each student who has at least one matching exam, once.
A join followed by `DISTINCT` is a different expression: it keeps a row for every matching exam, then removes copies among the columns that are left.
A law relates the two expressions.
Its condition is that the columns `DISTINCT` keeps identify each student, for example by keeping `s.id` next to `s.name`.
The `DISTINCT` query keeps only `s.name`, so it breaks the condition as soon as two students share a name, as the second Ann does.
We'll come back to this rewrite in chapter 11, where we show the law and apply it.

<!-- REVIEW: Forward reference: chapter 11 doesn't state this law or solve the puzzle yet. Step 3 of the refocus plan adds it. -->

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
The query returns Ann and Bob, like the `IN` query.

A correlated subquery can do more than check for a match.
This query finds the students who took no exams:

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
Chapter 14 comes back to it.

<!-- REVIEW: Forward reference: chapter 14 explains the count bug for its own rewrite, not for this GROUP BY query. Step 4 of the refocus plan makes it the tempting mistake and answers this question there. -->

## Neumann's unnesting papers

The `IN` query needed only one law, because its subquery can be run on its own.
A correlated subquery can't.
Read literally, it runs once for every row of the outer query, which is slow on large tables.
Rewriting such a subquery into ordinary joins is called *unnesting*.
The `GROUP BY` rewrite above is an attempt at unnesting by hand.

Thomas Neumann and colleagues, the group behind the HyPer database, developed a technique that unnests any subquery.
Three papers describe it:

- *Unnesting Arbitrary Queries* [[Neumann and Kemper 2015](bibliography.md#ref-neumann2015)]
- *The Complete Story of Joins (in HyPer)* [[Neumann et al. 2017](bibliography.md#ref-neumann2017)]
- *Improving Unnesting of Complex Queries* [[Neumann 2025](bibliography.md#ref-neumann2025)]

The last chapters of this book follow that technique, built from the laws of the earlier chapters.
Chapter 14 uses it to answer the question about the `count(*)` query.
After reading this book, we hope you'll have a good grasp of how these techniques work, and be able to read these papers and others like them on your own.
Chapter 16 shows what the ideas could look like in DataFusion.

## Chapter overview

- **Chapter 2** shows what makes an algebra useful, using plain integers and Rust iterators.
- **Chapter 3** introduces the mathematical notation the rest of the book uses.
  The notation is terse and takes some getting used to.
  You can skip the chapter and come back to it when a formula proves hard to read.
- **Chapters 4 to 11** introduce relations and the operators.
  Chapter 6 ends with a first rewrite of a query.
  Chapter 9 rewrites a query with a join, the way chapter 2 rewrites an integer expression.
  Each concept appears three ways: the SQL, how the algebra writes it, and the Rust code that implements it.
- **Chapters 12 to 15** cover correlated subqueries and Neumann's unnesting.
- **Chapter 16** maps everything back onto DataFusion's `LogicalPlan`.
- **The bibliography** lists the papers and other sources the book cites.

Before we get to relational algebra, the next chapter starts with something that's probably more familiar: the algebra of integers.

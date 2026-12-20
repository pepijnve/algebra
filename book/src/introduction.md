# Introduction

Rewriting queries is everyday work on a query engine.
An optimizer rule replaces a plan with a cheaper one that should give the same answer.
A developer rewrites a slow query by hand for the same reason.
Either way, the new query has to return the same rows as the old one for every possible content of the tables, not only for the data at hand.

With numbers, a rewrite can be checked without knowing the values.
Replacing $2 \cdot x + 3 \cdot x$ with $5 \cdot x$ is correct whatever $x$ is, because the step follows a rule that holds for every number.
Merging two `.filter` calls on an iterator into one is correct in the same way, whatever the elements are.
A query rewrite needs an argument of the same kind.
Running both queries on some example tables can show that a rewrite is incorrect, but never that it's correct for every possible table.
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

A common hand rewrite replaces the subquery with a join:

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

## The structure of a SELECT block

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

The shape of a `SELECT` block is fixed: each clause appears at most once, in a set order.
Queries combine by nesting one block inside another, the way the `IN` query nests its subquery.
Turning that subquery into a join meant restructuring the whole block rather than replacing one part of it.
Common table expressions (CTEs) and `LATERAL` make this kind of composition easier to write.
They don't make a rewrite easier to check, because the rewrite still has to be checked against the whole query.
Nested subqueries add to the reordering in your head, because they're read from the inside out.

In SQL, each rewrite therefore needs its own argument, made against the whole query.
Knowing in advance which rewrites are correct is harder still.

## Laws and their conditions

Relational algebra gives queries rules of the kind that numbers have, which say in advance which rewrites are correct.
It has one operator for each part of a `SELECT` block.
Every operator takes any expression as its input, so operators combine without a fixed shape.
A *law* states that two expressions return the same rows for every possible content of the tables.
Unlike the rule that turns $2 \cdot x + 3 \cdot x$ into $5 \cdot x$, many laws for queries hold only under a condition.
The law states that condition next to it.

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
We'll come back to this rewrite in chapter 12, where we show the law and apply it.

<!-- REVIEW: Forward reference: chapter 12 doesn't state this law or solve the puzzle yet. Step 3 of the refocus plan adds it. -->

## Counting in a correlated subquery

In the `IN` rewrite, the condition is easy to state once you've seen the second Ann.
Correlated subqueries are a harder test of the algebra's laws.
A correlated subquery refers to the row of the outer query.
This query finds the students who took no exams:

```sql
SELECT s.name
FROM students s
WHERE (SELECT count(*) FROM exams e WHERE e.sid = s.id) = 0
```

It returns Cid and Dee, because no exam row has their id.
A natural rewrite counts the exams of every student once, with `GROUP BY`, and joins the counts to the students:

```sql
SELECT s.name
FROM students s
  JOIN (SELECT e.sid, count(*) AS n FROM exams e GROUP BY e.sid) c
    ON s.id = c.sid
WHERE c.n = 0
```

Does it return the same students?
Keep the question in mind.
Chapter 15 answers it, with the law that the rewrite breaks.

<!-- REVIEW: Forward reference: chapter 15 explains the count bug for its own rewrite, not for this GROUP BY query. Step 4 of the refocus plan makes it the tempting mistake and answers this question there. -->

## Neumann's unnesting papers

The answer in chapter 15 comes from Thomas Neumann's technique for *unnesting* correlated subqueries, which rewrites any subquery into ordinary joins.
The last chapters of the book follow that technique.
It comes from the group behind the HyPer database, and three papers describe it: *Unnesting Arbitrary Queries* [[Neumann and Kemper 2015](bibliography.md#ref-neumann2015)], *The Complete Story of Joins (in HyPer)* [[Neumann et al. 2017](bibliography.md#ref-neumann2017)] and *Improving Unnesting of Complex Queries* [[Neumann 2025](bibliography.md#ref-neumann2025)].
The technique rests on the laws this book builds up, and after the book you should be able to read the papers.
Chapter 17 shows what the ideas could look like in DataFusion.

## The `cod` library

Every idea in this book also comes with code.
For that we use `cod`, a small library written for this book.
It implements each operator of the algebra in a few lines, along with the rewrite rules from the papers.
`cod` is written in Rust, DataFusion's implementation language.
It's deliberately separate from DataFusion, so that the ideas aren't hidden behind the complexity of a highly optimised codebase.

The library is written to be easy to read rather than fast: joins are nested loops, and values are cloned freely to keep lifetimes out of the way.
Every code snippet in the book is also a test in the library (`tests/book.rs`), so the text can't drift from the code.
The results the book quotes, such as the rows of the queries above, are checked by those tests too.

## Prerequisites

- **SQL.**
  We assume you're comfortable reading SQL queries, including joins, aggregation and subqueries.
- **Rust.**
  We assume you're comfortable with Rust's core language concepts and standard library (traits, iterators, closures, collections and shared pointers, for example).
- **Query engines.**
  You don't need to know how a query engine works inside.
  The book explains plans and rewrites as it goes.
  Some familiarity with DataFusion helps in chapter 17, which maps the ideas onto its `LogicalPlan`.

We don't assume any math beyond school algebra, and we don't assume you've read the papers.

## Chapter overview

- **Chapter 2** shows what makes an algebra useful, using plain integers and Rust iterators.
- **Chapter 3** introduces the mathematical notation the rest of the book uses.
  The notation is terse and takes some getting used to.
  You can skip the chapter and come back to it when a formula is hard to read.
- **Chapters 4 to 12** introduce relations and the operators.
  Chapter 7 ends with a first rewrite of a query.
  Chapter 10 rewrites a query with a join, the way chapter 2 rewrites an integer expression.
  Each concept appears three ways: the SQL, how the algebra writes it, and the Rust code that implements it.
- **Chapters 13 to 16** cover correlated subqueries and Neumann's unnesting.
- **Chapter 17** maps everything back onto DataFusion's `LogicalPlan`.
- **The bibliography** lists the papers and other sources the book cites.

Before we get to relational algebra, the next chapter starts with something that's probably more familiar: the algebra of integers.

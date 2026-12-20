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

This chapter starts with a small rewrite that returns the correct answer on some example data, but is incorrect in general.
It then looks at why SQL makes mistakes like that one hard to see, and at what relational algebra offers instead.
It ends with a harder rewrite, which the book comes back to in chapter 15.

## Rewriting an IN subquery as a join

The examples in this book use two small tables, `students` and `exams`.
Each exam row records the id of the student who took it.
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

Chapter 4 shows both tables in full.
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

Seeing why the `DISTINCT` rewrite is incorrect takes some work in SQL.
You have to notice that `IN` keeps each student once, that the join keeps a row for every matching exam, and that `DISTINCT` compares names rather than students.
None of that shows in the text of the queries.
Knowing in advance which rewrites are correct is harder still, because each one needs its own argument.

Both the `IN` query and the `DISTINCT` query are short and look reasonable.
On the example tables, they return the same rows.
To find the difference, you had to think of data the tables don't contain.

The way SQL is built is part of the reason the difference is hard to see.
A single `SELECT` block mixes several operations: joins in `FROM`, filters in `WHERE`, grouping in `GROUP BY`, a second filter in `HAVING`, and the columns to keep or compute in the `SELECT` list.
Because they share one block, a change to one of them has to be reasoned about together with the others.
Moving a condition from `WHERE` to `HAVING`, for example, depends on the `GROUP BY`: it's only correct when the condition reads nothing but grouping columns.

The shape of a `SELECT` block is fixed.
Each clause appears at most once, in a fixed order.
To filter the result of a `GROUP BY` or a `DISTINCT` again, you need a subquery or a common table expression (CTE).
CTEs and `LATERAL` make that kind of composition easier to write.
They don't make a rewrite easier to check, because the rewrite still has to be checked against the whole query.

The order in which a `SELECT` block is written differs from the order in which it's evaluated.
It's written `SELECT`, `FROM`, `WHERE`, but evaluated `FROM`, `WHERE`, `GROUP BY`, `HAVING`, `SELECT`.
To check a change, you first reorder the query in your head.
Nested subqueries add to that, because they're read from the inside out.

## Laws and their conditions

Relational algebra has one operator for each part of a `SELECT` block.
Every operator takes any expression as its input, so operators combine without a fixed shape.
A rewrite becomes a chain of small steps.
Each step applies a law, and the law's condition says when the step is allowed.
You check each step on its own, and if every step is correct, the whole chain is correct.
Chapter 2 shows how that works with plain integers, and chapter 7 rewrites a first query this way.

Relational algebra makes the mistake easier to find, and the correct rewrites easier to know.
In the algebra, `IN` is a *semi join*.
A join followed by `DISTINCT` is a different expression.
The algebra has rewrite rules that relate expressions like these.
Each rule states the condition under which it always holds.
Applying a rule is mechanical: check the condition, then replace one expression with the other.
For this rewrite, the condition is that the columns `DISTINCT` keeps identify each student, for example by keeping `s.id` next to `s.name`.
We'll come back to this rewrite in chapter 12, where we show the rule and apply it.

<!-- REVIEW: Forward reference: chapter 12 doesn't state this law or solve the puzzle yet. Step 3 of the refocus plan adds it. -->

## Counting in a correlated subquery

The hardest test of the algebra's laws is the correlated subquery: a subquery that refers to the row of the outer query.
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

The last chapters of the book follow Thomas Neumann's technique for *unnesting* correlated subqueries, which rewrites any subquery into ordinary joins.
It comes from the group behind the HyPer database, and three papers describe it: *Unnesting Arbitrary Queries* [[Neumann and Kemper 2015](bibliography.md#ref-neumann2015)], *The Complete Story of Joins (in HyPer)* [[Neumann et al. 2017](bibliography.md#ref-neumann2017)] and *Improving Unnesting of Complex Queries* [[Neumann 2025](bibliography.md#ref-neumann2025)].
The technique rests on the laws this book builds up, and after the book you should be able to read the papers.
Chapter 17 shows what the ideas could look like in DataFusion.
The bibliography at the end of the book lists every source.

## The `cod` library

Every idea in this book also comes with code.
For that we use `cod`, a small library written for this book.
It implements each operator of the algebra in a few lines, along with the rewrite rules from the papers.
It's deliberately separate from DataFusion, so that the ideas aren't hidden behind the complexity of a highly optimised codebase.

## Prerequisites

- **SQL.**
  We assume you're comfortable reading SQL queries, including joins, aggregation and subqueries.
- **Rust.**
  The `cod` library is written in Rust, DataFusion's implementation language, and we assume you're comfortable with its core language concepts and standard library (traits, iterators, closures, collections and shared pointers, for example).
  The library is written to be simple and easy to read, not efficient: joins are nested loops, and values are cloned freely to keep lifetimes out of the way.
- **Query engines.**
  You don't need to know how a query engine works inside.
  The book explains plans and rewrites as it goes.
  Some familiarity with DataFusion helps in chapter 17, which maps the ideas onto its `LogicalPlan`.

We don't assume any math beyond school algebra, and we don't assume you've read the papers.

## Chapter overview

- **Chapter 2** shows what makes an algebra useful, using plain integers and Rust iterators.
- **Chapter 3** introduces the mathematical notation the rest of the book uses.
- **Chapters 4 to 12** introduce relations and the operators.
  Chapter 7 ends with a first rewrite of a query.
  Chapter 10 rewrites a query with a join, the way chapter 2 rewrites an integer expression.
  Each concept appears three ways: the SQL, how the algebra writes it, and the Rust code that implements it.
- **Chapters 13 to 16** cover correlated subqueries and Neumann's unnesting.
- **Chapter 17** maps everything back onto DataFusion's `LogicalPlan`.
- **The bibliography** lists the papers and other sources the book cites.

The algebra's notation is terse and takes some getting used to.
Chapter 3 collects it in one place.
You can skip that chapter and come back to it when a formula is hard to read.

> Every code snippet in the book is also a test in the library (`tests/book.rs`), so the text can't drift from the code.
> The results the book quotes, such as the rows of the queries above, are checked by those tests too.

Before we get to relational algebra, the next chapter starts with something that's probably more familiar: the algebra of integers.

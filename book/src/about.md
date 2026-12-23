# About this book

As a Rust developer, you probably chain iterators all the time.
In `exams.iter().filter(|e| e.grade >= 8).map(|e| e.sid)`, each step takes the iterator that the previous step produced and returns a new one.
`filter` keeps some of the elements.
`map` turns each element into something else.
Some steps combine two iterators into one.
`a.iter().zip(b.iter())` pairs the elements of `a` with those of `b`.
The chain then continues from the pairs.

SQL works in a similar way, although its syntax obscures it a bit.
`WHERE` keeps some rows, like `filter`.
The `SELECT` list chooses and computes columns, like `map`.
`JOIN` combines two tables into one.
It pairs rows whose values match, where `zip` pairs elements by position.
A query can also use the result of another query as its input, through a subquery or a common table expression, so queries build on each other the way iterator steps do.

Data frame APIs, such as DataFusion's `DataFrame` or Polars, express the same ideas as method calls.
`filter`, `select`, `join` and `aggregate` each take a data frame and return a new one, which the next call builds on.

The mathematical idea behind all of these is that of an *algebra*.
An algebra is a collection of values together with operations for combining them, where combining values from the collection always gives back a value in the collection.
Adding or multiplying two integers always gives another integer.
In clock arithmetic, 9 o'clock plus 5 hours is 2 o'clock: you never leave the clock face.
Combining true and false with AND, OR and NOT always gives true or false.
Because every result is again a value of the same kind, operations can be chained and nested freely, the way every step of an iterator chain returns another iterator.

The operations of an algebra don't have to obey any particular laws.
A law is an equation that holds for every value, such as $a + b = b + a$ for the integers.
Which laws hold is what separates one kind of algebra from another.
Mathematicians use the word for a family of related ideas, such as linear algebra and Boolean algebra.
This book uses it in the general sense above.
For working with expressions, the laws matter most: they let you rewrite an expression without changing its value.

The algebra behind database queries, and the topic of this book, is *relational algebra*.
Its values are tables.
Its operations filter, project, join and group them.
Relational algebra has a reputation for being complicated and esoteric, mostly because it's written as terse formulas with symbols such as $\sigma$, $\Pi$ and $\bowtie$.
Its ideas, though, are more formal versions of what iterator chains, SQL and data frames already do.

What the formal algebra adds is that a query becomes a value you can calculate with, like the integers above.
SQL hides the operations in a template with required and optional clauses.
Iterator code hides them in closures that can't be inspected and can have side effects.
In relational algebra, a query is a tree of separate operations, each taking tables and returning a table, and nothing else.
A program can take that tree apart and rewrite it.
Because each operation stands alone, a law about one operation holds wherever that operation appears.
That is why query engines, DataFusion among them, turn both SQL and data frame calls into such a tree before they change anything.

This book provides an introduction to relational algebra targeted at Rust and DataFusion developers.
It keeps the theory concrete by relating each idea to its equivalent in SQL and in Rust code.

## The `cod` library

The Rust code in this book comes from `cod`, a small library written for the book.
It implements each operator of the algebra in a few lines, along with the rewrite rules the book describes.
`cod` is written in Rust, DataFusion's implementation language.
It's deliberately separate from DataFusion, so that the ideas aren't hidden behind the complexity of a highly optimised codebase.

The library is written to be easy to read rather than fast: joins are nested loops, and values are cloned freely to keep lifetimes out of the way.
Every code snippet in the book is also a test in the library (`tests/book.rs`), so the text can't drift from the code.
The tests also check, on the example tables, the results the book quotes and the laws it states.
The [API documentation of `cod`](api/cod/index.html) describes every type and function in the library.
It starts with a tour of the library, whose examples are tests too.

## Prerequisites

- **SQL.**
  We assume you're comfortable reading SQL queries, including joins, aggregation and subqueries.
- **Rust.**
  You should also know Rust's core language concepts and standard library (traits, iterators, closures, collections and shared pointers, for example).
- **Query engines.**
  You don't need to know how a query engine works inside.
  The book explains plans and rewrites as it goes.
  Some familiarity with DataFusion helps in [chapter 17](datafusion.md), which maps the ideas onto its `LogicalPlan`.

We don't assume any math beyond school algebra, or that you've read the papers the book follows.

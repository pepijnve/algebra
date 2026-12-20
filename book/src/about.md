# About this book

As a Rust developer, you probably chain iterators all the time.
In `exams.iter().filter(|e| e.grade < 3).map(|e| e.sid)`, each step takes the iterator that the previous step produced and returns a new one.
`filter` keeps some of the elements.
`map` turns each element into something else.
Some steps combine two iterators into one.
`a.iter().zip(b.iter())` pairs the elements of `a` with those of `b`.
The chain then continues from the pairs.

SQL works in a similar way.
`WHERE` keeps some rows, like `filter`.
The `SELECT` list chooses and computes columns, like `map`.
`JOIN` combines two tables into one.
It pairs rows whose values match, where `zip` pairs elements by position.
A query can also use the result of another query as its input, through a subquery or a common table expression, so queries build on each other the way iterator steps do.

Data frame APIs, such as DataFusion's `DataFrame` or Polars, express the same ideas as method calls.
`filter`, `select`, `join` and `aggregate` each take a data frame and return a new one, which the next call builds on.

The mathematical idea behind all of these is an *algebra*.
An algebra is a set of values together with operations on them.
Each operation takes values from the set and produces a new value in the same set.
Because every result is again a value of the same kind, operations can be chained and nested freely.
The integers with addition and multiplication are an algebra.
An algebra also has laws: equations that hold for every value, such as $a + b = b + a$.
The laws are what let you rewrite an expression without changing its value.

The algebra behind database queries is *relational algebra*.
Its values are tables.
Its operations filter, project, join and group them.
Relational algebra has a reputation for being complicated and esoteric, mostly because it's written as terse formulas with symbols such as $\sigma$, $\Pi$ and $\bowtie$.
Its ideas, though, are more formal versions of what iterator chains, SQL and data frames already do.
What the formal version adds is its laws.
They state exactly which changes to a query keep its answer the same, and under which condition.

This book introduces relational algebra by relating each idea to its equivalent in SQL and in Rust code.
The Rust code comes from `cod`, a small library written for the book.
It implements the operators, and its tests check the laws on example tables.
Every code snippet in the book is a test, so the text can't drift from the code.

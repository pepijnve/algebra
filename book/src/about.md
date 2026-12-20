# About this book

SQL is a good language for asking a question.
It is a poor one for working out whether a changed query still asks the same question.
A query optimizer does that second job for every query it plans.
A developer who rewrites a slow query by hand does it too.

Relational algebra is the theory behind relational queries.
It writes a query as a formula, with one operator for each kind of operation, such as $\sigma$ for a filter, $\Pi$ for keeping columns and $\bowtie$ for a join.
Its laws say which changes keep a query's answer the same.
Each law also states the condition under which it holds.
With those laws, a rewrite becomes a chain of small steps, each of which you can check on its own.

This book introduces the algebra to Rust developers who work on query engines such as DataFusion.
Each idea appears next to the SQL it corresponds to, and as Rust code in `cod`, a small library written for the book.
Every code snippet in the book is a test.
The tests also check every query result the book quotes.

The book starts from a single table and then introduces the operators for filters, projections, joins, grouping and subqueries.
As soon as a few operators and their laws are in place, it uses them to rewrite queries.
It ends with the hardest test of those laws: turning correlated subqueries into joins, following Thomas Neumann's unnesting technique.
After the book you should be able to read Neumann's papers on that technique.
The last chapter maps the ideas onto DataFusion.

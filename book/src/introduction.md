<p class="syn">Relational algebra is the theory behind relational queries. SQL is one way to write those queries down. The algebra is another: it writes a query as a short mathematical formula, with symbols such as $\sigma$, $\Pi$ and $\bowtie$. Those formulas take some getting used to. This book introduces the algebra next to SQL and a small Rust library. It shows how the algebra's laws let you rewrite a query and check every step. The last chapters apply these ideas to a harder problem: turning correlated subqueries into joins, following Thomas Neumann's papers.</p>

# Introduction

If you haven't worked with relational algebra much, a query written as $\sigma$, $\Pi$ and $\bowtie$ with subscripts everywhere looks less like a query and more like an incantation from a book of spells.
The notation is dense, the ideas are abstract, and most material assumes this is all obvious.
This book tries to make that material approachable for people who build query engines but have never needed the math behind them.

<!-- REVIEW: Style: "most material assumes this is all obvious" uses a word STYLE.md asks to avoid ("obvious"). -->

## What this book is about

The end goal of this book is to help you read and understand three academic papers.
They come from the group behind the HyPer database, and describe Thomas Neumann's technique for *unnesting* correlated subqueries.
Unnesting rewrites any subquery into ordinary joins.
The papers are *Unnesting Arbitrary Queries* [[Neumann and Kemper 2015](bibliography.md#ref-neumann2015)], *The Complete Story of Joins (in HyPer)* [[Neumann et al. 2017](bibliography.md#ref-neumann2017)] and *Improving Unnesting of Complex Queries* [[Neumann 2025](bibliography.md#ref-neumann2025)].
The bibliography at the end of the book lists every source.
The technique depends on a particular way of modelling queries: every subquery, whatever its SQL syntax, becomes a kind of join.
We want to explain why that modelling works so well, how the unnesting algorithm works, and what it would take to do the same in DataFusion.

Reading those papers requires relational algebra as a working tool, not as a formality.
Most of this book builds the algebra up from scratch.
It starts with a single table and adds one operator per chapter.

Notation alone can leave too much to the imagination.
That's why every idea in this book also comes with code.
For that we use `cod`, a small library written for this book.
It implements each operator of the algebra in a few lines, along with the rewrite rules from the papers.
It's deliberately separate from DataFusion: the point is to show the ideas without the complexity of a highly optimised codebase in the way.
Chapter 17 shows what these ideas could look like when applied to DataFusion.

## What we assume you know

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

## How it's organized

- **Chapter 2** explains why thinking in algebra helps at all, using plain integers.
- **Chapter 3** introduces the mathematical notation the rest of the book uses.
- **Chapters 4 to 12** introduce relations and the operators.
  Chapter 10 pauses after the join to rewrite a query step by step, the way chapter 2 rewrites an integer expression.
  Each concept appears three ways: the SQL, how the algebra writes it, and the Rust code that implements it.
- **Chapters 13 to 16** cover correlated subqueries and Neumann's unnesting.
- **Chapter 17** maps everything back onto DataFusion's `LogicalPlan`.
- **The bibliography** lists the papers and other sources the book cites.

> Every code snippet in the book is also a test in the library (`tests/book.rs`), so the text can't drift from the code.
> There's no need to memorize symbols up front.
> Chapter 3 collects the general notation for reference, and each later chapter introduces its operator next to the equivalent SQL.

Before we get to relational algebra, the next chapter starts with something that's probably more familiar: the algebra of integers.

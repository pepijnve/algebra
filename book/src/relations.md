# Relations

Chapter 2 described an algebra as two things: a set of values, and operations that take those values and produce a new value of the same kind.
Relational algebra has the same two parts.
Its values are *relations*, which you can think of as tables.
Its operations take one or two relations and produce a new relation.
Because the result is always a relation again, operations can be nested, like $(a + b) \cdot c$.
This chapter is about the values of relational algebra: relations.
The operations follow in the next chapters, one per chapter.

Edgar F. Codd introduced the relational model in 1970 [[Codd 1970](bibliography.md#ref-codd1970)].
In his model a relation is a mathematical set of *tuples*.
A tuple holds one value for each column, like a row in a table.
Because a relation is a set, every tuple in it is distinct.
Duplicate tuples aren't allowed.

SQL came a few years later, and it grew directly out of Codd's work.
In 1972, Donald Chamberlin of IBM attended a tutorial on the relational model and met Codd there [[Chamberlin 2024](bibliography.md#ref-chamberlin2024)].
He and his IBM colleague Raymond Boyce dropped their work on the older network data model and started designing a query language for Codd's relations.
They thought Codd's ideas would get more traction if they were expressed in terms that were familiar to people who weren't mathematicians.
The result, in 1974, was SEQUEL [[Chamberlin and Boyce 1974](bibliography.md#ref-chamberlin1974)].
They wanted people with no programming experience to be able to read it, so they modelled it on a small subset of English.
SEQUEL was developed further in IBM's System R project and later renamed SQL.

SQL ended up making a different choice about duplicates: a SQL table, unlike Codd's relation, can contain the same row more than once.
Chamberlin explains the reasoning as a trade-off [[Chamberlin 2024](bibliography.md#ref-chamberlin2024)].
Removing duplicates means sorting or hashing every row, and many queries can't produce duplicates in practice anyway, so SQL leaves the choice to the query writer.
Plain `SELECT` keeps duplicates, and `SELECT DISTINCT` removes them.
The same applies to stored data.
If a shopping cart holds three identical cartons of milk, a table can hold three identical rows instead of one row with a count.
Codd objected to that.
He is often quoted as saying "If something is true, saying it again doesn't make it any truer" [[Darwen](bibliography.md#ref-darwen)].

Chapter 3 gave each choice a name.
A set contains each element at most once.
A bag can contain the same element several times.
In these terms, Codd's relations are sets, and SQL tables and query results are bags.
This book follows SQL on this point, because the papers it builds towards do too.

## Tables and relations

The algebra and SQL use different words for the same things.
The algebra says *relation*, *tuple* and *attribute*.
SQL says *table*, *row* and *column*.
More precisely, the SQL counterpart of a relation is a *table expression*: anything that produces a bag of rows, whether it reads a stored table or computes a result from one or two other table expressions.
*Table* is often used as short for table expression, and this book does the same.
It uses the algebra's words and SQL's words interchangeably.
It tends to use the algebra's words when it talks about the algebra, and SQL's words when it talks about concrete data.

Following SQL, every relation in this book is a bag.
The same tuple can appear more than once.
`COUNT(*)` counts every copy, and `SUM` adds a value once for every copy that holds it.
Removing duplicates takes an explicit operator, which chapter 7 introduces.

Attribute names are qualified with the name of their table.
The column `sid` of the `exams` table is the attribute `exams.sid`, the same way SQL lets you write `exams.sid` to say which table a column comes from.

## The `cod` crate

Each example in this book is written three ways: in SQL, in the algebra, and in Rust with `cod`, the small library written for this book.
It's intentionally a minimal toy implementation of relational algebra.
It aims to be lean and easy to understand.
It exists to teach the ideas, and it isn't meant for production use.

In the library, a relational expression, or table expression, is a value that implements the `Relation` trait.
It can tell you its attributes, and it can produce its rows one at a time as an iterator.
The snippet below shows the essential parts of the trait.
Later chapters introduce more of it as they need it.

```rust
pub trait Relation {
    fn attrs(&self) -> Attrs;                                       // the attributes it produces
    fn eval(&self, env: &Tuple) -> Box<dyn Iterator<Item = Tuple>>; // the rows
    // ...
}

pub type Rel = Rc<dyn Relation>;
```

Base tables and operators all implement `Relation`.
An operator holds its inputs as `Rel`s, so an expression forms a tree: tables at the leaves, operators above them.

The trait uses a few basic types.
A tuple is a map from attribute name to value.
To keep things simple, values come in only a few types: booleans, integers and strings.
`NULL` is an ordinary enum variant next to them.

```rust
pub type Attr = String;             // "exams.sid"
pub type Attrs = BTreeSet<Attr>;    // a set of attribute names

pub enum Value { Null, Bool(bool), Int(i64), Str(String) }

pub struct Tuple(pub BTreeMap<Attr, Value>);
```

## Reading a table

The simplest table expression produces the rows of one table, exactly as stored.
In SQL, you select everything from it.
In the algebra, you write the table's name.

The algebra also needs a way to talk about which columns an expression produces.
It writes the attributes of an expression $T$ as $A(T)$.
For a table, $A(T)$ is its columns.
In the library, `attrs()` returns $A(T)$.

In `cod`, reading a table is the job of the first `Relation` implementation, `Scan`.
It holds the table's rows and produces them one by one:

```rust
impl Relation for Scan {
    fn attrs(&self) -> Attrs { self.attrs.clone() }   // {"exams.sid", "exams.course", ...}
    fn eval(&self, _env: &Tuple) -> Box<dyn Iterator<Item = Tuple>> {
        let rows = self.rows.clone();
        Box::new((0..rows.len()).map(move |i| rows[i].clone()))
    }
    // ...
}
```

You can ignore the `env` argument for now.
It exists for correlated subqueries, which arrive in chapter 13.
Until then, it is always the empty tuple.

If you know DataFusion, a `Relation` can be thought of as a `LogicalPlan` and a physical `ExecutionPlan` rolled into one, without any optimisation, that produces one row at a time.
`attrs()` plays the role of `schema()`.

Here it is three ways.
In the Rust code, `exams_table()` is a test helper that returns a `Scan` of the `exams` table, whose rows are shown in [the next section](#example-tables).
`run` evaluates an expression and collects its rows.

<div class="tri">
<figure>
<figcaption>SQL</figcaption>

```sql
SELECT * FROM exams
```

</figure>
<figure class="alg">
<figcaption>Algebra</figcaption>

<div class="f">$\mathrm{exams}$</div>

</figure>
<figure>
<figcaption>Rust</figcaption>

```rust
let exams = exams_table();
run(&exams) // 6 tuples
```

</figure>
</div>

The expression has the table's five columns as its attributes, each qualified with the table's name:
$A(\mathrm{exams}) = \{\mathrm{exams.sid}, \mathrm{exams.course}, \mathrm{exams.curriculum}, \mathrm{exams.date}, \mathrm{exams.grade}\}$.

## The example tables {#example-tables}

The examples in this book use two small tables.
The first holds students.
Each row records an id, a name, a major and a year of study:

| id   | name | major     | year |
|------|------|-----------|------|
| 1    | Ann  | CS        | 2    |
| 2    | Bob  | Games Eng | 3    |
| 3    | Cid  | Math      | 1    |
| NULL | Dee  | CS        | 2    |

<p class="cap">The <code>students</code> table.</p>

One student, Dee, has no id.
She is there on purpose, because NULLs are where rewrites usually go wrong.

The second holds exam results.
Each row records the id of the student who took the exam, a course, the student's curriculum, a date and a grade.
Each student id refers to a row in the students table:

<table class="data">
<thead><tr><th>sid</th><th>course</th><th>curriculum</th><th>date</th><th>grade</th></tr></thead>
<tbody>
<tr><td>1</td><td>DB</td><td>CS</td><td>1</td><td>2</td></tr>
<tr class="hi"><td>1</td><td>DB</td><td>CS</td><td>1</td><td>2</td></tr>
<tr><td>1</td><td>OS</td><td>CS</td><td>2</td><td>4</td></tr>
<tr><td>2</td><td>DB</td><td>Games Eng</td><td>1</td><td>1</td></tr>
<tr><td>2</td><td>AI</td><td>Games Eng</td><td>2</td><td>5</td></tr>
<tr><td>NULL</td><td>AI</td><td>CS</td><td>1</td><td>3</td></tr>
</tbody>
</table>

<p class="cap">The <code>exams</code> table used throughout.</p>

Two rows in this table are there on purpose, like Dee.
The highlighted row is an exact copy of the row above it: Ann's DB exam appears twice.
Because relations are bags, the copy is a real second row.
`COUNT(*)` counts it, and `SUM` over the grades adds its grade twice.
The last exam has no student id.

Both tables are adapted from the running example in Neumann and Kemper's paper on unnesting [[Neumann and Kemper 2015](bibliography.md#ref-neumann2015)].

## Next: operators

Up to now, the only table expression is a single table.
The following chapters introduce the operators, one per chapter.
Each operator takes one or two table expressions and produces a new one, which is what lets operators nest.
Every chapter shows the operator in SQL, in the algebra and in `cod`, and, where there are any, the laws that relate it to the operators before it.

The next chapter starts with another simple operator: one that gives a table expression a new name.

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

## Renaming (ρ)

<!-- REVIEW: Fold: this was the lede of the renaming chapter. Rework the transition into this section in step 3. -->

The first operator is rename, written $\rho$ (rho).
It keeps the rows of its input as they are and gives the attributes a new qualifier.
For example, the attributes of $\rho_{e}(\mathrm{exams})$ are `e.sid`, `e.course` and so on.

### Definition

Write $\rho_{n}(T)$ for the rename of a table expression $T$ to the name $n$.

Every attribute $\mathrm{x.c}$ of $T$ becomes $\mathrm{n.c}$: the same column name $c$, with the qualifier $x$ replaced by $n$.
The rows themselves are unchanged:

<div class="law"><span class="lf">$\rho_{n}(T) \coloneqq \{ \rho_{n}(t) \mid t \in T \}$</span></div>

On a single tuple, $\rho_{n}(t)$ is the tuple with the same values, but with every attribute $\mathrm{x.c}$ renamed to $\mathrm{n.c}$.
Because $T$ is a bag, every copy of a tuple contributes its own renamed copy.
The result has exactly as many rows as $T$.

### In Rust

The `Rename` struct holds the two parts of $\rho_{n}(T)$: the input $T$ and the name $n$.
A helper, `new_name`, turns `x.c` into `n.c`.
The `Relation` implementation follows the two lines of the definition.
`attrs` applies `new_name` to every attribute.
`eval` applies the same mapping to every row of the input:

```rust
pub struct Rename {
    pub input: Rel,     // T
    pub name: String,   // n
}

impl Rename {
    // x.c ↦ n.c
    fn new_name(&self, attr: &str) -> Attr {
        let col = attr.rsplit('.').next().unwrap_or(attr);
        format!("{}.{col}", self.name)
    }
}

impl Relation for Rename {
    fn attrs(&self) -> Attrs {
        self.input.attrs().iter().map(|a| self.new_name(a)).collect()
    }
    fn eval(&self, env: &Tuple) -> Box<dyn Iterator<Item = Tuple>> {
        let names: BTreeMap<Attr, Attr> =
            self.input.attrs().iter().map(|a| (a.clone(), self.new_name(a))).collect();
        Box::new(self.input.eval(env).map(move |t| {
            Tuple(t.0.into_iter().map(|(a, v)| (names[&a].clone(), v)).collect())
        }))
    }
    // ...
}
```

The function `rename(input, "e")` builds a `Rename`.
The method `input.rename("e")` does the same and reads left to right, like `exams AS e` in SQL.

### Why rename

A rename plays the same role as a local variable name in Rust.
A `let` binding gives a value a name that suits the code around it, and $\rho$ does the same for a table expression.
Sometimes a stored table's name is long, or doesn't say what the table means in a particular expression, and a short alias reads better.
Sometimes the table expression computes a result, such as a subset of the rows or of the columns, and a name says what that result is.
SQL writes such a name after the subquery: `(SELECT * FROM exams AS e WHERE e.grade < 3) AS good_grades`.

One case needs a rename to work at all.
Some table expressions read the same table twice.
To find pairs of exams in the same course, for example, an expression compares rows of `exams` with other rows of `exams`.
Both copies would have an attribute `exams.sid`, and a predicate like `exams.sid = exams.sid` couldn't say which copy it means.
Renaming each copy gives them distinct names: $\rho_{\mathrm{e1}}(\mathrm{exams})$ has `e1.sid`, and $\rho_{\mathrm{e2}}(\mathrm{exams})$ has `e2.sid`.

SQL does the same thing with table aliases.
`FROM exams AS e1, exams AS e2` reads the table twice under two names.
The keyword `AS` is optional: `FROM exams e1, exams e2` means the same, and later chapters use that shorter form.
Here's a single rename three ways:

<div class="tri">
<figure>
<figcaption>SQL</figcaption>

```sql
SELECT * FROM exams AS e
```

</figure>
<figure class="alg">
<figcaption>Algebra</figcaption>

<div class="f">$\rho_{e}(\mathrm{exams})$</div>

</figure>
<figure>
<figcaption>Rust</figcaption>

```rust
exams_table().rename("e")
```

</figure>
</div>

### Renaming once, up front

Neumann and Kemper assume that "all relations occuring in a query will have unique attribute names, even if they reference the same physical table" [[Neumann and Kemper 2015](bibliography.md#ref-neumann2015)].
One way to meet that assumption is to rename every table an expression reads, once, before any rewriting starts.
Because no two inputs then share an attribute name, combining a row from one input with a row from another never produces two attributes with the same name.
Joins, in chapter 9, rely on that.
The rewrites in this book never need to rename anything themselves.

The rest of the book therefore renames every table up front and leaves $\rho$ out of the formulas.
The SQL gives `students` the alias `s` and `exams` the alias `e`.
The algebra writes `students` and `exams`, but their attributes are `s.id`, `e.sid` and so on.
In Rust, the helpers `students()` and `exams()` return the renamed tables: `exams()` is equivalent to `exams_table().rename("e")`, and a test checks that.

## Next: operators

<!-- REVIEW: Fold: renaming now comes before this section, so "the only table expression is a single table" no longer holds. Reword in step 3. -->

Up to now, the only table expression is a single table.
The following chapters introduce the operators, one per chapter.
Each operator takes one or two table expressions and produces a new one, which is what lets operators nest.
Every chapter shows the operator in SQL, in the algebra and in `cod`, and, where there are any, the laws that relate it to the operators before it.

The next chapter starts with another simple operator: one that gives a table expression a new name.

<!-- REVIEW: Fold: renaming is now a section of this chapter, and the next chapter is selection. Reword in step 3. -->

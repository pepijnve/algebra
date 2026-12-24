# Correlated subqueries

The introduction wrote the question "which students took at least one exam?" a second way, with a subquery that refers to the outer query:

```sql
SELECT s.name
FROM students s
WHERE EXISTS (SELECT * FROM exams e WHERE e.sid = s.id)
```

The subquery reads `s.id`, the id of the student that the outer query is looking at.
A subquery like that is *correlated*.
It has no result on its own, only for a given student.
None of the operators so far can express it.
The join from [chapter 8](joins.md) evaluates its right side once, before it looks at the left rows, so the right side can't read a left row's `s.id`.
This chapter introduces the operator that can: the *dependent join*.

## The meaning of a correlated subquery

The introduction read the query as a loop, and that loop is what the query means.
For each row of the outer query, replace the outer attributes in the subquery by that row's values, and evaluate the result like any other query.
This is called *substitution*.
For the `EXISTS` query, that gives one subquery for each student:

| Student | Subquery after substitution                           | Rows | Kept |
|---------|-------------------------------------------------------|------|------|
| Ann     | `SELECT * FROM exams e WHERE e.sid = 1`               | 3    | yes  |
| Bob     | `SELECT * FROM exams e WHERE e.sid = 2`               | 2    | yes  |
| Cid     | `SELECT * FROM exams e WHERE e.sid = 3`               | 0    | no   |
| Dee     | `SELECT * FROM exams e WHERE e.sid = NULL`            | 0    | no   |

Ann and Bob each have exams, so `EXISTS` is true for them.
Cid has no exams.
For Dee, `e.sid = NULL` is unknown for every exam, so her subquery returns no rows either.
The query returns Ann and Bob, like the `IN` query in [chapter 11](more-joins.md).
Every rewrite of a correlated query in the following chapters has to return the same rows as this substitution.

Codd thought SQL lacked a precise meaning for nesting.
In 1990, he listed "an inadequately defined kind of nesting of a query within a query" as the second of three serious flaws in SQL, and wrote that nesting "requires precise definition and extensive investigation before being included in a relational language" [[Codd 1990, §23.1](bibliography.md#ref-codd1990)].
The dependent join that this chapter introduces gives nesting a definition inside the algebra, based on the substitution above.
The following chapters translate it into joins, which is the translation Codd asked for.

## Free variables

The subquery on its own is a selection on `exams`:

<div class="f">$\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(\mathrm{exams})$</div>

`s.id` is a *free variable* of this expression: an attribute that the expression reads but that none of its inputs produces.
Write $F(T)$ for the free variables of an expression $T$, the way $A(T)$ is its attributes.
Here, $F(T) = \{\mathrm{s.id}\}$.

Each operator's free variables follow from its inputs and from the expressions it evaluates.
Write $\mathrm{cols}(p)$ for the attributes that a predicate or expression $p$ reads.
For a selection, the free variables are the input's own free variables, plus the attributes that the predicate reads but the input doesn't produce:

<div class="law"><span class="lf">$F(\sigma_{p}(T)) \coloneqq F(T) \cup (\mathrm{cols}(p) \setminus A(T))$</span></div>

For $\sigma_{\mathrm{e.sid} = \mathrm{s.id}}(\mathrm{exams})$, $\mathrm{cols}(p)$ is $\{\mathrm{e.sid}, \mathrm{s.id}\}$ and `exams` produces `e.sid`, which leaves `s.id`.
The other operators follow the same pattern:

| Expression                          | Free variables                                                              |
|-------------------------------------|-----------------------------------------------------------------------------|
| a table                             | $\emptyset$                                                                 |
| $\sigma_{p}(T)$                     | $F(T) \cup (\mathrm{cols}(p) \setminus A(T))$                              |
| $\chi_{a:e}(T)$                     | $F(T) \cup (\mathrm{cols}(e) \setminus A(T))$                              |
| $\Pi_{A}(T)$, $\Gamma_{A; a:f}(T)$  | $F(T)$                                                                      |
| $L \bowtie_{p} R$, every kind       | $F(L) \cup F(R) \cup (\mathrm{cols}(p) \setminus A(L) \setminus A(R))$      |

$\Pi$ and $\Gamma$ only read attributes of their input, so they add no free variables.
A join's predicate can read attributes of both inputs, so only what neither input produces is free.

In `cod`, the method `free()` of the `Relation` trait returns $F(T)$, the way `attrs()` returns $A(T)$.
For a selection, it follows the formula:

```rust
impl Relation for Select {
    fn free(&self) -> Attrs {
        let mut f = self.input.free();               // F(T)
        f.extend(self.pred.cols()                    // cols(p) ∖ A(T)
            .difference(&self.input.attrs()).cloned());
        f
    }
    // ...
}
```

```rust
let body = select(exams(), col("e.sid").eq(col("s.id")));
body.free() // {"s.id"}
```

An expression with free variables can't be evaluated on its own, because nothing gives the free variables a value.
`run(&body)`, which evaluates an expression and collects its rows, panics with a message that says so.

You can think of an expression with free variables as the body of a function whose parameters are its free variables.
Running `body` on its own is then like calling the function without an argument.
Substitution calls it once for every student, with that student's `s.id` as the argument.
Unlike a function, the expression doesn't declare its parameters: $F(T)$ works out which attributes it reads without producing them.
In that respect it resembles a Rust closure that captures a variable from the scope around it, such as `|e| e.sid == s.id`, where `e` is a parameter and `s` is captured.

## Example

The dependent join gives the free variables their values.
It evaluates its right side once for every left row, with that row's attributes in scope.
For the `EXISTS` query, the left side is `students` and the right side is the subquery.
`EXISTS` keeps a student once if the subquery returns a row, so the dependent join here is a semi join, like `IN` in [chapter 11](more-joins.md).
The algebra marks the dependent variant of a join with the superscript $\mathrm{dep}$.

In Rust, `dep_semi_join(left, right, predicate)` builds it.
The correlation is inside the right side, so the join's own predicate is `Expr::always()`, the predicate true from [chapter 8](joins.md).
The algebra leaves a predicate that is always true out of the subscript.

<div class="tri">
<figure>
<figcaption>SQL</figcaption>

```sql
SELECT * FROM students s
WHERE EXISTS (
  SELECT * FROM exams e
  WHERE e.sid = s.id)
```

</figure>
<figure class="alg">
<figcaption>Algebra</figcaption>

<div class="f">$\mathrm{students} \ltimes^{\mathrm{dep}} \sigma_{\mathrm{e.sid} = \mathrm{s.id}}(\mathrm{exams})$</div>

</figure>
<figure>
<figcaption>Rust</figcaption>

```rust
let body = select(exams(),
    col("e.sid").eq(col("s.id")));
dep_semi_join(students(), body,
              Expr::always())
```

</figure>
</div>

<p class="tri-note">Two rows: Ann and Bob, as the substitution gave.</p>

As a tree:

{{#include diagrams/subqueries-exists.svg}}

The selection has the free variable `s.id`.
The dependent join above it has none, because its left side, `students`, produces `s.id`.
A test checks the result against the substitution: it evaluates the subquery once for each student, with `s.id` replaced by that student's id, and compares the students it keeps with the dependent join's result.

## Definition

Write $R(l)$ for the right side evaluated with its free variables set to the values in the left row $l$.
For Ann, $R(l)$ is $\sigma_{\mathrm{e.sid} = 1}(\mathrm{exams})$, her three exams.
The dependent join is the join from [chapter 8](joins.md) with $R(l)$ in place of $R$:

<div class="law"><span class="lf">$L \bowtie^{\mathrm{dep}}_{p} R \coloneqq \{ l \circ r \mid l \in L, r \in R(l), p(l \circ r) \}$</span></div>

The other kinds of join from [chapter 11](more-joins.md) have dependent variants too: $\ltimes^{\mathrm{dep}}$, $\antijoin^{\mathrm{dep}}$ and $\leftouterjoin^{\mathrm{dep}}$.
Their definitions are those of [chapter 11](more-joins.md), with the matches of $l$ taken from $R(l)$:

<div class="law"><span class="lf">$M(l) \coloneqq \{ r \mid r \in R(l), p(l \circ r) \}$</span></div>

The attributes are those of the regular join of the same kind.
The free variables are those of $L$, plus those of $R$ that $L$ doesn't produce, plus what the predicate reads that neither side produces:

<div class="law"><span class="lf">$F(L \bowtie^{\mathrm{dep}}_{p} R) \coloneqq F(L) \cup (F(R) \setminus A(L)) \cup (\mathrm{cols}(p) \setminus A(L) \setminus A(R))$</span></div>

The middle term is where the dependent join differs from the regular one.
The left side *binds* the free variables of $R$ that it produces: it gives them their values, so they're no longer free above the join.

## In Rust

The `DependentJoin` struct has the same fields as `Join`.
Its `eval` differs from `Join`'s in one line.
`Join` evaluates the right side once, before the loop over the left rows.
`DependentJoin` evaluates it inside the loop, once for every left row $l$, with $l$ added to the environment:

```rust
pub struct DependentJoin {
    pub kind: JoinKind,   // ⋈, ⋉, ▷ or ⟕
    pub left: Rel,        // L
    pub right: Rel,       // R
    pub pred: Expr,       // p
    // ...
}

impl Relation for DependentJoin {
    fn eval(&self, env: &Tuple) -> Box<dyn Iterator<Item = Tuple>> {
        // ...
        Box::new(self.left.eval(&env).flat_map(move |l| {
            // R(l): R evaluated with l in scope
            let rights: Vec<Tuple> = right.eval(&env.concat(&l)).collect();
            combine(&spec, &env, &l, &rights)
        }))
    }
    // ...
}
```

This is where the `env` argument of `eval`, which [chapter 4](relations.md) set aside, does something.
`env.concat(&l)` puts the left row's attributes in the environment.
A selection inside the right side reads an attribute from the environment when its row doesn't have it, as [chapter 5](selection.md) showed, so `s.id` in $\mathrm{e.sid} = \mathrm{s.id}$ finds its value there.
`combine` is the function from [chapter 8](joins.md) that computes the matches and the output for one left row, so every kind of join works the same way here.

## Subqueries as dependent joins

The dependent join is the nested loop that the substitution describes.
Running the subquery once for every outer row is slow on large inputs.
It also rules out hash joins, because the right side changes with every left row, and the join laws of [chapter 8](joins.md), which assume that the right side is evaluated once.

What the algebra gains is that this loop is an operator, so laws can rewrite it.
HyPer translates every kind of subquery into a dependent join.
`EXISTS` and `IN` become a semi join, `NOT EXISTS` an anti join, and a scalar subquery in the `SELECT` list or in `WHERE` becomes a join that produces the subquery's value as an attribute.
Removing every subquery from a query then becomes one problem: removing every dependent join, with laws.
The following chapters give those laws.

<!-- REVIEW: Proposed citations, not yet added, for the author to confirm.
The definition of the dependent join and its variants: [Neumann and Kemper 2015, §2], which defines "T1 ⋈dep_p T2 := {t1 ◦ t2 | t1 ∈ T1 ∧ t2 ∈ T2(t1) ∧ p(t1 ◦ t2)}" and says "For semi joins, anti joins, and outer joins we define the dependent variants accordingly".
The claim that subqueries translate into dependent joins: [Neumann and Kemper 2015, §3], "The algebraic representation of a query with correlated subqueries (initially) results in a dependent join". -->

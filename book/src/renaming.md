# Renaming (ρ)

The first operator is rename, written $\rho$ (rho).
It keeps the rows of its input as they are and gives the attributes a new qualifier.
For example, the attributes of $\rho_{e}(\mathrm{exams})$ are `e.sid`, `e.course` and so on.

## Definition

Write $\rho_{n}(T)$ for the rename of a table expression $T$ to the name $n$.

Every attribute $\mathrm{x.c}$ of $T$ becomes $\mathrm{n.c}$: the same column name $c$, with the qualifier $x$ replaced by $n$.
The rows themselves are unchanged:

<div class="law"><span class="lf">$\rho_{n}(T) \coloneqq \{ \rho_{n}(t) \mid t \in T \}$</span></div>

On a single tuple, $\rho_{n}(t)$ is the tuple with the same values, but with every attribute $\mathrm{x.c}$ renamed to $\mathrm{n.c}$.
Because $T$ is a bag, every copy of a tuple contributes its own renamed copy.
The result has exactly as many rows as $T$.

## In Rust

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

## Why rename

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
<p class="small">$A(\rho_{e}(\mathrm{exams})) = \{\mathrm{e.sid},\allowbreak \mathrm{e.course},\allowbreak \mathrm{e.curriculum},\allowbreak \mathrm{e.date},\allowbreak \mathrm{e.grade}\}$</p>

</figure>
<figure>
<figcaption>Rust</figcaption>

```rust
exams_table().rename("e")
```

</figure>
</div>

## Renaming once, up front

Neumann and Kemper assume that "all relations occuring in a query will have unique attribute names, even if they reference the same physical table" [[Neumann and Kemper 2015](bibliography.md#ref-neumann2015)].
One way to meet that assumption is to rename every table an expression reads, once, before any rewriting starts.
Because no two inputs then share an attribute name, combining a row from one input with a row from another never produces two attributes with the same name.
Joins, in chapter 9, rely on that.
The rewrites in this book never need to rename anything themselves.

The rest of the book therefore renames every table up front and leaves $\rho$ out of the formulas.
The SQL gives `students` the alias `s` and `exams` the alias `e`.
The algebra writes `students` and `exams`, but their attributes are `s.id`, `e.sid` and so on.
In Rust, the helpers `students()` and `exams()` return the renamed tables: `exams()` is equivalent to `exams_table().rename("e")`, and a test checks that.

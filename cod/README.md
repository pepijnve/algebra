# cod

A teaching model of relational algebra, for explaining Neumann's correlated
subquery unnesting to people who know Rust and DataFusion but not the math.

The model in one sentence: a relational expression is a generator of tuples
that may read some attributes (its free variables) from an environment, and
a dependent join is the only operator that fills that environment.

```rust
pub trait Relation {
    fn attrs(&self) -> Attrs;                                  // A(T)
    fn free(&self) -> Attrs;                                   // F(T)
    fn eval(&self, env: &Tuple) -> Box<dyn Iterator<Item = Tuple>>;
}
```

## Choices, and where they come from

| Choice | Why |
| --- | --- |
| Tuples are `BTreeMap<attr name, Value>` | The papers assume that every relation in a query has unique attribute names. cod requires less: the join constructors only let the two inputs of a join share the attributes it joins on with `natural`, so `l ∘ r` is a map union and `env` lookups are by name. Elsewhere names may repeat, as in the two inputs of a set operation or a domain's copies of the attributes it projects, except that `decorrelate_with` rejects a dependent join whose right side produces a name of its left side. |
| Bag semantics everywhere | The papers preserve SQL multiset semantics. Duplicates are kept by every operator. |
| `set_project` dedups | Only the domain `D` is a set: "it is important to implement the projection in the true, duplicate-eliminating semantics" (2015, §3.2). |
| `domain` marks `D`; `materialise` computes it once | An engine doesn't compute `D` again for every place that reads it (2015, §3.2). Every place that reads `D` holds the same node, so that a separate pass can materialise it. When that pass runs decides whether a later unnesting pass may still reshape `D`. |
| `eliminate_cross_join` is a separate pass | The push-down rules leave `σ_p(D × T)` where `D` meets a subtree that doesn't read it. An engine moves such a predicate into the join in a later optimizer pass; the name is that of DataFusion's rule `EliminateCrossJoin`. Unnesting keeps the papers' rules, and the pass makes the row counts the ones a join produces. |
| `Value::Null == Value::Null` | The natural join on `D` and the `=_A` comparison use IS semantics: "NULL is considered a dedicated value, and two NULLs compare as equal" (2025, §2.2; 2015, §2). |
| `Expr::Eq` is SQL `=` (NULL in, NULL out) | Ordinary predicates written in the query keep SQL's three-valued logic. `Expr::IsNotDistinct` is there for the `D` join. |
| Nested loops, `Rc`, cloning | Readability over speed. No lifetimes in the public API. |

## Layout

- `src/value.rs`: `Value`, `Tuple`, `Attrs`
- `src/expr.rs`: scalar predicates
- `src/rel.rs`: the `Relation` trait, `run`, `bag`, `explain`
- `src/ops.rs`: scan, ρ, σ, χ, Π, Π_set, Γ, ⋈ / ⋉ / ▷ / ⟕ / ⟕¹ / ⋈ᴹ and their dependent variants,
  ∪ / ∩ / ∖ in their bag and set forms, the domain D, and a materialised common table expression
- `src/unnest.rs`: the rewrites. `decorrelate` runs the 2015 bottom-up algorithm:
  simple unnesting (`pull_up_predicates`) first, then D and the push-down rules (`push_down`).
  `decorrelate_with` can also run the 2025 top-down order, materialise each D as soon as it is built,
  and substitute D's attributes where predicates declare them equal to others.
  `materialise` computes each D once. `decorrelate_steps` returns the plan after each dependent join
  is unnested, for showing a run stage by stage
- `src/eliminate_cross_join.rs`: the pass that turns a selection on a cross product into a join
- `tests/operators.rs`: what each operator does, and A(T) / F(T)
- `tests/simple_unnesting.rs`: the simple unnesting identities, written out by hand
- `tests/eliminate_cross_join.rs`: which selections the pass turns into joins
- `tests/unnesting.rs`: every push-down rule, plus the paper's Q1 and Q2, the count bug and a two-level nesting,
  each checked by evaluating the expression before and after unnesting, in both orders, with D materialised early and late,
  with and without substitution; and the work of the plans compared on the 2025 paper's §2.3 query and the two-level nesting
- `tests/book.rs`: every code sample from the relational algebra book, so the book cannot drift from the code

Run `cargo test`. `explain(&rel)` prints an expression with A and F on each node (`explain_short` shows only non-empty F):

```
⋈dep[true]    A={e.course, e.grade, e.sid, s.id, s.major, s.name, s.year} F={}
  scan s    A={s.id, s.major, s.name, s.year} F={}
  σ[s.id = e.sid]    A={e.course, e.grade, e.sid} F={s.id}
    scan e    A={e.course, e.grade, e.sid} F={}
```

## How the rewrites inspect expressions

Expressions stay `Rc<dyn Relation>`. A rule pattern-matches with
`downcast::<Select>(&rel)`, which is `Any::downcast_ref` under the hood,
and rebuilds with the same constructors you use to write expressions.

## Not yet

The DataFusion `LogicalPlan` mapping.

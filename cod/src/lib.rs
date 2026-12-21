//! A toy relational algebra, for explaining correlated subquery unnesting.
//!
//! This crate models the algebra from Neumann and Kemper, *Unnesting
//! Arbitrary Queries* (BTW 2015), Neumann et al., *The Complete Story of
//! Joins (in HyPer)* (BTW 2017) and Neumann, *Improving Unnesting of Complex
//! Queries* (BTW 2025).
//!
//! A relational expression is a generator of tuples that may read some
//! attributes (its free variables) from an environment. A dependent join is
//! the only operator that fills that environment.
//!
//! ```
//! use cod::*;
//!
//! let r = scan("r", &["x"], vec![row![1], row![2]]);
//! let s = scan("s", &["y"], vec![row![1], row![1], row![3]]);
//!
//! // σ_{r.x = s.y}(s) reads r.x, which s doesn't produce: a free variable.
//! let correlated = select(s.clone(), col("r.x").eq(col("s.y")));
//! assert_eq!(correlated.free(), attrs(&["r.x"]));
//!
//! // A dependent join binds it.
//! let q = dep_join(r, correlated, Expr::always());
//! assert!(q.free().is_empty());
//! assert_eq!(bag(&q).len(), 2); // r.x = 1 matches both s.y = 1 rows
//! ```
//!
//! The examples below use two small tables: students `s` and their exams
//! `e`. Cid has no exams.
//!
//! ```
//! # use cod::*;
//! let students = scan("s", &["id", "name", "major"], vec![
//!     row![1, "Ann", "CS"], row![2, "Bob", "Math"], row![3, "Cid", "CS"],
//! ]);
//! let exams = scan("e", &["sid", "course", "grade"], vec![
//!     row![1, "DB", 8], row![1, "AI", 6], row![2, "DB", 9], row![2, "AI", 9],
//! ]);
//! # let _ = (students, exams);
//! ```
//!
//! # Building and running a query
//!
//! Operators are plain functions that take and return a [`Rel`]. [`bag`]
//! evaluates a closed expression and sorts the result, so two results can
//! be compared with `==`. [`show`] prints the rows, and [`explain_short`]
//! prints the expression as a tree.
//!
//! ```
//! # use cod::*;
//! # let students = scan("s", &["id", "name", "major"], vec![
//! #     row![1, "Ann", "CS"], row![2, "Bob", "Math"], row![3, "Cid", "CS"],
//! # ]);
//! # let exams = scan("e", &["sid", "course", "grade"], vec![
//! #     row![1, "DB", 8], row![1, "AI", 6], row![2, "DB", 9], row![2, "AI", 9],
//! # ]);
//! // The exams of CS students.
//! let cs = select(students, col("s.major").eq(lit("CS")));
//! let q = join(cs, exams, col("s.id").eq(col("e.sid")));
//!
//! assert_eq!(explain_short(&q), "\
//! ⋈[s.id = e.sid]
//!   σ[s.major = 'CS']
//!     scan s
//!   scan e
//! ");
//! assert_eq!(show(&bag(&q)), "\
//! [e.course: 'AI', e.grade: 6, e.sid: 1, s.id: 1, s.major: 'CS', s.name: 'Ann']
//! [e.course: 'DB', e.grade: 8, e.sid: 1, s.id: 1, s.major: 'CS', s.name: 'Ann']
//! ");
//! ```
//!
//! [`explain`] prints the same tree with `A(T)` and `F(T)` on every node.
//!
//! # NULL in comparisons
//!
//! [`Expr::eq`] is SQL's `=`: a comparison with NULL is NULL, and a
//! selection drops the row. [`Expr::is_not_distinct`] is SQL's
//! `IS NOT DISTINCT FROM`, where NULL matches NULL. The papers compare the
//! attributes of the domain `D` this way, and so does [`set_project`].
//!
//! ```
//! # use cod::*;
//! let t = scan("t", &["x"], vec![row![1], row![Value::Null]]);
//!
//! let eq = select(t.clone(), col("t.x").eq(lit(Value::Null)));
//! let not_distinct = select(t, col("t.x").is_not_distinct(lit(Value::Null)));
//!
//! assert_eq!(bag(&eq).len(), 0);
//! assert_eq!(bag(&not_distinct).len(), 1);
//! ```
//!
//! # Unnesting a correlated subquery
//!
//! A correlated subquery is a dependent join whose right side has free
//! variables. [`decorrelate`] rewrites every dependent join into regular
//! joins, and evaluating both expressions shows whether the rewrite is
//! correct.
//!
//! The query below counts each student's exams:
//!
//! ```sql
//! SELECT s.name, (SELECT count(*) FROM e WHERE e.sid = s.id) AS n FROM s
//! ```
//!
//! A tempting rewrite groups the exams by `e.sid` and joins the counts to
//! the students. That drops Cid, who has no exams: the "count bug".
//! [`decorrelate`] keeps Cid with a count of 0.
//!
//! ```
//! # use cod::*;
//! # let students = scan("s", &["id", "name", "major"], vec![
//! #     row![1, "Ann", "CS"], row![2, "Bob", "Math"], row![3, "Cid", "CS"],
//! # ]);
//! # let exams = scan("e", &["sid", "course", "grade"], vec![
//! #     row![1, "DB", 8], row![1, "AI", 6], row![2, "DB", 9], row![2, "AI", 9],
//! # ]);
//! let name_and_n = attrs(&["s.name", "n"]);
//!
//! // The subquery reads s.id, which only the dependent join binds.
//! let count = group_by(
//!     select(exams.clone(), col("e.sid").eq(col("s.id"))),
//!     attrs(&[]),
//!     vec![("n", Agg::CountStar)],
//! );
//! assert_eq!(count.free(), attrs(&["s.id"]));
//! let q = project(dep_join(students.clone(), count, Expr::always()), name_and_n.clone());
//!
//! // The tempting rewrite loses Cid.
//! let per_sid = group_by(exams, attrs(&["e.sid"]), vec![("n", Agg::CountStar)]);
//! let incorrect = project(join(students, per_sid, col("e.sid").eq(col("s.id"))), name_and_n);
//! assert_eq!(show(&bag(&incorrect)), "\
//! [n: 2, s.name: 'Ann']
//! [n: 2, s.name: 'Bob']
//! ");
//!
//! // decorrelate removes the dependent join and keeps the result.
//! let unnested = decorrelate(&q);
//! assert!(!contains_dependent_join(&unnested));
//! assert_eq!(bag(&unnested), bag(&q));
//! assert_eq!(show(&bag(&unnested)), "\
//! [n: 0, s.name: 'Cid']
//! [n: 2, s.name: 'Ann']
//! [n: 2, s.name: 'Bob']
//! ");
//! ```
//!
//! Print `explain_short(&unnested)` to see the rewrite: it computes the
//! domain `D` of `s.id` with [`set_project`], marked as a [`Domain`], and
//! joins it to the counts with a left outer join that turns a missing count
//! into 0. `D` appears twice, and is computed in both places.
//! [`materialise`] replaces it by one [`Materialised`] node, computed once.
//!
//! [`decorrelate`] unnests the innermost dependent join first, as Neumann
//! and Kemper (2015) do. [`decorrelate_with`] can also unnest the outermost
//! one first, as Neumann (2025) does, materialise each domain as soon as it
//! is built, and compute a domain's attributes from the subquery's own where
//! the query declares them equal ([`Substitute`]):
//!
//! ```
//! # use cod::*;
//! # let students = scan("s", &["id"], vec![row![1], row![3]]);
//! # let exams = scan("e", &["sid"], vec![row![1], row![1]]);
//! # let count = group_by(select(exams, col("e.sid").eq(col("s.id"))), attrs(&[]), vec![("n", Agg::CountStar)]);
//! # let q = dep_join(students, count, Expr::always());
//! let top_down = decorrelate_with(&q, Order::TopDown, Materialise::Immediately, Substitute::Never);
//! assert_eq!(bag(&top_down), bag(&q));
//! assert_eq!(bag(&materialise(&decorrelate(&q))), bag(&q));
//! ```
//!
//! # Predicate subqueries and the mark join
//!
//! SQL's `IN` is three-valued: `2 IN (1, NULL)` is NULL, not `false`. A
//! semi join can only keep or drop a row, so it can't express `IN` inside
//! an expression. The mark join ([`mark_join`]) keeps every left row and
//! adds a marker attribute that is `true`, `false` or NULL.
//!
//! ```
//! # use cod::*;
//! # let students = scan("s", &["id", "name", "major"], vec![
//! #     row![1, "Ann", "CS"], row![2, "Bob", "Math"], row![3, "Cid", "CS"],
//! # ]);
//! // s.id IN (SELECT r.sid FROM r), where r holds 1 and NULL.
//! let r = scan("r", &["sid"], vec![row![1], row![Value::Null]]);
//! let q = mark_join(students, r, "m", col("s.id").eq(col("r.sid")));
//!
//! assert_eq!(show(&bag(&project(q, attrs(&["s.id", "m"])))), "\
//! [m: NULL, s.id: 2]
//! [m: NULL, s.id: 3]
//! [m: true, s.id: 1]
//! ");
//! ```
//!
//! # Modules
//!
//! - [`value`]: values, tuples and attribute sets.
//! - [`expr`]: scalar expressions, the predicates of selections and joins.
//! - [`rel`]: the [`Relation`] trait, and running and printing expressions.
//! - [`ops`]: the operators, including the dependent joins and the set
//!   operations.
//! - [`unnest`]: the rewrites that remove dependent joins.
//! - [`mod@eliminate_cross_join`]: the pass that turns a selection on a cross
//!   product into a join.

#![warn(missing_docs)]

pub mod eliminate_cross_join;
pub mod expr;
pub mod ops;
pub mod rel;
pub mod unnest;
pub mod value;

pub use eliminate_cross_join::eliminate_cross_join;
pub use expr::{col, lit, Expr};
pub use ops::*;
pub use rel::{bag, downcast, explain, explain_short, run, show, Rel, Relation};
pub use unnest::{
    contains_dependent_join, decorrelate, decorrelate_steps, decorrelate_with, materialise,
    push_down, Materialise, Order, Substitute,
};
pub use value::{attrs, Attr, Attrs, Tuple, Value};

/// Build a row of values: `row![1, "Ann", Value::Null]`.
#[macro_export]
macro_rules! row {
    ($($v:expr),* $(,)?) => {
        vec![$($crate::Value::from($v)),*]
    };
}

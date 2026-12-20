//! A toy relational algebra, for explaining correlated subquery unnesting.
//!
//! This crate models the algebra from Neumann and Kemper, *Unnesting
//! Arbitrary Queries* (BTW 2015), Neumann et al., *The Complete Story of
//! Joins (in HyPer)* (BTW 2017) and Neumann, *Improving Unnesting of Complex
//! Queries* (BTW 2025). It is written to be read, not to be fast.
//!
//! The model in one sentence: a relational expression is a generator of
//! tuples that may read some attributes (its free variables) from an
//! environment, and a dependent join is the only operator that fills that
//! environment.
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

pub mod expr;
pub mod ops;
pub mod rel;
pub mod unnest;
pub mod value;

pub use expr::{col, lit, Expr};
pub use ops::*;
pub use rel::{bag, downcast, explain, explain_short, run, show, Rel, Relation};
pub use unnest::{contains_dependent_join, decorrelate, push_down};
pub use value::{attrs, Attr, Attrs, Tuple, Value};

/// Build a row of values: `row![1, "Ann", Value::Null]`.
#[macro_export]
macro_rules! row {
    ($($v:expr),* $(,)?) => {
        vec![$($crate::Value::from($v)),*]
    };
}

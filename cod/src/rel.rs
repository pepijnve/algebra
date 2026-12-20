//! The core abstraction: a relational expression.
//!
//! A relational expression `T` is a generator of tuples. It knows
//!
//! * `A(T)`, the attributes it produces ([`Relation::attrs`]),
//! * `F(T)`, its free variables: attributes it reads but nothing below it
//!   produces ([`Relation::free`]),
//! * how to produce its tuples, given values for those free variables
//!   ([`Relation::eval`]).
//!
//! The `env` argument of `eval` is the whole trick. It carries the bindings
//! for `F(T)`. A closed query has `F(T) = ∅` and is evaluated in the empty
//! environment. A correlated subquery has free variables, and only a
//! dependent join can supply them: it evaluates its right side once per
//! left tuple, passing that tuple as the environment.

use crate::value::{Attrs, Tuple};
use std::any::Any;
use std::rc::Rc;

/// A relational expression, also called a table expression. Expressions are
/// trees of `Rc<dyn Relation>`.
pub trait Relation {
    /// `A(T)`: the attributes this expression produces.
    fn attrs(&self) -> Attrs;

    /// `F(T)`: attributes this expression reads that are not produced by
    /// its own inputs. They must be bound by `env` when evaluating.
    fn free(&self) -> Attrs;

    /// Produce the tuples, one at a time.
    ///
    /// `env` must bind at least `self.free()`. Each output tuple contains
    /// exactly `self.attrs()`; the environment is never copied into the
    /// output.
    fn eval(&self, env: &Tuple) -> Box<dyn Iterator<Item = Tuple>>;

    /// One line describing this node, e.g. `σ[s.id = e.sid]`. Only used by
    /// [`explain`].
    fn label(&self) -> String;

    /// The direct inputs of this node.
    fn inputs(&self) -> Vec<Rel>;

    /// Lets a rewrite ask "is this node a `Select`?" with
    /// [`downcast`]. Every operator implements it as `self`.
    fn as_any(&self) -> &dyn Any;
}

/// `downcast::<Select>(&rel)` returns the node if it is a `Select`.
/// This is how the rewrite rules in [`crate::unnest`] pattern-match.
pub fn downcast<T: 'static>(rel: &Rel) -> Option<&T> {
    rel.as_any().downcast_ref::<T>()
}

/// A shared, immutable relational expression.
pub type Rel = Rc<dyn Relation>;

/// Evaluate a closed expression (one with no free variables) to a bag of tuples.
pub fn run(rel: &Rel) -> Vec<Tuple> {
    assert!(
        rel.free().is_empty(),
        "cannot evaluate an expression with free variables {:?}; bind them with a dependent join",
        rel.free()
    );
    rel.eval(&Tuple::empty()).collect()
}

/// The result as a bag, in a canonical order, so that two bags can be
/// compared with `==`. Duplicates are kept: `{a, a, b} != {a, b}`.
pub fn bag(rel: &Rel) -> Vec<Tuple> {
    let mut rows = run(rel);
    rows.sort();
    rows
}

/// Print an expression as a tree, showing `A(T)` and `F(T)` for every node.
pub fn explain(rel: &Rel) -> String {
    let mut out = String::new();
    explain_into(rel, 0, &mut out);
    out
}

fn explain_into(rel: &Rel, depth: usize, out: &mut String) {
    let fmt_set = |s: Attrs| format!("{{{}}}", s.into_iter().collect::<Vec<_>>().join(", "));
    out.push_str(&format!(
        "{}{}    A={} F={}\n",
        "  ".repeat(depth),
        rel.label(),
        fmt_set(rel.attrs()),
        fmt_set(rel.free()),
    ));
    for input in rel.inputs() {
        explain_into(&input, depth + 1, out);
    }
}

/// Like [`explain`], but only shows `F(T)`, and only where it is not empty.
/// Easier to read for big expressions.
pub fn explain_short(rel: &Rel) -> String {
    fn go(rel: &Rel, depth: usize, out: &mut String) {
        let f = rel.free();
        let free = if f.is_empty() {
            String::new()
        } else {
            format!("    F={{{}}}", f.into_iter().collect::<Vec<_>>().join(", "))
        };
        out.push_str(&format!("{}{}{free}\n", "  ".repeat(depth), rel.label()));
        for input in rel.inputs() {
            go(&input, depth + 1, out);
        }
    }
    let mut out = String::new();
    go(rel, 0, &mut out);
    out
}

/// Render a bag of tuples as a small text table, for examples and docs.
pub fn show(rows: &[Tuple]) -> String {
    let mut out = String::new();
    for r in rows {
        out.push_str(&format!("{r}\n"));
    }
    out
}

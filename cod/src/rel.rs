//! Relational expressions, and running and printing them.
//!
//! A relational expression `T` is a generator of tuples. It knows
//!
//! * `A(T)`, the attributes it produces ([`Relation::attrs`]),
//! * `F(T)`, its free variables: attributes it reads but nothing below it
//!   produces ([`Relation::free`]),
//! * how to produce its tuples, given values for those free variables
//!   ([`Relation::eval`]).
//!
//! The `env` argument of `eval` carries the bindings for `F(T)`. A closed
//! query has `F(T) = ∅` and is evaluated in the empty environment. A
//! correlated subquery has free variables, and only a dependent join can
//! supply them: it evaluates its right side once per left tuple, passing
//! that tuple as the environment.

use crate::ops::{Domain, Materialised};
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

    /// One line describing this node, e.g. `σ[s.id = e.sid]`. Used by
    /// [`explain`], [`explain_short`] and panic messages.
    fn label(&self) -> String;

    /// This node as LaTeX in the book's notation, without its inputs, e.g.
    /// `\sigma_{\mathrm{s.id} = \mathrm{e.sid}}`.
    fn latex(&self) -> String;

    /// What this node does, in sentences, for a reader who doesn't know the
    /// notation, e.g. `Selection: keeps the rows of its input where s.id =
    /// e.sid is true.` It says what the operator does with its inputs, not
    /// what the result means in a query. A diagram shows it when the reader
    /// points at the node.
    fn describe(&self) -> String;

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
///
/// A [`Domain`] is printed as `domain#1`, with the same number wherever the
/// same node appears, and with its subtree each time, because it is evaluated
/// each time. A [`Materialised`] node is printed with its subtree where it
/// first appears, as `materialised#1`, and as a reference, `→ materialised#1`,
/// wherever it appears again. The numbers follow the order of first
/// appearance in the printed tree.
pub fn explain(rel: &Rel) -> String {
    let fmt_set = |s: Attrs| format!("{{{}}}", s.into_iter().collect::<Vec<_>>().join(", "));
    print_tree(rel, &|rel| {
        format!("    A={} F={}", fmt_set(rel.attrs()), fmt_set(rel.free()))
    })
}

/// Like [`explain`], but only shows `F(T)`, and only where it is not empty.
/// It is easier to read for large expressions.
pub fn explain_short(rel: &Rel) -> String {
    print_tree(rel, &|rel| {
        let f = rel.free();
        if f.is_empty() {
            String::new()
        } else {
            format!("    F={{{}}}", f.into_iter().collect::<Vec<_>>().join(", "))
        }
    })
}

/// One line per node, its label followed by `details(node)`, with domains
/// numbered by node and the subtree of each materialised node printed once.
fn print_tree(rel: &Rel, details: &dyn Fn(&Rel) -> String) -> String {
    struct Printer<'a> {
        details: &'a dyn Fn(&Rel) -> String,
        domains: Vec<Rel>,
        materialised: Vec<Rel>,
        out: String,
    }
    impl Printer<'_> {
        fn go(&mut self, rel: &Rel, depth: usize) {
            let indent = "  ".repeat(depth);
            let details = (self.details)(rel);
            let label = rel.label();
            if downcast::<Domain>(rel).is_some() {
                let n = match self.domains.iter().position(|d| Rc::ptr_eq(d, rel)) {
                    Some(i) => i + 1,
                    None => {
                        self.domains.push(rel.clone());
                        self.domains.len()
                    }
                };
                self.out
                    .push_str(&format!("{indent}{label}#{n}{details}\n"));
            } else if downcast::<Materialised>(rel).is_some() {
                if let Some(i) = self.materialised.iter().position(|m| Rc::ptr_eq(m, rel)) {
                    self.out
                        .push_str(&format!("{indent}→ {label}#{}{details}\n", i + 1));
                    return;
                }
                self.materialised.push(rel.clone());
                self.out.push_str(&format!(
                    "{indent}{label}#{}{details}\n",
                    self.materialised.len()
                ));
            } else {
                self.out.push_str(&format!("{indent}{label}{details}\n"));
            }
            for input in rel.inputs() {
                self.go(&input, depth + 1);
            }
        }
    }
    let mut printer = Printer {
        details,
        domains: Vec::new(),
        materialised: Vec::new(),
        out: String::new(),
    };
    printer.go(rel, 0);
    printer.out
}

/// Render a bag of tuples as a small text table, for examples and docs.
pub fn show(rows: &[Tuple]) -> String {
    let mut out = String::new();
    for r in rows {
        out.push_str(&format!("{r}\n"));
    }
    out
}

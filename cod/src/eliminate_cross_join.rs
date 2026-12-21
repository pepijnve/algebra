//! A pass that turns a selection on a cross product into a join, named after
//! DataFusion's optimizer rule `EliminateCrossJoin`.
//!
//! The rewrites in [`crate::unnest`] leave `σ_p(D × T)` wherever `D` meets a
//! subtree that doesn't read it, because they keep each selection where the
//! query has it. An engine doesn't compute that cross product: a later
//! optimizer pass moves the predicate into the join, and evaluates the join
//! with a hash table when the predicate is an equality. This pass does the
//! same for cod's plans, so that their row counts are the ones a join
//! produces.

use crate::expr::Expr;
use crate::ops::{join, select, Join, JoinKind, Select};
use crate::rel::{downcast, Rel};
use crate::unnest::with_inputs;
use crate::value::Value;
use std::collections::HashMap;
use std::rc::Rc;

/// Rewrite every `σ_p(A × B)` in `rel` to `σ_{p₂}(A ⋈_{p₁} B)`, where `p₁` are
/// the conjuncts of `p` that read an attribute of `A` and an attribute of
/// `B`, and `p₂` are the others. The selection goes away when `p₂` is empty,
/// and nothing changes when `p₁` is empty. The result has the same rows as
/// `rel`, because `A ⋈_{p₁} B` is `σ_{p₁}(A × B)`.
///
/// Only a selection directly on a cross product changes. The pass doesn't
/// move predicates into joins that already have one, or through other
/// operators, and doesn't change which inputs are joined.
///
/// A node that several places hold, such as a domain, is rewritten once, and
/// every place gets the same result.
pub fn eliminate_cross_join(rel: &Rel) -> Rel {
    // The rewritten node for each node, keyed by its address. The nodes stay
    // alive in `rel` while the pass runs.
    fn go(rel: &Rel, done: &mut HashMap<*const (), Rel>) -> Rel {
        let key = Rc::as_ptr(rel) as *const ();
        if let Some(r) = done.get(&key) {
            return r.clone();
        }
        let inputs = rel.inputs().iter().map(|i| go(i, done)).collect();
        let rebuilt = with_inputs(rel, inputs);
        let out = joined(&rebuilt).unwrap_or(rebuilt);
        done.insert(key, out.clone());
        out
    }
    go(rel, &mut HashMap::new())
}

/// `rel` as a join, if it is a selection on a cross product and some
/// conjunct of the selection reads both sides.
fn joined(rel: &Rel) -> Option<Rel> {
    let s = downcast::<Select>(rel)?;
    let j = downcast::<Join>(&s.input)?;
    let cross = j.kind == JoinKind::Inner
        && j.natural.is_empty()
        && matches!(j.pred, Expr::Lit(Value::Bool(true)));
    if !cross {
        return None;
    }
    let (left, right) = (j.left.attrs(), j.right.attrs());
    let (on_both, rest): (Vec<Expr>, Vec<Expr>) = conjuncts(&s.pred).into_iter().partition(|c| {
        let cols = c.cols();
        !cols.is_disjoint(&left) && !cols.is_disjoint(&right)
    });
    let pred = and_all(on_both)?;
    let joined = join(j.left.clone(), j.right.clone(), pred);
    Some(match and_all(rest) {
        Some(rest) => select(joined, rest),
        None => joined,
    })
}

/// The conjuncts of `e`: `a AND (b AND c)` gives `a`, `b` and `c`.
fn conjuncts(e: &Expr) -> Vec<Expr> {
    match e {
        Expr::And(a, b) => {
            let mut out = conjuncts(a);
            out.extend(conjuncts(b));
            out
        }
        e => vec![e.clone()],
    }
}

/// The conjunction of `es`, in order, or `None` if `es` is empty.
fn and_all(es: Vec<Expr>) -> Option<Expr> {
    es.into_iter().reduce(Expr::and)
}

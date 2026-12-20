//! Unnesting: rewriting dependent joins away.
//!
//! This is the bottom-up algorithm of Neumann and Kemper, *Unnesting
//! Arbitrary Queries* (BTW 2015). For every dependent join, innermost first:
//!
//! 1. **Simple unnesting** ([`pull_up_predicates`]). Many correlations are
//!    only a filter, like `where e.sid = s.id`. Lift those filters out of the
//!    right side into the join predicate. If nothing on the right reads the
//!    left side any more, the dependent join is a regular join.
//!
//! 2. **General unnesting** ([`push_down`]). Otherwise compute the domain of
//!    the free variables, `D = Π_set_{F(R) ∩ A(L)}(L)`, and rewrite
//!
//!    ```text
//!    L ⋈dep_p R   ≡   L ⋈_{p ∧ natural D} (D ⋈dep R)
//!    ```
//!
//!    Then push `D ⋈dep` down into `R`, one operator at a time, until it
//!    reaches subtrees that don't read `D`. There it becomes a plain cross
//!    product `D × T`.
//!
//! Naming: `D` keeps the names of the attributes it projects (`s.id`), so
//! `D ⋈dep R` produces `s.id` too, and the final join matches it against
//! `L`'s `s.id` by name, with IS semantics. That is the papers'
//! "natural join on D". The `natural` field on [`Join`] implements it.

use crate::expr::Expr;
use crate::ops::*;
use crate::rel::{downcast, Rel};
use crate::value::{Attrs, Value};

/// `a AND b`, dropping a literal `true` so expressions stay readable.
fn and_simplified(a: Expr, b: Expr) -> Expr {
    match a {
        Expr::Lit(Value::Bool(true)) => b,
        a => a.and(b),
    }
}

fn overlaps(a: &Attrs, b: &Attrs) -> bool {
    a.intersection(b).next().is_some()
}

/// Does `t` read any attribute that `d` produces? If not, `D ⋈dep T` is a
/// plain cross product.
fn depends_on(t: &Rel, d: &Attrs) -> bool {
    overlaps(&t.free(), d)
}

/// Does the expression still contain a dependent join anywhere?
pub fn contains_dependent_join(rel: &Rel) -> bool {
    downcast::<DependentJoin>(rel).is_some() || rel.inputs().iter().any(contains_dependent_join)
}

// ---------------------------------------------------------------------------
// The driver
// ---------------------------------------------------------------------------

/// Remove every dependent join from `rel`, innermost first.
pub fn decorrelate(rel: &Rel) -> Rel {
    let inputs: Vec<Rel> = rel.inputs().iter().map(decorrelate).collect();
    let rel = with_inputs(rel, inputs);
    match downcast::<DependentJoin>(&rel) {
        Some(dj) => unnest_dependent_join(dj),
        None => rel,
    }
}

/// Rewrite one dependent join whose inputs contain no dependent joins.
pub fn unnest_dependent_join(dj: &DependentJoin) -> Rel {
    let outer = dj.left.attrs();

    // 1. Simple unnesting: lift correlated filters into the join predicate.
    // A filter drops a row for which it is unknown. In a mark join's
    // predicate, an unknown makes the marker NULL instead, so there a lifted
    // filter must count unknown as false. The other kinds only keep rows for
    // which the predicate holds, which already treats unknown as false.
    let (right, lifted) = pull_up_predicates(&dj.right, &outer);
    let lifted = lifted.into_iter().map(|q| match dj.kind {
        JoinKind::Mark(_) => q.coalesce(Expr::Lit(Value::Bool(false))),
        _ => q,
    });
    let pred = lifted.fold(dj.pred.clone(), and_simplified);
    if !depends_on(&right, &outer) {
        return join_with(dj.kind.clone(), dj.left.clone(), right, pred, dj.natural.clone());
    }

    // 2. General unnesting: introduce D and push it down.
    let d_attrs: Attrs = right.free().intersection(&outer).cloned().collect();
    let d = set_project(dj.left.clone(), d_attrs.clone());
    let mut natural = dj.natural.clone();
    natural.extend(d_attrs);
    join_with(dj.kind.clone(), dj.left.clone(), push_down(&d, &right), pred, natural)
}

// ---------------------------------------------------------------------------
// Simple unnesting
// ---------------------------------------------------------------------------

/// Split `rel` into an expression without the filters that read `outer`, plus
/// those filters. Only looks through selections and inner joins, where
/// moving a filter up doesn't change the result.
pub fn pull_up_predicates(rel: &Rel, outer: &Attrs) -> (Rel, Vec<Expr>) {
    if let Some(s) = downcast::<Select>(rel) {
        let (input, mut lifted) = pull_up_predicates(&s.input, outer);
        if overlaps(&s.pred.cols(), outer) {
            lifted.push(s.pred.clone());
            return (input, lifted);
        }
        return (select(input, s.pred.clone()), lifted);
    }
    if let Some(j) = downcast::<Join>(rel) {
        if j.kind == JoinKind::Inner {
            let (left, mut lifted) = pull_up_predicates(&j.left, outer);
            let (right, more) = pull_up_predicates(&j.right, outer);
            lifted.extend(more);
            let mut pred = j.pred.clone();
            if overlaps(&pred.cols(), outer) {
                lifted.push(pred);
                pred = Expr::always();
            }
            return (join_with(JoinKind::Inner, left, right, pred, j.natural.clone()), lifted);
        }
    }
    (rel.clone(), vec![])
}

// ---------------------------------------------------------------------------
// General unnesting: the push-down rules
// ---------------------------------------------------------------------------

/// Return an expression equivalent to `D ⋈dep T`, with no dependent join on `D`.
///
/// `d` must be duplicate free (a set). Several rules below rely on that,
/// for example pushing `D` into both sides of a join: with duplicates in
/// `D`, the join would multiply them.
pub fn push_down(d: &Rel, t: &Rel) -> Rel {
    let da = d.attrs();

    // D ⋈dep T  ≡  D × T                          if F(T) ∩ A(D) = ∅
    if !depends_on(t, &da) {
        return join(d.clone(), t.clone(), Expr::always());
    }

    // D ⋈dep σ_p(T)  ≡  σ_p(D ⋈dep T)
    if let Some(s) = downcast::<Select>(t) {
        return select(push_down(d, &s.input), s.pred.clone());
    }

    // D ⋈dep ρ_n(T)  ≡  ρ_{n; keep A(D)}(D ⋈dep T)
    // D's attributes keep their names, so the join on D can still match them.
    if let Some(r) = downcast::<Rename>(t) {
        let mut keep = r.keep.clone();
        keep.extend(da.iter().cloned());
        return rename_keeping(push_down(d, &r.input), &r.name, keep);
    }

    // D ⋈dep χ_{a:e}(T)  ≡  χ_{a:e}(D ⋈dep T)
    if let Some(m) = downcast::<Map>(t) {
        return map(push_down(d, &m.input), &m.name, m.expr.clone());
    }

    // D ⋈dep Π_A(T)  ≡  Π_{A ∪ A(D)}(D ⋈dep T)       (bag or set alike)
    if let Some(p) = downcast::<Project>(t) {
        let mut a = p.attrs.clone();
        a.extend(da.iter().cloned());
        let input = push_down(d, &p.input);
        return if p.distinct { set_project(input, a) } else { project(input, a) };
    }

    if let Some(g) = downcast::<GroupBy>(t) {
        let input = push_down(d, &g.input);
        let mut group = g.group.clone();
        group.extend(da.iter().cloned());
        return if !g.group.is_empty() {
            // D ⋈dep Γ_{A; f}(T)  ≡  Γ_{A ∪ A(D); f}(D ⋈dep T)
            regroup(input, group, &g.aggs)
        } else {
            push_down_scalar_aggregate(d, input, &g.aggs)
        };
    }

    if let Some(j) = downcast::<Join>(t) {
        let (ld, rd) = (depends_on(&j.left, &da), depends_on(&j.right, &da));
        let both = || {
            // ... ≡ (D ⋈dep T1) ⋈_{p ∧ natural D} (D ⋈dep T2)
            let mut natural = j.natural.clone();
            natural.extend(da.iter().cloned());
            join_with(j.kind.clone(), push_down(d, &j.left), push_down(d, &j.right), j.pred.clone(), natural)
        };
        return match (&j.kind, ld, rd) {
            // D ⋈dep (T1 ⋈_p T2)  ≡  T1 ⋈_p (D ⋈dep T2)      if F(T1) ∩ A(D) = ∅
            (JoinKind::Inner, false, true) => {
                join_with(j.kind.clone(), j.left.clone(), push_down(d, &j.right), j.pred.clone(), j.natural.clone())
            }
            (JoinKind::Inner, true, true) => both(),
            // D ⋈dep (T1 ⋈_p T2)  ≡  (D ⋈dep T1) ⋈_p T2      if F(T2) ∩ A(D) = ∅
            // Same for ⋉, ▷ and ⟕. Their output is the left side, so D must
            // go left even when only the predicate reads it.
            (_, _, false) => {
                join_with(j.kind.clone(), push_down(d, &j.left), j.right.clone(), j.pred.clone(), j.natural.clone())
            }
            // For ⋉, ▷ and ⟕ a dependent right side needs D on both sides.
            (_, _, true) => both(),
        };
    }

    // D ⋈dep (T1 ∪ T2)  ≡  (D ⋈dep T1) ∪ (D ⋈dep T2), and the same for ∩ and ∖.
    // D goes into both sides even if only one reads it, so that both have
    // A(D) and every output tuple is matched within its own binding.
    if let Some(s) = downcast::<SetOp>(t) {
        return set_op(s.kind, push_down(d, &s.left), push_down(d, &s.right), s.distinct);
    }

    // Anything else (a dependent join that wasn't unnested first, or an
    // operator without a rule): leave the dependent join in place.
    dep_join(d.clone(), t.clone(), Expr::always())
}

fn regroup(input: Rel, group: Attrs, aggs: &[(String, Agg)]) -> Rel {
    let aggs = aggs.iter().map(|(n, f)| (n.as_str(), f.clone())).collect();
    group_by(input, group, aggs)
}

/// `D ⋈dep Γ_{∅; a:f}(T)`: an aggregate without `GROUP BY`.
///
/// `Γ_∅` returns one tuple even for an empty input, but grouping by `A(D)`
/// returns nothing for a binding with no input tuples. So bindings can go
/// missing: the classic "count bug". The fix is a left outer join from `D`,
/// then replacing the NULL padding with `f(∅)`, which is 0 for `count`:
///
/// ```text
/// Π_{A(D), a}( χ_{a: coalesce(a', f(∅))}( D ⟕_{natural D} Γ_{A(D); a':f}(D ⋈dep T) ) )
/// ```
fn push_down_scalar_aggregate(d: &Rel, pushed_input: Rel, aggs: &[(String, Agg)]) -> Rel {
    let da = d.attrs();
    let tmp = |n: &str| format!("{n}'");
    let tmp_aggs: Vec<(String, Agg)> = aggs.iter().map(|(n, f)| (tmp(n), f.clone())).collect();
    let grouped = regroup(pushed_input, da.clone(), &tmp_aggs);
    let mut rel = join_with(JoinKind::LeftOuter, d.clone(), grouped, Expr::always(), da.clone());
    let mut keep = da;
    for (n, f) in aggs {
        let padded = crate::expr::col(&tmp(n));
        let fixed = match f.empty_value() {
            Value::Null => padded, // NULL padding is already right
            v => padded.coalesce(Expr::Lit(v)),
        };
        rel = map(rel, n, fixed);
        keep.insert(n.clone());
    }
    project(rel, keep)
}

// ---------------------------------------------------------------------------
// Rebuilding a node with new inputs
// ---------------------------------------------------------------------------

/// The same operator as `rel`, on new inputs.
pub fn with_inputs(rel: &Rel, inputs: Vec<Rel>) -> Rel {
    let one = || inputs[0].clone();
    if downcast::<Scan>(rel).is_some() {
        rel.clone()
    } else if let Some(r) = downcast::<Rename>(rel) {
        rename_keeping(one(), &r.name, r.keep.clone())
    } else if let Some(s) = downcast::<Select>(rel) {
        select(one(), s.pred.clone())
    } else if let Some(m) = downcast::<Map>(rel) {
        map(one(), &m.name, m.expr.clone())
    } else if let Some(p) = downcast::<Project>(rel) {
        if p.distinct { set_project(one(), p.attrs.clone()) } else { project(one(), p.attrs.clone()) }
    } else if let Some(g) = downcast::<GroupBy>(rel) {
        regroup(one(), g.group.clone(), &g.aggs)
    } else if let Some(j) = downcast::<Join>(rel) {
        join_with(j.kind.clone(), inputs[0].clone(), inputs[1].clone(), j.pred.clone(), j.natural.clone())
    } else if let Some(s) = downcast::<SetOp>(rel) {
        set_op(s.kind, inputs[0].clone(), inputs[1].clone(), s.distinct)
    } else if let Some(j) = downcast::<DependentJoin>(rel) {
        dep_join_with(j.kind.clone(), inputs[0].clone(), inputs[1].clone(), j.pred.clone(), j.natural.clone())
    } else {
        panic!("with_inputs: unknown operator {}", rel.label())
    }
}

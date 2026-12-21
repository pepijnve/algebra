//! Unnesting: rewriting dependent joins away.
//!
//! [`decorrelate`] runs the bottom-up algorithm of Neumann and Kemper,
//! *Unnesting Arbitrary Queries* (BTW 2015). For every dependent join,
//! innermost first:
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
//!
//! # Two orders
//!
//! [`decorrelate_with`] can also unnest top-down, as Neumann, *Improving
//! Unnesting of Complex Queries* (BTW 2025) does ([`Order::TopDown`]). The
//! report *A Formalization of Top-Down Unnesting* (Neumann, 2024, §5)
//! shows that this is the same two steps, applied to the outermost dependent
//! join first, plus one more push-down rule. When `D` reaches an inner
//! dependent join, it goes into that join's left side only:
//!
//! ```text
//! D ⋈dep (T1 ⋈dep T2)   ≡   (D ⋈dep T1) ⋈dep T2        (2024, Lemma 4.18)
//! ```
//!
//! The inner join is then unnested with its own domain, computed from
//! `D ⋈dep T1`, which has the outer domain's attributes as well as its own.
//!
//! # Domains and materialisation
//!
//! Every `D` is a [`Domain`] node: a set projection, marked as a domain.
//! Two kinds of rule need `D` in two places: the count-bug fix for an
//! aggregate without `GROUP BY`, and a join or set operation whose two
//! sides both read `D`. Both places hold the same node, and the rewrites
//! rewrite it once for all of them. Each place still computes it, and
//! nesting multiplies the computations, because an inner domain contains
//! the outer one.
//!
//! [`materialise`] replaces a domain by one [`Materialised`] node, computed
//! once for every place that reads it. When that happens is a choice, [`Materialise`]:
//!
//! - **Afterwards**, once unnesting is done, as DuckDB does. Until then the
//!   rewrites may reshape a domain like any set projection: a later pass that
//!   pushes another `D` into it widens it to the pairs that occur together.
//! - **Immediately**, as soon as each domain is built. A later pass may no
//!   longer change a materialised domain's attributes, because the places
//!   that read it were built against them. It pushes the outer `D` inside,
//!   projects back to the domain's attributes, and joins `D` in again above
//!   it. That is correct because a domain may be any duplicate-free
//!   superset of the bindings it supplies (2024, Theorem 4.1). It pairs
//!   every binding of the outer `D` with all bindings of the inner one, not
//!   only with those that occur together: the cross product of two domains
//!   that the 2025 paper shows in §2.3.
//!
//! Only the bottom-up order meets a domain that a later pass has to change.
//! Top-down builds every domain from a left side that already has the outer
//! domain's attributes, so the two choices give the same plan once it is
//! materialised.
//!
//! The paper doesn't say why its engine keeps the inner domain's attributes.
//! Materialising each domain as soon as it is built is our hypothesis, which
//! [`Materialise::Immediately`] models.
//!
//! Simple unnesting is the same in both orders. Top-down meets an inner
//! level while it is still a dependent join, which [`pull_up_predicates`]
//! doesn't look through, so on some queries the top-down plan does more
//! work. The 2025 paper avoids that with substitution through equivalence
//! classes (§3.2), which `cod` doesn't implement.

use crate::expr::Expr;
use crate::ops::*;
use crate::rel::{downcast, Rel};
use crate::value::{Attrs, Value};
use std::collections::HashMap;
use std::rc::Rc;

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

/// The order in which nested dependent joins are unnested.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Innermost first: the 2015 algorithm. When an outer dependent join is
    /// unnested, the inner ones are regular joins already, and their domains
    /// still read the outer query's attributes.
    BottomUp,
    /// Outermost first: the 2025 algorithm. When the outer `D` reaches an
    /// inner dependent join, it goes into that join's left side only
    /// (2024, Lemma 4.18), and the inner join is unnested with a domain
    /// that has the outer domain's attributes too. No domain that is
    /// already built ever has to receive another `D`.
    TopDown,
}

/// When each domain `D` is materialised, so that it is computed once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Materialise {
    /// Leave every domain a [`Domain`] node. Copies of one domain are
    /// computed again wherever they appear, until [`materialise`] replaces
    /// them by one [`Materialised`] node once unnesting is done. This is the
    /// order DuckDB uses from version 2.0.
    ///
    /// When the push-down rules reach a domain node that reads the `D` being
    /// pushed, they widen it like any set projection:
    /// `D ⋈dep domain(Π_set_A(T))` becomes `domain(Π_set_{A ∪ A(D)}(D ⋈dep T))`.
    Afterwards,
    /// Materialise each domain as soon as it is built, as a
    /// [`Materialised`] node over the [`Domain`].
    ///
    /// When the push-down rules reach a materialised domain that reads the
    /// `D` being pushed, they may not change its attributes, because the
    /// places that read it were built against them. They push `D` inside it
    /// but keep its attributes, and join `D` in again above it:
    /// `D ⋈dep S` becomes `D × materialised(domain(Π_set_{A(S)}(D ⋈dep T)))`
    /// for `S = materialised(domain(Π_set_{A(S)}(T)))`. The domain then holds
    /// the bindings for every row of `D`, a superset of those for each one,
    /// and the cross product pairs every row of `D` with all of them. Only
    /// the bottom-up order reaches such a domain.
    Immediately,
}

/// Remove every dependent join from `rel`, innermost first, leaving the
/// domains to be materialised afterwards. The same as
/// `decorrelate_with(rel, Order::BottomUp, Materialise::Afterwards)`.
pub fn decorrelate(rel: &Rel) -> Rel {
    decorrelate_with(rel, Order::BottomUp, Materialise::Afterwards)
}

/// Remove every dependent join from `rel`, in the given order, materialising
/// each domain `D` when `materialise` says. Every combination gives an
/// expression with the same result as `rel`.
pub fn decorrelate_with(rel: &Rel, order: Order, materialise: Materialise) -> Rel {
    Unnester::new(order, materialise).decorrelate(rel)
}

/// Rewrite one dependent join whose inputs contain no dependent joins, as
/// [`decorrelate`] does.
pub fn unnest_dependent_join(dj: &DependentJoin) -> Rel {
    Unnester::new(Order::BottomUp, Materialise::Afterwards).unnest(dj)
}

/// Return an expression equivalent to `D ⋈dep T`, with no dependent join on
/// `D`.
///
/// `d` must be duplicate free (a set). Several rules rely on that,
/// for example pushing `D` into both sides of a join: with duplicates in
/// `D`, the join would multiply them.
///
/// The result has no dependent joins at all: those that `T` contains are
/// unnested too, as [`decorrelate`] does.
pub fn push_down(d: &Rel, t: &Rel) -> Rel {
    Unnester::new(Order::BottomUp, Materialise::Afterwards).push_down(d, t)
}

/// Replace every [`Domain`] by a [`Materialised`] node over it, one for every
/// place that holds the same domain node, so that each domain is computed
/// once. A domain that
/// is materialised already stays as it is.
///
/// Run it after unnesting: a materialised domain can no longer be widened,
/// so a later pass that pushes another `D` into it crosses the two domains
/// (see [`Materialise::Immediately`]).
pub fn materialise(rel: &Rel) -> Rel {
    // The materialised node for each domain node, keyed by its address. The
    // domain nodes stay alive in `rel` while the pass runs.
    type Done = HashMap<*const (), Rel>;
    fn go(rel: &Rel, done: &mut Done) -> Rel {
        if let Some(m) = downcast::<Materialised>(rel) {
            if downcast::<Domain>(&m.input).is_some() {
                return once(&m.input, done, |done| with_inputs(rel, vec![with_materialised_input(&m.input, done)]));
            }
        }
        if downcast::<Domain>(rel).is_some() {
            return once(rel, done, |done| materialised(with_materialised_input(rel, done)));
        }
        let inputs = rel.inputs().iter().map(|i| go(i, done)).collect();
        with_inputs(rel, inputs)
    }
    /// The domain node `d`, with the domains inside it materialised.
    fn with_materialised_input(d: &Rel, done: &mut Done) -> Rel {
        let inputs = d.inputs().iter().map(|i| go(i, done)).collect();
        with_inputs(d, inputs)
    }
    /// `make` the first time `domain` is reached, and its result after that.
    fn once(domain: &Rel, done: &mut Done, make: impl FnOnce(&mut Done) -> Rel) -> Rel {
        let key = node(domain);
        if let Some(m) = done.get(&key) {
            return m.clone();
        }
        let m = make(done);
        done.insert(key, m.clone());
        m
    }
    go(rel, &mut HashMap::new())
}

/// The same dependent join as `dj`, on a new left side.
fn with_left(dj: &DependentJoin, left: Rel) -> DependentJoin {
    DependentJoin {
        kind: dj.kind.clone(),
        left,
        right: dj.right.clone(),
        pred: dj.pred.clone(),
        natural: dj.natural.clone(),
    }
}

/// The address of the node `r` points to: its identity.
fn node(r: &Rel) -> *const () {
    Rc::as_ptr(r) as *const ()
}

/// Is `r` a node that several places may read: a domain or a materialised
/// node? The rewrites rewrite such a node once and give every place the
/// result.
fn is_read_by_several(r: &Rel) -> bool {
    downcast::<Domain>(r).is_some() || downcast::<Materialised>(r).is_some()
}

/// One run of the rewrites. It remembers what it did to each domain and
/// materialised node, so that one reached from several parents is rewritten
/// once and every parent gets the same result. The memos keep the original
/// nodes alive, so that an address can't be reused by a different node while
/// the run lasts.
struct Unnester {
    order: Order,
    materialise: Materialise,
    /// `decorrelate(S)` for each domain or materialised node `S`.
    decorrelated: HashMap<*const (), (Rel, Rel)>,
    /// `push_down(D, S)` for each domain or materialised node `S` and pushed
    /// domain `D`.
    pushed: HashMap<(*const (), *const ()), (Rel, Rel, Rel)>,
}

impl Unnester {
    fn new(order: Order, materialise: Materialise) -> Unnester {
        Unnester { order, materialise, decorrelated: HashMap::new(), pushed: HashMap::new() }
    }

    fn decorrelate(&mut self, rel: &Rel) -> Rel {
        let memoised = is_read_by_several(rel);
        if memoised {
            if let Some((_, done)) = self.decorrelated.get(&node(rel)) {
                return done.clone();
            }
        }
        let done = match (self.order, downcast::<DependentJoin>(rel)) {
            // Outermost first: D is computed from the left side, so only that
            // has to be free of dependent joins. Unnesting the join pushes D
            // into the right side, which unnests the dependent joins there.
            (Order::TopDown, Some(dj)) => {
                let left = self.decorrelate(&dj.left);
                self.unnest(&with_left(dj, left))
            }
            // Innermost first: the inputs, then this node.
            _ => {
                let inputs: Vec<Rel> = rel.inputs().iter().map(|i| self.decorrelate(i)).collect();
                let rebuilt = with_inputs(rel, inputs);
                match downcast::<DependentJoin>(&rebuilt) {
                    Some(dj) => self.unnest(dj),
                    None => rebuilt,
                }
            }
        };
        if memoised {
            self.decorrelated.insert(node(rel), (rel.clone(), done.clone()));
        }
        done
    }

    fn unnest(&mut self, dj: &DependentJoin) -> Rel {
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
            // Top-down, the right side may still contain dependent joins.
            let right = self.decorrelate(&right);
            return join_with(dj.kind.clone(), dj.left.clone(), right, pred, dj.natural.clone());
        }

        // 2. General unnesting: introduce D and push it down.
        let d_attrs: Attrs = right.free().intersection(&outer).cloned().collect();
        let d = self.domain_of(&dj.left, d_attrs.clone());
        let mut natural = dj.natural.clone();
        natural.extend(d_attrs);
        join_with(dj.kind.clone(), dj.left.clone(), self.push_down(&d, &right), pred, natural)
    }

    /// `D = Π_set_A(left)`, materialised now or later.
    fn domain_of(&self, left: &Rel, attrs: Attrs) -> Rel {
        let d = domain(set_project(left.clone(), attrs));
        match self.materialise {
            Materialise::Afterwards => d,
            Materialise::Immediately => materialised(d),
        }
    }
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

impl Unnester {
    /// See [`push_down`].
    fn push_down(&mut self, d: &Rel, t: &Rel) -> Rel {
        let da = d.attrs();

        // D ⋈dep T  ≡  D × T                          if F(T) ∩ A(D) = ∅
        // Top-down, T may still contain dependent joins that don't read D.
        if !depends_on(t, &da) {
            return join(d.clone(), self.decorrelate(t), Expr::always());
        }

        // D ⋈dep σ_p(T)  ≡  σ_p(D ⋈dep T)
        if let Some(s) = downcast::<Select>(t) {
            return select(self.push_down(d, &s.input), s.pred.clone());
        }

        // D ⋈dep ρ_n(T)  ≡  ρ_{n; keep A(D)}(D ⋈dep T)
        // D's attributes keep their names, so the join on D can still match them.
        if let Some(r) = downcast::<Rename>(t) {
            let mut keep = r.keep.clone();
            keep.extend(da.iter().cloned());
            return rename_keeping(self.push_down(d, &r.input), &r.name, keep);
        }

        // D ⋈dep χ_{a:e}(T)  ≡  χ_{a:e}(D ⋈dep T)
        if let Some(m) = downcast::<Map>(t) {
            return map(self.push_down(d, &m.input), &m.name, m.expr.clone());
        }

        // D ⋈dep Π_A(T)  ≡  Π_{A ∪ A(D)}(D ⋈dep T)       (bag or set alike)
        if let Some(p) = downcast::<Project>(t) {
            let mut a = p.attrs.clone();
            a.extend(da.iter().cloned());
            let input = self.push_down(d, &p.input);
            return if p.distinct { set_project(input, a) } else { project(input, a) };
        }

        if let Some(g) = downcast::<GroupBy>(t) {
            let input = self.push_down(d, &g.input);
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
            let both = |this: &mut Self| {
                // ... ≡ (D ⋈dep T1) ⋈_{p ∧ natural D} (D ⋈dep T2)
                let mut natural = j.natural.clone();
                natural.extend(da.iter().cloned());
                join_with(j.kind.clone(), this.push_down(d, &j.left), this.push_down(d, &j.right), j.pred.clone(), natural)
            };
            return match (&j.kind, ld, rd) {
                // D ⋈dep (T1 ⋈_p T2)  ≡  T1 ⋈_p (D ⋈dep T2)      if F(T1) ∩ A(D) = ∅
                (JoinKind::Inner, false, true) => {
                    join_with(j.kind.clone(), j.left.clone(), self.push_down(d, &j.right), j.pred.clone(), j.natural.clone())
                }
                (JoinKind::Inner, true, true) => both(self),
                // D ⋈dep (T1 ⋈_p T2)  ≡  (D ⋈dep T1) ⋈_p T2      if F(T2) ∩ A(D) = ∅
                // Same for ⋉, ▷ and ⟕. Their output is the left side, so D must
                // go left even when only the predicate reads it.
                (_, _, false) => {
                    join_with(j.kind.clone(), self.push_down(d, &j.left), j.right.clone(), j.pred.clone(), j.natural.clone())
                }
                // For ⋉, ▷ and ⟕ a dependent right side needs D on both sides.
                (_, _, true) => both(self),
            };
        }

        // D ⋈dep (T1 ∪ T2)  ≡  (D ⋈dep T1) ∪ (D ⋈dep T2), and the same for ∩ and ∖.
        // D goes into both sides even if only one reads it, so that both have
        // A(D) and every output tuple is matched within its own binding.
        if let Some(s) = downcast::<SetOp>(t) {
            return set_op(s.kind, self.push_down(d, &s.left), self.push_down(d, &s.right), s.distinct);
        }

        // D ⋈dep (T1 ⋈dep_p T2)  ≡  (D ⋈dep T1) ⋈dep_p T2      (2024, Lemma 4.18)
        // D goes into the left side only. The inner dependent join is then
        // unnested with its own domain, computed from D ⋈dep T1, which has
        // D's attributes as well as T1's.
        if let Some(dj) = downcast::<DependentJoin>(t) {
            let left = self.push_down(d, &dj.left);
            return self.unnest(&with_left(dj, left));
        }

        // D ⋈dep domain(Π_set_A(T))  ≡  domain(Π_set_{A ∪ A(D)}(D ⋈dep T))
        // The projection rule, once for every place that reads the domain.
        if let Some(dom) = downcast::<Domain>(t) {
            let input = dom.input.clone();
            return self.push_down_once(d, t, |this| domain(this.push_down(d, &input)));
        }

        // D ⋈dep S  ≡  D × materialised(domain(Π_set_{A(S)}(D ⋈dep T)))
        //   for S = materialised(domain(Π_set_{A(S)}(T))), where S is used as a domain.
        if let Some(m) = downcast::<Materialised>(t) {
            if let Some(dom) = downcast::<Domain>(&m.input) {
                let projection = downcast::<Project>(&dom.input).expect("a domain is a Π_set");
                let (input, attrs) = (projection.input.clone(), projection.attrs.clone());
                return self.push_down_once(d, t, |this| {
                    let pushed = domain(set_project(this.push_down(d, &input), attrs));
                    join(d.clone(), materialised(pushed), Expr::always())
                });
            }
        }

        // Anything else (an operator without a rule): leave the dependent
        // join in place.
        dep_join(d.clone(), t.clone(), Expr::always())
    }

    /// `rewrite`, which must compute `push_down(d, s)`, run once for each `s`
    /// and `d`. Every place that reads `s` gets the same result.
    fn push_down_once(&mut self, d: &Rel, s: &Rel, rewrite: impl FnOnce(&mut Self) -> Rel) -> Rel {
        let key = (node(s), node(d));
        if let Some((_, _, done)) = self.pushed.get(&key) {
            return done.clone();
        }
        let done = rewrite(self);
        self.pushed.insert(key, (s.clone(), d.clone(), done.clone()));
        done
    }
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
///
/// Returns `rel` itself when every input is the one it already has, so that
/// a rewrite that changes nothing below a [`Domain`] keeps it one node.
/// A rewrite that does change the input of a domain must call this once for
/// that node and give the result to every parent.
pub fn with_inputs(rel: &Rel, inputs: Vec<Rel>) -> Rel {
    let unchanged = rel.inputs().iter().zip(&inputs).all(|(old, new)| Rc::ptr_eq(old, new));
    if unchanged {
        return rel.clone();
    }
    let one = || inputs[0].clone();
    if let Some(r) = downcast::<Rename>(rel) {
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
    } else if downcast::<Domain>(rel).is_some() {
        domain(one())
    } else if downcast::<Materialised>(rel).is_some() {
        materialised(one())
    } else {
        panic!("with_inputs: unknown operator {}", rel.label())
    }
}

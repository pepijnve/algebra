//! Simple unnesting (Section 3.1 of the 2015 paper, Section 2.2 of 2025).
//!
//! Two identities, each checked by evaluating both sides on small tables
//! that include duplicates and NULLs.
//!
//! 1. The trivial case. If the right side doesn't read anything from the
//!    left side, the dependent join is a regular join:
//!
//!        L ⋈dep_p R  ≡  L ⋈_p R      if A(L) ∩ F(R) = ∅
//!
//! 2. Predicate pull-up. If the only correlation is a filter, move it from
//!    inside the right side into the join predicate. Afterwards case 1
//!    applies:
//!
//!        L ⋈dep_p σ_q(R)  ≡  L ⋈_{p ∧ q} R      if A(L) ∩ F(R) = ∅
//!
//!    The same holds for every join kind (semi, anti, left outer...).

mod common;
use cod::*;
use common::*;

fn disjoint(a: &Attrs, b: &Attrs) -> bool {
    a.intersection(b).next().is_none()
}

// --- 1. Uncorrelated dependent join --------------------------------------

#[test]
fn uncorrelated_dependent_join_is_a_regular_join() {
    let l = students();
    let r = select(exams(), col("e.grade").lt(lit(3))); // no outer references
    assert!(
        disjoint(&l.attrs(), &r.free()),
        "precondition: A(L) ∩ F(R) = ∅"
    );

    let pred = col("s.id").eq(col("e.sid"));
    let lhs = dep_join(l.clone(), r.clone(), pred.clone());
    let rhs = join(l, r, pred);
    assert_equivalent(&lhs, &rhs);
}

// --- 2. Predicate pull-up ---------------------------------------------------

/// TPC-H Q21's fragment, from the 2015 paper:
///
/// ```sql
/// select ... from lineitem l1 ...
/// where exists (select * from lineitem l2
///               where l2.l_orderkey = l1.l_orderkey)
/// ```
///
/// Canonical translation: `l1 ⋉dep σ_{l1.okey = l2.okey}(l2)`
/// Unnested:              `l1 ⋉_{l1.okey = l2.okey} l2`
#[test]
fn exists_subquery_semi_join() {
    let l1 = lineitem("l1");
    let l2 = lineitem("l2");
    let q = col("l1.okey").eq(col("l2.okey"));

    let lhs = dep_semi_join(l1.clone(), select(l2.clone(), q.clone()), Expr::always());
    assert_eq!(
        lhs.inputs()[1].free(),
        attrs(&["l1.okey"]),
        "the subquery is correlated"
    );

    assert!(
        disjoint(&l1.attrs(), &l2.free()),
        "precondition after pull-up"
    );
    let rhs = semi_join(l1, l2, q);
    assert!(
        rhs.inputs().iter().all(|i| i.free().is_empty()),
        "no correlation left"
    );

    assert_equivalent(&lhs, &rhs);
    // With bag semantics, the duplicate okey = 30 row survives; the NULL row
    // does not, on either side, because SQL `=` never matches NULL.
    assert_eq!(run(&lhs).len(), 5);
}

/// Same with NOT EXISTS: an anti join.
#[test]
fn not_exists_subquery_anti_join() {
    let q = || col("s.id").eq(col("e.sid"));
    let lhs = dep_anti_join(students(), select(exams(), q()), Expr::always());
    let rhs = anti_join(students(), exams(), q());
    assert_equivalent(&lhs, &rhs);
}

/// An inner dependent join with a correlated filter, e.g. a lateral join:
///
/// ```sql
/// select * from students s,
///        lateral (select * from exams e where e.sid = s.id)
/// ```
#[test]
fn lateral_inner_join() {
    let lhs = dep_join(
        students(),
        select(exams(), col("s.id").eq(col("e.sid"))),
        Expr::always(),
    );
    let rhs = join(students(), exams(), col("s.id").eq(col("e.sid")));
    assert_equivalent(&lhs, &rhs);
}

/// The pulled-up predicate is AND-ed with whatever the join already had.
#[test]
fn pull_up_combines_with_an_existing_join_predicate() {
    let p = col("e.grade").lt(lit(3));
    let q = col("s.id").eq(col("e.sid"));
    let lhs = dep_join(students(), select(exams(), q.clone()), p.clone());
    let rhs = join(students(), exams(), p.and(q));
    assert_equivalent(&lhs, &rhs);
}

/// Left outer join: the subquery's filter must go into the join predicate,
/// not above the join. Putting it above would drop the NULL-padded rows.
#[test]
fn pull_up_into_a_left_outer_join() {
    let q = || col("s.id").eq(col("e.sid"));
    let lhs = dep_left_outer_join(students(), select(exams(), q()), Expr::always());
    let rhs = left_outer_join(students(), exams(), q());
    assert_equivalent(&lhs, &rhs);

    let incorrect = select(left_outer_join(students(), exams(), Expr::always()), q());
    assert_ne!(bag(&lhs), bag(&incorrect));
}

/// Replacing the dependent join with a regular join, without pulling the
/// predicate up, leaves a free variable, so the expression can't be
/// evaluated.
#[test]
#[should_panic(expected = "free variables")]
fn a_regular_join_cannot_evaluate_a_correlated_subquery() {
    let bad = semi_join(
        lineitem("l1"),
        select(lineitem("l2"), col("l1.okey").eq(col("l2.okey"))),
        Expr::always(),
    );
    run(&bad);
}

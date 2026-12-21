//! The pass that turns a selection on a cross product into a join. Its use
//! on decorrelated plans is tested in `unnesting.rs`.

mod common;
use cod::*;
use common::*;

/// The selection and join that `rel` consists of: `σ_p(A ⋈_q B)` gives the
/// attributes `p` reads and those `q` reads, and `A ⋈_q B` gives no
/// selection.
fn shape(rel: &Rel) -> (Option<Attrs>, Attrs) {
    let (selected, input) = match downcast::<Select>(rel) {
        Some(s) => (Some(s.pred.cols()), s.input.clone()),
        None => (None, rel.clone()),
    };
    let j = downcast::<Join>(&input).expect("a join below the selection");
    (selected, j.pred.cols())
}

#[test]
fn a_selection_on_a_cross_product_becomes_a_join() {
    let q = select(
        join(students(), exams(), Expr::always()),
        col("s.id").eq(col("e.sid")),
    );
    let out = eliminate_cross_join(&q);
    assert_equivalent(&q, &out);
    assert_eq!(shape(&out), (None, attrs(&["e.sid", "s.id"])));
}

#[test]
fn conjuncts_that_read_one_side_stay_in_the_selection() {
    let q = select(
        join(students(), exams(), Expr::always()),
        col("s.id")
            .eq(col("e.sid"))
            .and(col("e.grade").lt(lit(3)))
            .and(col("s.major").eq(col("e.course"))),
    );
    let out = eliminate_cross_join(&q);
    assert_equivalent(&q, &out);
    assert_eq!(
        shape(&out),
        (
            Some(attrs(&["e.grade"])),
            attrs(&["e.course", "e.sid", "s.id", "s.major"])
        )
    );
}

#[test]
fn a_selection_that_reads_one_side_stays_on_the_cross_product() {
    let q = select(
        join(students(), exams(), Expr::always()),
        col("e.grade").lt(lit(3)),
    );
    let out = eliminate_cross_join(&q);
    assert_equivalent(&q, &out);
    assert_eq!(shape(&out), (Some(attrs(&["e.grade"])), attrs(&[])));
}

/// A selection on a join that already has a predicate stays where it is.
#[test]
fn a_selection_on_a_join_stays() {
    let q = select(
        join(students(), exams(), col("s.id").eq(col("e.sid"))),
        col("s.major").eq(col("e.course")),
    );
    let out = eliminate_cross_join(&q);
    assert_equivalent(&q, &out);
    assert_eq!(
        shape(&out),
        (
            Some(attrs(&["e.course", "s.major"])),
            attrs(&["e.sid", "s.id"])
        )
    );
}

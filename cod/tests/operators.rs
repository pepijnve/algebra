//! The basic operators, and the A(T) / F(T) bookkeeping.

mod common;
use common::*;
use cod::*;

#[test]
fn scan_produces_qualified_attributes_and_has_no_free_variables() {
    let s = students();
    assert_eq!(s.attrs(), attrs(&["s.id", "s.major", "s.name"]));
    assert!(s.free().is_empty());
    assert_eq!(run(&s).len(), 4);
}

#[test]
fn selection_on_own_attributes_is_closed() {
    let q = select(exams(), col("e.grade").lt(lit(3)));
    assert!(q.free().is_empty());
    assert_eq!(run(&q).len(), 3);
}

#[test]
fn selection_on_an_outer_attribute_makes_it_free() {
    // The papers' example: F(σ_{L.x<R.y}(R)) = {L.x}.
    let r = scan("r", &["y"], vec![row![1], row![5]]);
    let q = select(r, col("l.x").lt(col("r.y")));
    assert_eq!(q.free(), attrs(&["l.x"]));
}

#[test]
#[should_panic(expected = "free variables")]
fn an_expression_with_free_variables_cannot_be_run() {
    let r = scan("r", &["y"], vec![row![1]]);
    run(&select(r, col("l.x").lt(col("r.y"))));
}

#[test]
fn a_dependent_join_binds_the_free_variables_of_its_right_side() {
    let l = scan("l", &["x"], vec![row![0], row![3]]);
    let r = scan("r", &["y"], vec![row![1], row![5]]);
    let q = dep_join(l, select(r, col("l.x").lt(col("r.y"))), Expr::always());
    assert!(q.free().is_empty());
    // l.x = 0 matches 1 and 5; l.x = 3 matches 5.
    assert_eq!(run(&q).len(), 3);
}

#[test]
fn a_regular_join_does_not_bind_anything() {
    // Same expression with ⋈ instead of ⋈dep: l.x is still free.
    let l = scan("l", &["x"], vec![row![0]]);
    let r = scan("r", &["y"], vec![row![1]]);
    let q = join(l, select(r, col("l.x").lt(col("r.y"))), Expr::always());
    assert_eq!(q.free(), attrs(&["l.x"]));
}

#[test]
fn projection_keeps_duplicates_and_set_projection_removes_them() {
    let bag_p = project(exams(), attrs(&["e.sid"]));
    let set_p = set_project(exams(), attrs(&["e.sid"]));
    let sids = |rows| bag(&scan("e", &["sid"], rows));
    assert_eq!(bag(&bag_p), sids(vec![row![1], row![1], row![1], row![2], row![2], row![Value::Null]]));
    assert_eq!(bag(&set_p), sids(vec![row![1], row![2], row![Value::Null]]));
}

#[test]
fn not_equivalent_returns_the_copies_each_side_has_extra() {
    let bag_p = project(exams(), attrs(&["e.sid"])); // 1, 1, 1, 2, 2, NULL
    let set_p = set_project(exams(), attrs(&["e.sid"])); // 1, 2, NULL
    let sids = |rows| bag(&scan("e", &["sid"], rows));
    assert_eq!(
        assert_not_equivalent(&bag_p, &set_p),
        BagDifference { only_lhs: sids(vec![row![1], row![1], row![2]]), only_rhs: vec![] }
    );
    assert_eq!(
        assert_not_equivalent(&set_p, &bag_p),
        BagDifference { only_lhs: vec![], only_rhs: sids(vec![row![1], row![1], row![2]]) }
    );
}

#[test]
#[should_panic(expected = "both sides return the same bag")]
fn not_equivalent_fails_on_equal_bags() {
    assert_not_equivalent(&exams(), &exams_table().rename("e"));
}

#[test]
fn set_projection_treats_nulls_as_equal() {
    let t = scan("t", &["a"], vec![row![Value::Null], row![Value::Null], row![1]]);
    assert_eq!(run(&set_project(t, attrs(&["t.a"]))).len(), 2);
}

#[test]
fn sql_equality_never_matches_null_but_is_not_distinct_does() {
    let t = Tuple::empty();
    let null = || lit(Value::Null);
    assert_eq!(null().eq(null()).eval(&t), Value::Null);
    assert!(!null().eq(null()).holds(&t));
    assert!(null().is_not_distinct(null()).holds(&t));
    assert!(!null().is_not_distinct(lit(1)).holds(&t));
}

#[test]
fn join_kinds() {
    let on = || col("s.id").eq(col("e.sid"));
    // Inner: Ann has 3 exams, Bob 2. Cid and Dee (NULL id) have none.
    assert_eq!(run(&join(students(), exams(), on())).len(), 5);
    // Semi: Ann and Bob, once each.
    assert_eq!(run(&semi_join(students(), exams(), on())).len(), 2);
    // Anti: Cid and Dee. NULL = NULL is not a match under SQL `=`.
    assert_eq!(run(&anti_join(students(), exams(), on())).len(), 2);
    // Left outer: 5 matches plus Cid and Dee padded with NULLs.
    let lo = run(&left_outer_join(students(), exams(), on()));
    assert_eq!(lo.len(), 7);
    assert!(lo.iter().all(|t| t.attrs().len() == 6)); // 3 student + 3 exam attributes
}

#[test]
fn explain_shows_attributes_and_free_variables() {
    let q = dep_join(
        students(),
        select(exams(), col("s.id").eq(col("e.sid"))),
        Expr::always(),
    );
    let text = explain(&q);
    println!("{text}");
    assert!(text.contains("σ[s.id = e.sid]"));
    assert!(text.contains("F={s.id}"));
}

/// `(SELECT e.grade FROM exams e WHERE e.sid = s.id AND e.course = c)` as a
/// single join, keeping each student's name and that grade.
fn grade_in(course: &str) -> Rel {
    let on = col("s.id").eq(col("e.sid")).and(col("e.course").eq(lit(course)));
    project(single_join(students(), exams(), on), attrs(&["s.name", "e.grade"]))
}

/// Rows of (s.name, e.grade), sorted like `bag`.
fn name_grades(rows: &[(&str, Value)]) -> Vec<Tuple> {
    let mut out: Vec<Tuple> = rows
        .iter()
        .map(|(n, g)| {
            Tuple([("s.name".to_string(), Value::from(*n)), ("e.grade".to_string(), g.clone())].into())
        })
        .collect();
    out.sort();
    out
}

#[test]
fn single_join_pads_a_student_without_a_match_with_nulls() {
    // Only Bob took AI. The AI exam with a NULL sid matches nobody.
    assert_eq!(
        bag(&grade_in("AI")),
        name_grades(&[("Ann", Value::Null), ("Bob", Value::Int(5)), ("Cid", Value::Null), ("Dee", Value::Null)])
    );
}

#[test]
#[should_panic(expected = "has 2 matches")]
fn single_join_fails_when_a_student_has_two_matches() {
    // Ann took DB twice, so "her DB grade" is not a single value.
    bag(&grade_in("DB"));
}

#[test]
fn explain_shows_the_single_join() {
    let text = explain(&grade_in("AI"));
    assert!(text.contains("⟕¹[(s.id = e.sid AND e.course = 'AI')]"), "{text}");
}

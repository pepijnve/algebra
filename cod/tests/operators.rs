//! The basic operators, and the A(T) / F(T) bookkeeping.

mod common;
use cod::*;
use common::*;

#[test]
fn scan_produces_qualified_attributes_and_has_no_free_variables() {
    let s = students();
    assert_eq!(s.attrs(), attrs(&["s.id", "s.major", "s.name"]));
    assert!(s.free().is_empty());
    assert_eq!(run(&s).len(), 4);
}

#[test]
fn selection_on_own_attributes_is_closed() {
    let q = select(exams(), col("e.grade").ge(lit(8)));
    assert!(q.free().is_empty());
    assert_eq!(run(&q).len(), 2);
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
    assert_eq!(
        bag(&bag_p),
        sids(vec![
            row![1],
            row![1],
            row![1],
            row![2],
            row![2],
            row![Value::Null]
        ])
    );
    assert_eq!(bag(&set_p), sids(vec![row![1], row![2], row![Value::Null]]));
}

#[test]
fn not_equivalent_returns_the_copies_each_side_has_extra() {
    let bag_p = project(exams(), attrs(&["e.sid"])); // 1, 1, 1, 2, 2, NULL
    let set_p = set_project(exams(), attrs(&["e.sid"])); // 1, 2, NULL
    let sids = |rows| bag(&scan("e", &["sid"], rows));
    assert_eq!(
        assert_not_equivalent(&bag_p, &set_p),
        BagDifference {
            only_lhs: sids(vec![row![1], row![1], row![2]]),
            only_rhs: vec![]
        }
    );
    assert_eq!(
        assert_not_equivalent(&set_p, &bag_p),
        BagDifference {
            only_lhs: vec![],
            only_rhs: sids(vec![row![1], row![1], row![2]])
        }
    );
}

#[test]
#[should_panic(expected = "both sides return the same bag")]
fn not_equivalent_fails_on_equal_bags() {
    assert_not_equivalent(&exams(), &exams_table().rename("e"));
}

#[test]
fn set_projection_treats_nulls_as_equal() {
    let t = scan(
        "t",
        &["a"],
        vec![row![Value::Null], row![Value::Null], row![1]],
    );
    assert_eq!(run(&set_project(t, attrs(&["t.a"]))).len(), 2);
}

/// An attribute of the row shadows an attribute of the environment with the
/// same name.
#[test]
fn a_row_attribute_shadows_the_environment() {
    let env = Tuple([("e.sid".into(), Value::Int(2))].into_iter().collect());
    let ann = select(exams(), col("e.sid").eq(lit(1)));
    assert_eq!(ann.eval(&env).count(), 3);
}

#[test]
fn sql_equality_never_matches_null_but_is_not_distinct_does() {
    let t = Tuple::empty();
    let null = || lit(Value::Null);
    assert_eq!(null().eq(null()).eval(&t, &t), Value::Null);
    assert!(!null().eq(null()).holds(&t, &t));
    assert!(null().is_not_distinct(null()).holds(&t, &t));
    assert!(!null().is_not_distinct(lit(1)).holds(&t, &t));
}

#[test]
fn comparisons_follow_sql_and_are_null_with_a_null_side() {
    let t = Tuple::empty();
    type Op = fn(Expr, Expr) -> Expr;
    let cmp = |op: Op, a: i64, b: i64| op(lit(a), lit(b)).eval(&t, &t);
    // (operator, 1 vs 2, 2 vs 2, 2 vs 1)
    let cases: [(Op, [bool; 3]); 6] = [
        (Expr::eq, [false, true, false]),
        (Expr::ne, [true, false, true]),
        (Expr::lt, [true, false, false]),
        (Expr::le, [true, true, false]),
        (Expr::gt, [false, false, true]),
        (Expr::ge, [false, true, true]),
    ];
    for (op, expected) in cases {
        let actual = [cmp(op, 1, 2), cmp(op, 2, 2), cmp(op, 2, 1)];
        assert_eq!(actual, expected.map(Value::Bool), "{}", op(lit(1), lit(2)));
        assert_eq!(op(lit(Value::Null), lit(1)).eval(&t, &t), Value::Null);
        assert_eq!(op(lit(1), lit(Value::Null)).eval(&t, &t), Value::Null);
    }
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
    assert!(lo.iter().all(|t| t.attrs().len() == 7)); // 3 student + 4 exam attributes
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
    let on = col("s.id")
        .eq(col("e.sid"))
        .and(col("e.course").eq(lit(course)));
    project(
        single_join(students(), exams(), on),
        attrs(&["s.name", "e.grade"]),
    )
}

/// Rows of `s.name` and one more attribute, sorted like `bag`.
fn names_with(attr: &str, rows: &[(&str, Value)]) -> Vec<Tuple> {
    let mut out: Vec<Tuple> = rows
        .iter()
        .map(|(n, v)| {
            Tuple(
                [
                    ("s.name".to_string(), Value::from(*n)),
                    (attr.to_string(), v.clone()),
                ]
                .into(),
            )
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
        names_with(
            "e.grade",
            &[
                ("Ann", Value::Null),
                ("Bob", Value::Int(4)),
                ("Cid", Value::Null),
                ("Dee", Value::Null)
            ]
        )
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
    assert!(
        text.contains("⟕¹[(s.id = e.sid AND e.course = 'AI')]"),
        "{text}"
    );
}

/// `s.id = ANY (SELECT e.sid FROM exams e WHERE e.course = c) AS took` as a
/// mark join, keeping each student's name and the marker.
fn took(course: &str) -> Rel {
    let in_course = select(exams(), col("e.course").eq(lit(course)));
    project(
        mark_join(students(), in_course, "took", col("s.id").eq(col("e.sid"))),
        attrs(&["s.name", "took"]),
    )
}

#[test]
fn mark_join_marks_every_student_true_false_or_null() {
    // DB exams have sids 1, 1, 2. Dee's NULL id makes every comparison unknown.
    assert_eq!(
        bag(&took("DB")),
        names_with(
            "took",
            &[
                ("Ann", Value::Bool(true)),
                ("Bob", Value::Bool(true)),
                ("Cid", Value::Bool(false)),
                ("Dee", Value::Null)
            ]
        )
    );
}

#[test]
fn mark_join_is_null_without_a_match_if_a_right_value_is_null() {
    // AI exams have sids 2 and NULL. Only Bob matches; for the others the
    // comparison with the NULL sid is unknown.
    assert_eq!(
        bag(&took("AI")),
        names_with(
            "took",
            &[
                ("Ann", Value::Null),
                ("Bob", Value::Bool(true)),
                ("Cid", Value::Null),
                ("Dee", Value::Null)
            ]
        )
    );
}

#[test]
fn mark_join_is_false_for_an_empty_right_side_even_for_a_null_id() {
    // Nobody took ML, so there is nothing to compare Dee's NULL id with.
    let all_false = ["Ann", "Bob", "Cid", "Dee"].map(|n| (n, Value::Bool(false)));
    assert_eq!(bag(&took("ML")), names_with("took", &all_false));
}

#[test]
fn explain_shows_the_mark_join_and_its_marker() {
    let text = explain(&took("DB"));
    assert!(text.contains("⋈ᴹ[took: s.id = e.sid]"), "{text}");
    assert!(text.contains("A={s.id, s.major, s.name, took}"), "{text}");
}

/// Student ids from all exams (1, 1, 1, 2, 2, NULL) and from AI exams (2, NULL).
fn all_and_ai_sids() -> (Rel, Rel) {
    let sids = |e: Rel| project(e, attrs(&["e.sid"]));
    (
        sids(exams()),
        sids(select(exams(), col("e.course").eq(lit("AI")))),
    )
}

/// A bag of `e.sid` values.
fn sids(values: Vec<Value>) -> Vec<Tuple> {
    bag(&scan(
        "e",
        &["sid"],
        values.into_iter().map(|v| vec![v]).collect(),
    ))
}

#[test]
fn set_operations_count_copies_and_match_null_with_null() {
    let (all, ai) = all_and_ai_sids();
    let null = || Value::Null;
    let i = Value::Int;
    // Bag forms (ALL): a + b, min(a, b), max(a - b, 0) copies.
    assert_eq!(
        bag(&union_all(all.clone(), ai.clone())),
        sids(vec![i(1), i(1), i(1), i(2), i(2), i(2), null(), null()])
    );
    assert_eq!(
        bag(&intersect_all(all.clone(), ai.clone())),
        sids(vec![i(2), null()])
    );
    assert_eq!(
        bag(&except_all(all.clone(), ai.clone())),
        sids(vec![i(1), i(1), i(1), i(2)])
    );
    // Set forms: each tuple at most once. EXCEPT drops 2 entirely because
    // the AI exams contain it, even though the bag form keeps one copy.
    assert_eq!(
        bag(&union(all.clone(), ai.clone())),
        sids(vec![i(1), i(2), null()])
    );
    assert_eq!(
        bag(&intersect(all.clone(), ai.clone())),
        sids(vec![i(2), null()])
    );
    assert_eq!(bag(&except(all, ai)), sids(vec![i(1)]));
}

#[test]
#[should_panic(expected = "same attributes")]
fn set_operations_need_inputs_with_the_same_attributes() {
    let sids = project(exams(), attrs(&["e.sid"]));
    let ids = project(students(), attrs(&["s.id"]));
    union(sids, ids);
}

#[test]
#[should_panic(expected = "a domain is a set projection")]
fn a_domain_is_a_set_projection() {
    domain(students());
}

// No operator outputs two attributes with the same name. The constructors
// panic where an expression would break that.

#[test]
#[should_panic(expected = "both e1.course and e2.course would be named e.course")]
fn a_rename_cannot_give_two_attributes_the_same_name() {
    join(exams_as("e1"), exams_as("e2"), Expr::always()).rename("e");
}

#[test]
#[should_panic(expected = "the input already has an attribute e.grade")]
fn a_map_cannot_replace_an_attribute() {
    map(exams(), "e.grade", lit(1));
}

#[test]
#[should_panic(expected = "both sides have e.course, e.date, e.grade, e.sid")]
fn the_sides_of_a_join_share_only_its_natural_attributes() {
    join(exams(), exams(), Expr::always());
}

#[test]
#[should_panic(expected = "the left side already has an attribute s.name")]
fn a_mark_join_marker_is_a_new_attribute() {
    mark_join(students(), exams(), "s.name", col("e.sid").eq(col("s.id")));
}

#[test]
#[should_panic(expected = "two attributes are named e.sid")]
fn an_aggregate_cannot_take_the_name_of_a_grouping_attribute() {
    group_by(exams(), attrs(&["e.sid"]), vec![("e.sid", Agg::CountStar)]);
}

#[test]
#[should_panic(expected = "the input has no attribute s.id")]
fn a_projection_keeps_only_attributes_its_input_has() {
    project(exams(), attrs(&["s.id"]));
}

/// Two domains, each in two places: every place is printed, numbered by
/// domain in order of appearance.
#[test]
fn explain_numbers_domains_in_order_of_appearance() {
    let cs = domain(set_project(
        select(students(), col("s.major").eq(lit("CS"))),
        attrs(&["s.id"]),
    ));
    let all = domain(set_project(students(), attrs(&["s.id"])));
    let q = union_all(all.clone(), union_all(cs.clone(), union_all(cs, all)));
    assert_eq!(
        explain_short(&q),
        "\
∪
  domain#1
    Π_set[s.id]
      scan s
  ∪
    domain#2
      Π_set[s.id]
        σ[s.major = 'CS']
          scan s
    ∪
      domain#2
        Π_set[s.id]
          σ[s.major = 'CS']
            scan s
      domain#1
        Π_set[s.id]
          scan s
"
    );
}

#[test]
fn materialised_gives_every_binding_its_own_rows() {
    // Each student's courses, read twice: once from the cache.
    let twice = |c: Rel| dep_join(students(), union_all(c.clone(), c), Expr::always());
    let courses = materialised(project(
        select(exams(), col("e.sid").eq(col("s.id"))),
        attrs(&["e.course"]),
    ));
    let recomputed = project(
        select(exams(), col("e.sid").eq(col("s.id"))),
        attrs(&["e.course"]),
    );
    assert_eq!(bag(&twice(courses)), bag(&twice(recomputed)));
}

#[test]
fn explain_prints_a_materialised_node_once() {
    let cs = materialised(select(students(), col("s.major").eq(lit("CS"))));
    let q = union_all(cs.clone(), cs);
    assert_eq!(
        explain_short(&q),
        "\
∪
  materialised#1
    σ[s.major = 'CS']
      scan s
  → materialised#1
"
    );
}

// Values of different types don't compare or add, as in SQL. NULL fits
// every type.

#[test]
#[should_panic(expected = "e.sid < 'DB': can't compare 1 with 'DB'")]
fn comparing_values_of_two_types_panics() {
    run(&select(exams(), col("e.sid").lt(lit("DB"))));
}

#[test]
#[should_panic(expected = "can't add 1 and 'DB'")]
fn adding_a_string_panics() {
    run(&map(exams(), "x", col("e.sid").plus(col("e.course"))));
}

#[test]
#[should_panic(expected = "e.grade is 4, not a boolean")]
fn a_predicate_that_is_not_a_boolean_panics() {
    run(&select(exams(), col("e.grade")));
}

#[test]
#[should_panic(expected = "min(t.x): can't compare 1 with 'a'")]
fn min_of_values_of_two_types_panics() {
    let t = scan("t", &["x"], vec![row![1], row!["a"]]);
    run(&group_by(
        t,
        attrs(&[]),
        vec![("m", Agg::Min("t.x".into()))],
    ));
}

#[test]
fn null_fits_every_type() {
    let t = scan("t", &["x"], vec![row![Value::Null]]);
    let q = map(
        select(t, col("t.x").lt(lit("a")).negate()),
        "y",
        col("t.x").plus(lit(1)),
    );
    assert!(run(&q).is_empty());
}

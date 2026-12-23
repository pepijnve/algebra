//! Every code sample in the book, so that a change to the crate that breaks
//! a sample fails a test.
//! Run with `cargo test --test book -- --nocapture` to see the printed output.

mod common;
use cod::*;
use common::*;

/// A bag of `s.name` rows, for comparing results by student name.
fn names(ns: &[&str]) -> Vec<Tuple> {
    bag(&scan("s", &["name"], ns.iter().map(|n| row![*n]).collect()))
}

/// `students` with a second student called Ann, with id 4, as the
/// introduction and chapter 11 add in one example.
fn students_with_second_ann() -> Rel {
    scan(
        "s",
        &["id", "name", "major"],
        vec![
            row![1, "Ann", "CS"],
            row![2, "Bob", "Games Eng"],
            row![3, "Cid", "Math"],
            row![Value::Null, "Dee", "CS"],
            row![4, "Ann", "Math"],
        ],
    )
}

/// `exams` with one exam for the second Ann.
fn exams_with_second_ann() -> Rel {
    scan(
        "e",
        &["sid", "course", "date", "grade"],
        vec![
            row![1, "DB", "2025-02-10", 4],
            row![1, "DB", "2025-07-14", 8],
            row![1, "OS", "2025-02-12", 6],
            row![2, "DB", "2025-02-10", 9],
            row![2, "AI", "2025-07-16", 4],
            row![Value::Null, "AI", "2025-07-16", 7],
            row![4, "DB", "2025-07-14", 7],
        ],
    )
}

#[test]
fn introduction_in_versus_join() {
    let on = || col("s.id").eq(col("e.sid"));
    let name = || attrs(&["s.name"]);

    // SELECT s.name FROM students s WHERE s.id IN (SELECT e.sid FROM exams e)
    let in_query = |s: Rel, e: Rel| project(semi_join(s, e, on()), name());
    // SELECT s.name FROM students s JOIN exams e ON s.id = e.sid
    let joined = |s: Rel, e: Rel| project(join(s, e, on()), name());
    // SELECT DISTINCT s.name FROM students s JOIN exams e ON s.id = e.sid
    let distinct = |s: Rel, e: Rel| set_project(join(s, e, on()), name());
    // SELECT s.name FROM (SELECT DISTINCT s.id, s.name FROM students s JOIN exams e ON ...)
    let distinct_by_id = |s: Rel, e: Rel| {
        project(
            set_project(join(s, e, on()), attrs(&["s.id", "s.name"])),
            name(),
        )
    };

    assert_eq!(bag(&in_query(students(), exams())), names(&["Ann", "Bob"]));
    assert_eq!(
        bag(&joined(students(), exams())),
        names(&["Ann", "Ann", "Ann", "Bob", "Bob"])
    );
    // On the example tables, DISTINCT looks like a fix.
    assert_equivalent(
        &in_query(students(), exams()),
        &distinct(students(), exams()),
    );

    assert_eq!(
        bag(&in_query(
            students_with_second_ann(),
            exams_with_second_ann()
        )),
        names(&["Ann", "Ann", "Bob"])
    );
    assert_eq!(
        bag(&distinct(
            students_with_second_ann(),
            exams_with_second_ann()
        )),
        names(&["Ann", "Bob"])
    );
    let diff = assert_not_equivalent(
        &in_query(students_with_second_ann(), exams_with_second_ann()),
        &distinct(students_with_second_ann(), exams_with_second_ann()),
    );
    assert_eq!(
        diff,
        BagDifference {
            only_lhs: names(&["Ann"]),
            only_rhs: vec![]
        }
    );
    // Keeping s.id identifies each student, and the rewrite is correct again.
    assert_equivalent(
        &in_query(students_with_second_ann(), exams_with_second_ann()),
        &distinct_by_id(students_with_second_ann(), exams_with_second_ann()),
    );
}

#[test]
fn introduction_exists_is_correlated() {
    // SELECT s.name FROM students s
    // WHERE EXISTS (SELECT * FROM exams e WHERE e.sid = s.id)
    let body = select(exams(), col("e.sid").eq(col("s.id")));
    assert_eq!(body.free(), attrs(&["s.id"])); // the subquery refers to the outer student
    let exists = project(
        dep_semi_join(students(), body, Expr::always()),
        attrs(&["s.name"]),
    );
    assert_eq!(bag(&exists), names(&["Ann", "Bob"]));

    // Same rows as the IN query.
    let in_query = project(
        semi_join(students(), exams(), col("s.id").eq(col("e.sid"))),
        attrs(&["s.name"]),
    );
    assert_equivalent(&exists, &in_query);
}

#[test]
fn introduction_count_bug_teaser() {
    // SELECT s.name FROM students s
    // WHERE (SELECT count(*) FROM exams e WHERE e.sid = s.id) = 0
    let sub = group_by(
        select(exams(), col("e.sid").eq(col("s.id"))),
        attrs(&[]),
        vec![("n", Agg::CountStar)],
    );
    let nested = project(
        select(
            dep_join(students(), sub, Expr::always()),
            col("n").eq(lit(0)),
        ),
        attrs(&["s.name"]),
    );
    assert_eq!(bag(&nested), names(&["Cid", "Dee"]));

    // SELECT s.name FROM students s
    //   JOIN (SELECT e.sid, count(*) AS n FROM exams e GROUP BY e.sid) c ON s.id = c.sid
    // WHERE c.n = 0
    let counts = group_by(exams(), attrs(&["e.sid"]), vec![("n", Agg::CountStar)]);
    let rewrite = project(
        select(
            join(students(), counts, col("s.id").eq(col("e.sid"))),
            col("n").eq(lit(0)),
        ),
        attrs(&["s.name"]),
    );
    let diff = assert_not_equivalent(&nested, &rewrite);
    assert_eq!(
        diff,
        BagDifference {
            only_lhs: names(&["Cid", "Dee"]),
            only_rhs: vec![]
        }
    );
}

#[test]
fn iterator_filters_merge() {
    let xs = [4, 1, 3, 2];
    let two_filters: Vec<i32> = xs
        .into_iter()
        .filter(|&x| x > 1)
        .filter(|&x| x < 4)
        .collect();
    let one_filter: Vec<i32> = xs.into_iter().filter(|&x| x > 1 && x < 4).collect();
    assert_eq!(two_filters, one_filter); // [3, 2]
    assert_eq!(one_filter, vec![3, 2]);
}

#[test]
fn iterator_filter_swap_changes_side_effects() {
    let xs = [4, 1, 3, 2];
    let mut calls = 0;
    let before: Vec<i32> = xs
        .into_iter()
        .filter(|&x| {
            calls += 1;
            x > 1
        })
        .filter(|&x| x < 4)
        .collect();
    assert_eq!((before, calls), (vec![3, 2], 4));

    let mut calls = 0;
    let after: Vec<i32> = xs
        .into_iter()
        .filter(|&x| x < 4)
        .filter(|&x| {
            calls += 1;
            x > 1
        })
        .collect();
    assert_eq!((after, calls), (vec![3, 2], 3));
}

#[test]
fn reading_a_table() {
    let exams = exams_table();
    println!("A(exams) = {:?}", exams.attrs());
    print!("{}", show(&run(&exams)));
    assert_eq!(run(&exams).len(), 6);
    assert!(exams.attrs().contains("exams.sid"));
}

#[test]
fn renaming() {
    // SELECT * FROM exams e
    let e = exams_table().rename("e");
    println!("A(ρ_e(exams)) = {:?}", e.attrs());
    assert_eq!(run(&e).len(), 6);
    assert_eq!(
        e.attrs(),
        attrs(&["e.sid", "e.course", "e.date", "e.grade"])
    );
    // The helpers return the tables already renamed: exams() is ρ_e(exams).
    assert_equivalent(&e, &exams());
    // ρ_e(ρ_x(exams)) ≡ ρ_e(exams)
    let lhs = exams_table().rename("x").rename("e");
    let rhs = exams_table().rename("e");
    assert_equivalent(&lhs, &rhs);
    // Two copies of the same table, with distinct names.
    let e1 = exams_table().rename("e1");
    let e2 = exams_table().rename("e2");
    assert!(e1.attrs().is_disjoint(&e2.attrs()));
}

#[test]
fn selection() {
    // SELECT * FROM exams e WHERE e.grade >= 8
    let good = select(exams(), col("e.grade").ge(lit(8)));
    print!("{}", show(&bag(&good)));
    let exam_rows = |rows| bag(&scan("e", &["sid", "course", "date", "grade"], rows));
    // Bob's DB exam, and Ann's second DB attempt.
    assert_eq!(
        bag(&good),
        exam_rows(vec![
            row![2, "DB", "2025-02-10", 9],
            row![1, "DB", "2025-07-14", 8],
        ])
    );
}

#[test]
fn selection_and_null() {
    let p = col("e.sid").eq(lit(1));
    let ann = select(exams(), p.clone()); // e.sid = 1
    let others = select(exams(), p.negate()); // ¬(e.sid = 1)

    let exam_rows = |rows| bag(&scan("e", &["sid", "course", "date", "grade"], rows));
    assert_eq!(
        bag(&ann),
        exam_rows(vec![
            row![1, "DB", "2025-02-10", 4],
            row![1, "DB", "2025-07-14", 8],
            row![1, "OS", "2025-02-12", 6],
        ])
    );
    assert_eq!(
        bag(&others),
        exam_rows(vec![
            row![2, "DB", "2025-02-10", 9],
            row![2, "AI", "2025-07-16", 4],
        ])
    );
}

#[test]
fn law_filters_merge() {
    // σ_p(σ_q(T)) ≡ σ_{p ∧ q}(T)
    let p = col("e.grade").ge(lit(8));
    let q = col("e.course").eq(lit("DB"));
    let lhs = select(select(exams(), q.clone()), p.clone());
    let rhs = select(exams(), p.and(q));
    assert_equivalent(&lhs, &rhs);
}

/// Filters merge holds when neither side fails: one filter can drop the rows
/// on which the other would fail, so swapping them turns a result into a panic.
#[test]
fn swapping_filters_can_turn_a_result_into_a_panic() {
    let t = || {
        scan(
            "t",
            &["kind", "x"],
            vec![row!["number", 1], row!["text", "one"]],
        )
    };
    let numbers = col("t.kind").eq(lit("number"));
    let plus_one = col("t.x").plus(lit(1)).eq(lit(2));

    let numbers_first = select(select(t(), numbers.clone()), plus_one.clone());
    assert_eq!(
        bag(&numbers_first),
        bag(&scan("t", &["kind", "x"], vec![row!["number", 1]]))
    );

    let numbers_last = select(select(t(), plus_one), numbers);
    let failure =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| bag(&numbers_last))).unwrap_err();
    let message = failure.downcast_ref::<String>().unwrap();
    assert!(message.contains("can't add"), "{message}");
}

#[test]
fn projection() {
    // SELECT e.sid FROM exams e            -- bag
    // SELECT DISTINCT e.sid FROM exams e   -- set
    let sids = project(exams(), attrs(&["e.sid"]));
    let distinct = set_project(exams(), attrs(&["e.sid"]));
    let sid_rows = |rows| bag(&scan("e", &["sid"], rows));
    // 1 three times for Ann, 2 twice for Bob, NULL for the exam without a student id
    assert_eq!(
        bag(&sids),
        sid_rows(vec![
            row![1],
            row![1],
            row![1],
            row![2],
            row![2],
            row![Value::Null]
        ])
    );
    assert_eq!(
        bag(&distinct),
        sid_rows(vec![row![1], row![2], row![Value::Null]])
    );
    print!("{}", show(&bag(&distinct)));
}

#[test]
fn map_adds_a_column() {
    // SELECT *, e.grade >= 5 AS passed FROM exams e
    let passed = map(exams(), "passed", col("e.grade").ge(lit(5)));
    print!("{}", show(&bag(&passed)));
    // One row for each exam; Ann's first DB attempt and Bob's AI exam failed.
    assert_eq!(run(&passed).len(), 6);
    let failed = project(
        select(passed, col("passed").negate()),
        attrs(&["e.sid", "e.course", "e.grade"]),
    );
    let exam_rows = |rows| bag(&scan("e", &["sid", "course", "grade"], rows));
    assert_eq!(
        bag(&failed),
        exam_rows(vec![row![1, "DB", 4], row![2, "AI", 4]])
    );
}

#[test]
fn law_filter_through_map() {
    // σ_p(χ_{a:e}(T)) ≡ χ_{a:e}(σ_p(T))   if p does not read a
    let passed = col("e.grade").ge(lit(5));
    let ai = col("e.course").eq(lit("AI"));
    assert_equivalent(
        &select(map(exams(), "passed", passed.clone()), ai.clone()),
        &map(select(exams(), ai), "passed", passed.clone()),
    );

    // A filter on the new attribute moves below once it reads the grade.
    let lhs = select(map(exams(), "passed", passed.clone()), col("passed"));
    let rhs = map(select(exams(), passed.clone()), "passed", passed);
    assert_equivalent(&lhs, &rhs);
    assert_eq!(run(&lhs).len(), 4);
}

#[test]
fn join_students_and_exams() {
    // SELECT * FROM students s JOIN exams e ON s.id = e.sid
    let q = join(students(), exams(), col("s.id").eq(col("e.sid")));
    // Ann with each of her three exams, Bob with each of his two. Dee's NULL
    // id doesn't meet the exam with a NULL sid: SQL `=`.
    assert_eq!(
        bag(&project(q, attrs(&["s.name"]))),
        names(&["Ann", "Ann", "Ann", "Bob", "Bob"])
    );
    // L × R pairs every student with every exam.
    assert_eq!(run(&join(students(), exams(), Expr::always())).len(), 24);
    // A right side with duplicates: [e.sid: 1] three times gives Ann's pair
    // three copies.
    let sids = project(exams(), attrs(&["e.sid"]));
    let ann = select(
        join(students(), sids, col("s.id").eq(col("e.sid"))),
        col("s.name").eq(lit("Ann")),
    );
    assert_eq!(run(&ann).len(), 3);
}

#[test]
fn law_filter_pushdown() {
    // σ_p(L ⋈ R) ≡ σ_p(L) ⋈ R   if p only reads A(L)
    let on = col("s.id").eq(col("e.sid"));
    let p = col("s.major").eq(lit("CS"));
    let lhs = select(join(students(), exams(), on.clone()), p.clone());
    let rhs = join(select(students(), p), exams(), on);
    assert_equivalent(&lhs, &rhs);
}

#[test]
fn law_join_associativity() {
    // (T1 ⋈_p T2) ⋈_q T3 ≡ T1 ⋈_p (T2 ⋈_q T3)   if q reads only A(T2) ∪ A(T3)
    let p = col("s.id").eq(col("e.sid"));
    let q = col("e.course").eq(col("e2.course"));
    assert_equivalent(
        &join(
            join(students(), exams(), p.clone()),
            exams_as("e2"),
            q.clone(),
        ),
        &join(students(), join(exams(), exams_as("e2"), q), p),
    );
}

#[test]
#[should_panic]
fn law_join_associativity_needs_its_condition() {
    // q reads s.id, which T2 ⋈ T3 doesn't have: the expression can't be evaluated.
    let p = col("e.course").eq(col("e2.course"));
    let q = col("s.id").eq(col("e2.sid"));
    run(&join(students(), join(exams(), exams_as("e2"), q), p));
}

#[test]
fn law_join_commutativity() {
    let on = col("s.id").eq(col("e.sid"));
    assert_equivalent(
        &join(students(), exams(), on.clone()),
        &join(exams(), students(), on),
    );
}

#[test]
fn grouping() {
    // SELECT e.sid, count(*) AS n FROM exams e GROUP BY e.sid
    let per_student = group_by(exams(), attrs(&["e.sid"]), vec![("n", Agg::CountStar)]);
    print!("{}", show(&bag(&per_student)));
    let expected: Vec<Tuple> = [(Value::Null, 1), (Value::Int(1), 3), (Value::Int(2), 2)]
        .into_iter()
        .map(|(sid, n)| {
            Tuple([("e.sid".to_string(), sid), ("n".to_string(), Value::Int(n))].into())
        })
        .collect();
    assert_eq!(bag(&per_student), expected);

    // SELECT count(*) AS n FROM exams e WHERE e.course = 'ML'
    let ml = col("e.course").eq(lit("ML"));
    let none = group_by(select(exams(), ml), attrs(&[]), vec![("n", Agg::CountStar)]);
    print!("{}", show(&bag(&none)));
    assert_eq!(
        bag(&none),
        vec![Tuple([("n".to_string(), Value::Int(0))].into())]
    );
}

#[test]
fn law_filter_through_grouping() {
    // σ_p(Γ_{A; a:f}(T)) ≡ Γ_{A; a:f}(σ_p(T))   if p reads only A
    let sid = attrs(&["e.sid"]);
    let count = || vec![("n", Agg::CountStar)];
    let p = col("e.sid").eq(lit(2));
    let lhs = select(group_by(exams(), sid.clone(), count()), p.clone());
    let rhs = group_by(select(exams(), p), sid, count());
    assert_equivalent(&lhs, &rhs);
}

#[test]
fn grouping_single_group_needs_rows() {
    let ml = col("e.course").eq(lit("ML"));
    let n = || vec![("n", Agg::CountStar)];
    let lhs = group_by(select(exams(), ml.clone()), attrs(&[]), n());
    let per_course = group_by(select(exams(), ml), attrs(&["e.course"]), n());
    let rhs = project(per_course, attrs(&["n"]));
    let diff = assert_not_equivalent(&lhs, &rhs);
    // The count 0 is missing on the right: there is no ML group.
    assert_eq!(
        diff.only_lhs,
        vec![Tuple([("n".to_string(), Value::Int(0))].into())]
    );
    assert!(diff.only_rhs.is_empty());

    // On a course that has exams, both sides agree.
    let db = col("e.course").eq(lit("DB"));
    assert_equivalent(
        &group_by(select(exams(), db.clone()), attrs(&[]), n()),
        &project(
            group_by(select(exams(), db), attrs(&["e.course"]), n()),
            attrs(&["n"]),
        ),
    );
}

#[test]
fn join_kinds() {
    let on = || col("s.id").eq(col("e.sid"));
    // SELECT * FROM students s WHERE s.id IN (SELECT e.sid FROM exams e)
    let semi = semi_join(students(), exams(), on());
    assert_eq!(
        bag(&project(semi, attrs(&["s.name"]))),
        names(&["Ann", "Bob"])
    );
    let anti = anti_join(students(), exams(), on());
    assert_eq!(
        bag(&project(anti, attrs(&["s.name"]))),
        names(&["Cid", "Dee"])
    );
    let outer = left_outer_join(students(), exams(), on());
    assert_eq!(
        bag(&project(outer, attrs(&["s.name"]))),
        names(&["Ann", "Ann", "Ann", "Bob", "Bob", "Cid", "Dee"])
    );
}

#[test]
fn law_semi_join_as_a_join() {
    let on = || col("s.id").eq(col("e.sid"));
    let name = || attrs(&["s.name"]);
    let in_query = |s: Rel, e: Rel| project(semi_join(s, e, on()), name());
    let distinct = |s: Rel, e: Rel| set_project(join(s, e, on()), name());
    let by_id = |s: Rel, e: Rel| {
        project(
            set_project(join(s, e, on()), attrs(&["s.id", "s.name"])),
            name(),
        )
    };
    let (s2, e2) = (students_with_second_ann, exams_with_second_ann);

    // s.name is no key: the second Ann goes missing.
    let diff = assert_not_equivalent(&in_query(s2(), e2()), &distinct(s2(), e2()));
    assert_eq!(diff.only_lhs, names(&["Ann"]));
    assert!(diff.only_rhs.is_empty());

    // {s.id, s.name} contains the key s.id.
    assert_equivalent(&in_query(s2(), e2()), &by_id(s2(), e2()));
    assert_eq!(bag(&by_id(s2(), e2())), names(&["Ann", "Ann", "Bob"]));
    assert_equivalent(&in_query(students(), exams()), &by_id(students(), exams()));
}

/// The two loops of chapter 11, on the example tables without the rows whose id is NULL.
#[test]
fn loops_over_two_collections() {
    use std::collections::HashMap;

    #[derive(Clone, Debug, PartialEq)]
    struct Student {
        id: i64,
        name: &'static str,
    }
    struct Exam {
        sid: i64,
    }
    let version_1 = |students: &[Student], exams: &[Exam]| {
        let mut out = vec![];
        for s in students {
            for e in exams {
                if e.sid == s.id {
                    out.push(s.clone());
                    break;
                }
            }
        }
        out
    };
    let version_2 = |students: &[Student], exams: &[Exam]| {
        let by_id: HashMap<_, _> = students.iter().map(|s| (s.id, s)).collect();
        let out: Vec<_> = exams
            .iter()
            .filter_map(|e| by_id.get(&e.sid))
            .map(|s| (*s).clone())
            .collect();
        out
    };
    let names = |out: Vec<Student>| out.iter().map(|s| s.name).collect::<Vec<_>>();
    let student = |id, name| Student { id, name };

    let mut students = vec![student(1, "Ann"), student(2, "Bob"), student(3, "Cid")];
    let exams = [1, 1, 1, 2, 2].map(|sid| Exam { sid });

    // Ann has three exams: once in version 1, three times in version 2.
    assert_eq!(names(version_1(&students, &exams)), ["Ann", "Bob"]);
    assert_eq!(
        names(version_2(&students, &exams)),
        ["Ann", "Ann", "Ann", "Bob", "Bob"]
    );

    // With the exams in a different order, version 2's output follows them.
    let reordered = [2, 1, 1, 1, 2].map(|sid| Exam { sid });
    assert_eq!(names(version_1(&students, &reordered)), ["Ann", "Bob"]);
    assert_eq!(
        names(version_2(&students, &reordered)),
        ["Bob", "Ann", "Ann", "Ann", "Bob"]
    );

    // Eve shares Ann's id: version 1 returns both, version 2 loses Ann.
    students.push(student(1, "Eve"));
    assert_eq!(names(version_1(&students, &exams)), ["Ann", "Bob", "Eve"]);
    assert_eq!(
        names(version_2(&students, &exams)),
        ["Eve", "Eve", "Eve", "Bob", "Bob"]
    );
}

#[test]
fn outer_join_filter_on_the_right_side() {
    let on = col("s.id").eq(col("e.sid"));
    let good = col("e.grade").ge(lit(8));
    let short = attrs(&["s.name", "e.course"]);
    let lhs = select(
        left_outer_join(students(), exams(), on.clone()),
        good.clone(),
    );
    let rhs = left_outer_join(students(), select(exams(), good), on);
    let diff = assert_not_equivalent(&project(lhs, short.clone()), &project(rhs, short));
    // Cid and Dee, padded with NULLs, only on the right.
    let padded = |n: &str| {
        Tuple(
            [
                ("e.course".to_string(), Value::Null),
                ("s.name".to_string(), Value::from(n)),
            ]
            .into(),
        )
    };
    assert!(diff.only_lhs.is_empty());
    assert_eq!(diff.only_rhs, vec![padded("Cid"), padded("Dee")]);
}

#[test]
fn law_outer_join_filter_on_the_left_side() {
    // σ_p(L ⟕ R) ≡ σ_p(L) ⟕ R   if p reads only A(L)
    let on = col("s.id").eq(col("e.sid"));
    let cs = col("s.major").eq(lit("CS"));
    assert_equivalent(
        &select(left_outer_join(students(), exams(), on.clone()), cs.clone()),
        &left_outer_join(select(students(), cs), exams(), on),
    );
}

#[test]
fn free_variables() {
    // The body of:  WHERE EXISTS (SELECT * FROM exams e WHERE e.sid = s.id)
    let body = select(exams(), col("e.sid").eq(col("s.id")));
    assert_eq!(body.free(), attrs(&["s.id"]));
    let q = dep_semi_join(students(), body, Expr::always());
    assert!(q.free().is_empty());
    assert_eq!(bag(&project(q, attrs(&["s.name"]))), names(&["Ann", "Bob"]));
}

#[test]
#[should_panic(expected = "free variables")]
fn free_variables_cannot_be_evaluated() {
    let body = select(exams(), col("e.sid").eq(col("s.id")));
    run(&body);
}

#[test]
fn dependent_join_is_substitution() {
    // For each student, the subquery with s.id replaced by the student's id.
    let mut kept = vec![];
    for s in run(&students()) {
        let id = s.get("s.id").unwrap().clone();
        let sub = select(exams(), col("e.sid").eq(lit(id)));
        if !run(&sub).is_empty() {
            kept.push(s);
        }
    }
    kept.sort();
    let body = select(exams(), col("e.sid").eq(col("s.id")));
    let q = dep_semi_join(students(), body, Expr::always());
    assert_eq!(bag(&q), kept);
    assert_eq!(kept.len(), 2); // Ann and Bob
}

#[test]
fn simple_unnesting() {
    let body = select(exams(), col("e.sid").eq(col("s.id")));
    let nested = dep_semi_join(students(), body, Expr::always());
    let flat = decorrelate(&nested);
    assert!(!contains_dependent_join(&flat));
    assert_equivalent(&nested, &flat);
    // The IN query from chapter 11, with the comparison swapped.
    assert_eq!(
        explain(&flat),
        explain(&semi_join(
            students(),
            exams(),
            col("e.sid").eq(col("s.id"))
        ))
    );

    // NOT EXISTS: the same step gives an anti join.
    let body = select(exams(), col("e.sid").eq(col("s.id")));
    let nested = dep_anti_join(students(), body, Expr::always());
    let flat = decorrelate(&nested);
    assert_eq!(
        explain(&flat),
        explain(&anti_join(
            students(),
            exams(),
            col("e.sid").eq(col("s.id"))
        ))
    );
    assert_equivalent(&nested, &flat);
    assert_eq!(
        bag(&project(flat, attrs(&["s.name"]))),
        names(&["Cid", "Dee"])
    );
}

/// `SELECT s.name FROM students s
///  WHERE (SELECT count(*) FROM exams e WHERE e.sid = s.id) = 0`,
/// with the outer query on top of `join`, the join of `students` with the
/// subquery.
fn count_query(join: Rel) -> Rel {
    project(select(join, col("n").eq(lit(0))), attrs(&["s.name"]))
}

fn count_subquery() -> Rel {
    group_by(
        select(exams(), col("e.sid").eq(col("s.id"))),
        attrs(&[]),
        vec![("n", Agg::CountStar)],
    )
}

#[test]
fn count_bug() {
    let nested = count_query(dep_join(students(), count_subquery(), Expr::always()));
    let flat = decorrelate(&nested);
    assert!(!contains_dependent_join(&flat));
    assert_equivalent(&nested, &flat);
    assert_eq!(bag(&flat), names(&["Cid", "Dee"]));
}

#[test]
fn count_bug_tempting_law() {
    // D ⋈dep Γ_{∅; n: count(*)}(T)  ≢  Γ_{A(D); n: count(*)}(D ⋈dep T)
    let nested = count_query(dep_join(students(), count_subquery(), Expr::always()));
    let d = domain(set_project(students(), attrs(&["s.id"])));
    let counts = group_by(
        push_down(&d, &select(exams(), col("e.sid").eq(col("s.id")))),
        attrs(&["s.id"]),
        vec![("n", Agg::CountStar)],
    );
    let natural = attrs(&["s.id"]);
    let tempting = count_query(join_with(
        JoinKind::Inner,
        students(),
        counts,
        Expr::always(),
        natural,
    ));
    let diff = assert_not_equivalent(&nested, &tempting);
    assert_eq!(
        diff,
        BagDifference {
            only_lhs: names(&["Cid", "Dee"]),
            only_rhs: vec![]
        }
    );
}

#[test]
fn law_introduce_the_domain_needs_a_set() {
    // For each student, the students with the same major.
    let same_major = select(students_as("t"), col("t.major").eq(col("s.major")));
    let nested = dep_join(students(), same_major.clone(), Expr::always());
    let with_d = |d: Rel| {
        join_with(
            JoinKind::Inner,
            students(),
            push_down(&d, &same_major),
            Expr::always(),
            attrs(&["s.major"]),
        )
    };
    assert_equivalent(
        &nested,
        &with_d(set_project(students(), attrs(&["s.major"]))),
    );
    let diff = assert_not_equivalent(&nested, &with_d(project(students(), attrs(&["s.major"]))));
    // Ann and Dee study CS: each of their two rows appears twice.
    assert_eq!(diff.only_lhs, vec![]);
    assert_eq!(diff.only_rhs.len(), 4);
}

#[test]
fn notation_definitions() {
    // sq(x) := x · x
    fn sq(x: i64) -> i64 {
        x * x
    }
    assert_eq!(sq(3), 9);

    // x ↓ y := x if x ≤ y, otherwise y.
    // Rust has no custom infix operators, so ↓ becomes a function.
    fn down(x: i64, y: i64) -> i64 {
        if x <= y {
            x
        } else {
            y
        }
    }
    assert_eq!(down(3, 5), 3); // 3 ↓ 5 = 3
}

#[test]
fn notation_conditions() {
    // p(x) := x > 1 and q(x) := x < 3
    fn p(x: i64) -> bool {
        x > 1
    }
    fn q(x: i64) -> bool {
        x < 3
    }

    assert!(p(2)); // p(2) holds
    assert!(!p(0)); // ¬p(0): p(0) doesn't hold

    let x = 2;
    assert!(p(x) && q(x)); // p(x) ∧ q(x), that is x > 1 ∧ x < 3
    assert!(p(x) || q(x)); // p(x) ∨ q(x)
    assert!(!(x == 3)); // ¬(x = 3)
}

#[test]
fn notation_set_builder() {
    let s = [1, 2, 2, 3]; // S = {1, 2, 2, 3}

    // { x | x ∈ S, x > 1 } = {2, 2, 3}
    let big: Vec<i64> = s.into_iter().filter(|&x| x > 1).collect();
    assert_eq!(big, vec![2, 2, 3]);
    // the expression from the opening paragraph of the notation chapter
    assert_eq!(s.into_iter().filter(|&x| x > 1).collect::<Vec<_>>(), big);

    // { x · x | x ∈ S } = {1, 4, 4, 9}
    let squares: Vec<i64> = s.into_iter().map(|x| x * x).collect();
    assert_eq!(squares, vec![1, 4, 4, 9]);

    // { (x, y) | x ∈ X, y ∈ Y }
    let xs = [1, 2]; // X = {1, 2}
    let ys = ['a', 'b']; // Y = {a, b}
    let pairs: Vec<(i64, char)> = xs.into_iter().flat_map(|x| ys.map(|y| (x, y))).collect();
    assert_eq!(pairs, vec![(1, 'a'), (1, 'b'), (2, 'a'), (2, 'b')]);

    // Reading a nested formula: { x · x | x ∈ { y | y ∈ S, y > 1 } }
    let inner: Vec<i64> = s.into_iter().filter(|&y| y > 1).collect();
    assert_eq!(inner, vec![2, 2, 3]);
    let outer: Vec<i64> = inner.into_iter().map(|x| x * x).collect();
    assert_eq!(outer, vec![4, 4, 9]);
}

#[test]
fn notation_collections() {
    use std::collections::BTreeSet;
    let set = BTreeSet::from([1, 2, 3]); // {1, 2, 3}, a set
    let bag = vec![1, 2, 2, 3]; // {1, 2, 2, 3}, a bag
    assert!(bag.contains(&2)); // 2 ∈ {1, 2, 2, 3}

    let a = BTreeSet::from([1, 2]);
    let b = BTreeSet::from([2, 3]);
    assert_eq!(&a | &b, set); // A ∪ B = {1, 2, 3}
    assert_eq!(&a & &b, BTreeSet::from([2])); // A ∩ B = {2}
    assert_eq!(&a - &b, BTreeSet::from([1])); // A ∖ B = {1}
    assert!((&a - &a).is_empty()); // A ∖ A = ∅
    assert!(BTreeSet::from([1]).is_subset(&a)); // {1} ⊆ A

    let m = |s: &[i64], x: i64| s.iter().filter(|&&y| y == x).count();
    assert_eq!(m(&bag, 2), 2); // m_S(2) = 2 for S = {1, 2, 2, 3}
    assert_eq!(m(&bag, 5), 0); // m_S(5) = 0
}

#[test]
fn law_projections_collapse_and_deduplication_is_idempotent() {
    // Π_A(Π_B(T)) ≡ Π_A(T)   if A ⊆ B
    let a = attrs(&["e.sid"]);
    let b = attrs(&["e.sid", "e.course"]);
    assert_equivalent(
        &project(project(exams(), b.clone()), a.clone()),
        &project(exams(), a.clone()),
    );
    // Π^set_A(Π^set_A(T)) ≡ Π^set_A(T)
    assert_equivalent(
        &set_project(set_project(exams(), b.clone()), b.clone()),
        &set_project(exams(), b),
    );
}

#[test]
fn law_filter_through_projection() {
    // σ_p(Π_A(T)) ≡ Π_A(σ_p(T))   if p reads only A
    let a = attrs(&["e.sid", "e.grade"]);
    let p = col("e.grade").ge(lit(8));
    let lhs = select(project(exams(), a.clone()), p.clone());
    let rhs = project(select(exams(), p.clone()), a.clone());
    assert_equivalent(&lhs, &rhs);
    // the same for the set version
    let lhs = select(set_project(exams(), a.clone()), p.clone());
    let rhs = set_project(select(exams(), p), a);
    assert_equivalent(&lhs, &rhs);
}

#[test]
fn projection_first_rewrite() {
    let db = col("e.course").eq(lit("DB"));
    let good = col("e.grade").ge(lit(8));
    let sid = attrs(&["e.sid"]);
    let sid_grade = attrs(&["e.sid", "e.grade"]);

    let steps = [
        // start: Π_sid(σ_grade≥8(Π_sid,grade(σ_course='DB'(exams))))
        project(
            select(
                project(select(exams(), db.clone()), sid_grade.clone()),
                good.clone(),
            ),
            sid.clone(),
        ),
        // filter through projection
        project(
            project(
                select(select(exams(), db.clone()), good.clone()),
                sid_grade.clone(),
            ),
            sid.clone(),
        ),
        // projections collapse
        project(
            select(select(exams(), db.clone()), good.clone()),
            sid.clone(),
        ),
        // filters merge
        project(select(exams(), good.and(db)), sid.clone()),
    ];
    for pair in steps.windows(2) {
        assert_equivalent(&pair[0], &pair[1]);
    }
    // Ann's second DB attempt and Bob's DB exam.
    let sids = |rows| bag(&scan("e", &["sid"], rows));
    assert_eq!(bag(&steps[3]), sids(vec![row![1], row![2]]));
}

#[test]
fn projection_first_rewrite_with_iterators() {
    struct Exam {
        sid: Option<i64>,
        course: &'static str,
        grade: i64,
    }
    let exams = [
        Exam {
            sid: Some(1),
            course: "DB",
            grade: 4,
        },
        Exam {
            sid: Some(1),
            course: "DB",
            grade: 8,
        },
        Exam {
            sid: Some(1),
            course: "OS",
            grade: 6,
        },
        Exam {
            sid: Some(2),
            course: "DB",
            grade: 9,
        },
        Exam {
            sid: Some(2),
            course: "AI",
            grade: 4,
        },
        Exam {
            sid: None,
            course: "AI",
            grade: 7,
        },
    ];

    // before
    let db: Vec<(Option<i64>, i64)> = exams
        .iter()
        .filter(|e| e.course == "DB")
        .map(|e| (e.sid, e.grade))
        .collect();
    let before: Vec<Option<i64>> = db
        .iter()
        .filter(|&&(_, grade)| grade >= 8)
        .map(|&(sid, _)| sid)
        .collect();

    // after
    let after: Vec<Option<i64>> = exams
        .iter()
        .filter(|e| e.course == "DB" && e.grade >= 8)
        .map(|e| e.sid)
        .collect();

    assert_eq!(before, after);
    assert_eq!(after, vec![Some(1), Some(2)]);
}

#[test]
fn projection_tempting_collapse() {
    // Π_sid(Π^set_sid,course(exams))  is not  Π_sid(exams)
    let sid = attrs(&["e.sid"]);
    let course = attrs(&["e.sid", "e.course"]);
    let lhs = project(set_project(exams(), course), sid.clone());
    let rhs = project(exams(), sid);
    let diff = assert_not_equivalent(&lhs, &rhs);
    // The extra row comes from Ann's second DB attempt.
    let sids = |rows| bag(&scan("e", &["sid"], rows));
    assert_eq!(
        diff,
        BagDifference {
            only_lhs: vec![],
            only_rhs: sids(vec![row![1]])
        }
    );
    assert_eq!(run(&lhs).len(), 5);
    assert_eq!(run(&rhs).len(), 6);
}

#[test]
fn rewrite_step_by_step() {
    // SELECT s.name FROM students s, exams e
    // WHERE s.id = e.sid AND s.major = 'CS' AND e.grade >= 5
    let on = col("s.id").eq(col("e.sid"));
    let cs = col("s.major").eq(lit("CS"));
    let passed = col("e.grade").ge(lit(5));
    let name = attrs(&["s.name"]);
    let cross = |l: Rel, r: Rel| join(l, r, Expr::always()); // L × R

    let steps = [
        // start: the SQL read literally
        project(
            select(
                cross(students(), exams()),
                on.clone().and(cs.clone()).and(passed.clone()),
            ),
            name.clone(),
        ),
        // filters merge
        project(
            select(
                select(
                    select(cross(students(), exams()), passed.clone()),
                    cs.clone(),
                ),
                on.clone(),
            ),
            name.clone(),
        ),
        // filter pushdown, right side
        project(
            select(
                select(
                    cross(students(), select(exams(), passed.clone())),
                    cs.clone(),
                ),
                on.clone(),
            ),
            name.clone(),
        ),
        // filter pushdown, left side
        project(
            select(
                cross(
                    select(students(), cs.clone()),
                    select(exams(), passed.clone()),
                ),
                on.clone(),
            ),
            name.clone(),
        ),
        // filter into join
        project(
            join(
                select(students(), cs.clone()),
                select(exams(), passed.clone()),
                on.clone(),
            ),
            name.clone(),
        ),
        // projection pushdown
        last_line(),
    ];
    for pair in steps.windows(2) {
        assert_equivalent(&pair[0], &pair[1]);
    }
    // Ann passed two exams: her second DB attempt and OS.
    assert_eq!(bag(&steps[5]), names(&["Ann", "Ann"]));
}

/// The last line of the ladder in "Rewriting a query".
fn last_line() -> Rel {
    let on = col("s.id").eq(col("e.sid"));
    let cs = col("s.major").eq(lit("CS"));
    let passed = col("e.grade").ge(lit(5));
    project(
        join(
            project(select(students(), cs), attrs(&["s.id", "s.name"])),
            project(select(exams(), passed), attrs(&["e.sid"])),
            on,
        ),
        attrs(&["s.name"]),
    )
}

#[test]
fn rewrite_removing_duplicates_too_early() {
    let on = col("s.id").eq(col("e.sid"));
    let cs = col("s.major").eq(lit("CS"));
    let passed = col("e.grade").ge(lit(5));
    let early = project(
        join(
            project(select(students(), cs), attrs(&["s.id", "s.name"])),
            set_project(select(exams(), passed), attrs(&["e.sid"])),
            on,
        ),
        attrs(&["s.name"]),
    );
    let diff = assert_not_equivalent(&last_line(), &early);
    // Ann once instead of twice.
    assert_eq!(
        diff,
        BagDifference {
            only_lhs: names(&["Ann"]),
            only_rhs: vec![],
        }
    );
}

/// `SELECT s.name, (SELECT count(*) FROM exams e JOIN exams e2
///                  ON e2.course = e.course AND e2.grade > e.grade
///                  WHERE e.sid = s.id) AS n
///  FROM students s`:
/// for each student, how often another exam in the same course got a better
/// grade. The filter on `e.sid` is pushed into the left side of the join.
fn beaten_subquery() -> Rel {
    join(
        select(exams(), col("e.sid").eq(col("s.id"))),
        exams_as("e2"),
        col("e2.course")
            .eq(col("e.course"))
            .and(col("e2.grade").gt(col("e.grade"))),
    )
}

fn beaten_query() -> Rel {
    let sub = group_by(beaten_subquery(), attrs(&[]), vec![("n", Agg::CountStar)]);
    project(
        dep_join(students(), sub, Expr::always()),
        attrs(&["s.name", "n"]),
    )
}

#[test]
fn beaten() {
    let q = beaten_query();
    let flat = decorrelate(&q);
    assert!(!contains_dependent_join(&flat));
    assert_equivalent(&q, &flat);
    let mut counts: Vec<(Value, Value)> = bag(&flat)
        .iter()
        .map(|t| {
            (
                t.get("s.name").unwrap().clone(),
                t.get("n").unwrap().clone(),
            )
        })
        .collect();
    let expected = [("Ann", 3), ("Bob", 1), ("Cid", 0), ("Dee", 0)];
    let expected: Vec<(Value, Value)> = expected
        .iter()
        .map(|(name, n)| (Value::from(*name), Value::from(*n)))
        .collect();
    counts.sort();
    assert_eq!(counts, expected);
}

#[test]
fn law_join_one_side() {
    // D ⋈dep (T1 ⋈_p T2)  ≡  (D ⋈dep T1) ⋈_p T2      if F(T2) ∩ A(D) = ∅
    let d = domain(set_project(students(), attrs(&["s.id"])));
    let t1 = select(exams(), col("e.sid").eq(col("s.id")));
    let t2 = exams_as("e2");
    let p = || {
        col("e2.course")
            .eq(col("e.course"))
            .and(col("e2.grade").gt(col("e.grade")))
    };
    let lhs = dep_join(d.clone(), join(t1.clone(), t2.clone(), p()), Expr::always());
    let rhs = join(dep_join(d, t1, Expr::always()), t2, p());
    assert_equivalent(&lhs, &rhs);
}

/// For each student, the pairs of their own exams in which the second has
/// the better grade.
fn own_better(d: Rel) -> (Rel, Rel) {
    let t1 = || select(exams(), col("e.sid").eq(col("s.id")));
    let t2 = || select(exams_as("e2"), col("e2.sid").eq(col("s.id")));
    let p = || col("e2.grade").gt(col("e.grade"));
    // D ⋈dep (T1 ⋈_p T2)
    let lhs = dep_join(d.clone(), join(t1(), t2(), p()), Expr::always());
    // (D ⋈dep T1) ⋈_{p ∧ natural D} (D ⋈dep T2)
    let rhs = join_with(
        JoinKind::Inner,
        dep_join(d.clone(), t1(), Expr::always()),
        dep_join(d, t2(), Expr::always()),
        p(),
        attrs(&["s.id"]),
    );
    (lhs, rhs)
}

#[test]
fn law_join_both_sides() {
    let (lhs, rhs) = own_better(domain(set_project(students(), attrs(&["s.id"]))));
    assert_equivalent(&lhs, &rhs);
    // Ann: her first DB attempt (4) is worse than her second (8) and OS (6),
    // and OS is worse than her second DB attempt. Bob: AI (4) is worse than
    // DB (9).
    assert_eq!(run(&lhs).len(), 4);
}

#[test]
fn law_join_both_sides_needs_a_set() {
    // D contains Ann's id twice.
    let d = scan("s", &["id"], vec![row![1], row![1]]);
    let (lhs, rhs) = own_better(d);
    assert_eq!(run(&lhs).len(), 6); // Ann's three pairs, twice
    assert_eq!(run(&rhs).len(), 12); // Ann's three pairs, four times
}

/// `SELECT s.name FROM students s
///  WHERE s.major = 'CS' AND EXISTS (
///    SELECT * FROM exams e
///    WHERE e.sid = s.id AND (
///      SELECT count(*) FROM exams e2
///      WHERE e2.course = e.course AND e2.sid = s.id) < 2)`:
/// CS students with a course they sat only once.
fn nested_query() -> Rel {
    let attempts = group_by(
        select(
            exams_as("e2"),
            col("e2.course")
                .eq(col("e.course"))
                .and(col("e2.sid").eq(col("s.id"))),
        ),
        attrs(&[]),
        vec![("n", Agg::CountStar)],
    );
    let middle = select(
        dep_join(
            select(exams(), col("e.sid").eq(col("s.id"))),
            attempts,
            Expr::always(),
        ),
        col("n").lt(lit(2)),
    );
    project(
        dep_semi_join(cs_students(), middle, Expr::always()),
        attrs(&["s.name"]),
    )
}

fn cs_students() -> Rel {
    select(students(), col("s.major").eq(lit("CS")))
}

/// Does `rel` contain a cross product of two domains?
fn crosses_two_domains(rel: &Rel) -> bool {
    let is_domain =
        |r: &Rel| downcast::<Domain>(r).is_some() || downcast::<Materialised>(r).is_some();
    let here = downcast::<Join>(rel).is_some_and(|j| {
        j.kind == JoinKind::Inner
            && j.natural.is_empty()
            && is_domain(&j.left)
            && is_domain(&j.right)
    });
    here || rel.inputs().iter().any(crosses_two_domains)
}

#[test]
fn nesting_deeper() {
    let q = nested_query();
    assert_eq!(bag(&q), names(&["Ann"]));
    for order in [Order::BottomUp, Order::TopDown] {
        for when in [Materialise::Afterwards, Materialise::Immediately] {
            for substitute in [Substitute::Never, Substitute::Always] {
                let flat = materialise(&decorrelate_with(&q, order, when, substitute));
                assert!(!contains_dependent_join(&flat));
                assert_equivalent(&q, &flat);
                let crossed = order == Order::BottomUp && when == Materialise::Immediately;
                assert_eq!(
                    crosses_two_domains(&flat),
                    crossed,
                    "{order:?} {when:?} {substitute:?}"
                );
            }
        }
    }
}

#[test]
fn nesting_deeper_domains() {
    // The outer domain: Ann's id and Dee's NULL.
    let outer = || set_project(cs_students(), attrs(&["s.id"]));
    assert_eq!(run(&outer()).len(), 2);
    let taken = || {
        select(
            join(outer(), exams(), Expr::always()),
            col("e.sid").eq(col("s.id")),
        )
    };
    // Bottom-up, materialised at once: the courses any CS student sat.
    let frozen = set_project(taken(), attrs(&["e.course"]));
    assert_eq!(run(&frozen).len(), 2); // DB, OS
    let crossed = join(outer(), frozen, Expr::always());
    assert_eq!(run(&crossed).len(), 4);
    // Widened, or top-down: the pairs of a CS student and a course they sat.
    let pairs = set_project(taken(), attrs(&["e.course", "s.id"]));
    assert_eq!(run(&pairs).len(), 2); // (DB, 1), (OS, 1)
}

//! General unnesting: the push-down rules, and whole queries decorrelated by
//! [`decorrelate`]. Every test evaluates the original and the rewritten
//! expression and checks they give the same bag.

mod common;
use common::*;
use cod::ops::Agg;
use cod::*;

/// Decorrelate `rel`, check that no dependent join is left and that the
/// result is unchanged. Returns the rewritten expression.
fn check_decorrelate(rel: &Rel) -> Rel {
    let out = decorrelate(rel);
    assert!(
        !contains_dependent_join(&out),
        "a dependent join is left:\n{}",
        explain(&out)
    );
    assert_equivalent(rel, &out);
    out
}

// ---------------------------------------------------------------------------
// The push-down rules, one at a time:  D ⋈dep T  ≡  push_down(D, T)
// ---------------------------------------------------------------------------

/// The domain: distinct (s.id, s.major) bindings, NULL id included.
fn d() -> Rel {
    set_project(students(), attrs(&["s.id", "s.major"]))
}

fn check_rule(t: Rel) {
    let d = d();
    let rewritten = push_down(&d, &t);
    assert!(!contains_dependent_join(&rewritten), "{}", explain(&rewritten));
    assert_equivalent(&dep_join(d, t, Expr::always()), &rewritten);
}

/// `e.sid = s.id`: the usual correlation.
fn corr(e: &str) -> Expr {
    col(&format!("{e}.sid")).eq(col("s.id"))
}

#[test]
fn rule_independent_subtree_becomes_cross_product() {
    check_rule(select(exams(), col("e.grade").lt(lit(3))));
}

#[test]
fn rule_selection() {
    check_rule(select(exams(), corr("e")));
}

#[test]
fn rule_map() {
    check_rule(map(select(exams(), corr("e")), "e.next", col("e.grade").plus(lit(1))));
}

#[test]
fn rule_bag_projection() {
    check_rule(project(select(exams(), corr("e")), attrs(&["e.course"])));
}

#[test]
fn rule_set_projection() {
    check_rule(set_project(select(exams(), corr("e")), attrs(&["e.course"])));
}

#[test]
fn rule_group_by() {
    check_rule(group_by(
        select(exams(), corr("e")),
        attrs(&["e.course"]),
        vec![("n", Agg::CountStar), ("best", Agg::Min("e.grade".into()))],
    ));
}

#[test]
fn rule_scalar_aggregate_and_the_count_bug() {
    // Γ_∅ returns one row per binding, even for Cid and Dee who have no
    // exams. Grouping by s.id alone would lose them.
    check_rule(group_by(
        select(exams(), corr("e")),
        attrs(&[]),
        vec![
            ("n", Agg::CountStar),
            ("c", Agg::Count("e.grade".into())),
            ("total", Agg::Sum("e.grade".into())),
        ],
    ));
}

#[test]
fn rule_inner_join_dependent_on_one_side() {
    let other = scan("c", &["name"], vec![row!["DB"], row!["AI"]]);
    let on = || col("e.course").eq(col("c.name"));
    check_rule(join(select(exams(), corr("e")), other.clone(), on()));
    check_rule(join(other, select(exams(), corr("e")), on()));
}

#[test]
fn rule_inner_join_dependent_on_both_sides() {
    // e1 and e2 both read s.id: D goes into both, joined on natural s.id.
    check_rule(join(
        select(exams_as("e1"), corr("e1")),
        select(exams_as("e2"), corr("e2")),
        col("e1.course").eq(col("e2.course")),
    ));
}

#[test]
fn rule_join_predicate_reads_d() {
    check_rule(join(exams_as("e1"), exams_as("e2"), col("e1.sid").eq(col("s.id"))));
}

#[test]
fn rule_semi_anti_outer_joins() {
    let courses = || scan("c", &["name", "level"], vec![row!["DB", 1], row!["OS", 2], row!["ML", 3]]);
    let on = || col("e.course").eq(col("c.name"));
    for kind in [JoinKind::Semi, JoinKind::Anti, JoinKind::LeftOuter] {
        // dependent left side only
        check_rule(join_with(kind.clone(), select(exams(), corr("e")), courses(), on(), attrs(&[])));
        // dependent right side: D on both sides
        check_rule(join_with(kind.clone(), courses(), select(exams(), corr("e")), col("c.name").eq(col("e.course")), attrs(&[])));
        // only the predicate reads D
        check_rule(join_with(kind, exams(), courses(), on().and(col("c.level").lt(col("s.id"))), attrs(&[])));
    }
}

// ---------------------------------------------------------------------------
// Whole queries
// ---------------------------------------------------------------------------

/// The EXISTS case is handled by simple unnesting alone: no D needed.
#[test]
fn exists_is_simple_unnesting() {
    let q = dep_semi_join(students(), select(exams(), corr("e")), Expr::always());
    let out = check_decorrelate(&q);
    assert!(
        !explain(&out).contains("Π_set"),
        "simple unnesting should not introduce D:\n{}",
        explain(&out)
    );
}

/// Q1 from the 2015 paper: each student's best exams.
///
/// ```sql
/// select s.name, e.course
/// from students s, exams e
/// where s.id = e.sid and
///       e.grade = (select min(e2.grade) from exams e2 where s.id = e2.sid)
/// ```
///
/// The correlation sits below an aggregate, so it can't be pulled up: this
/// needs D.
#[test]
fn paper_q1_best_exams() {
    let outer = join(students(), exams(), col("s.id").eq(col("e.sid")));
    let sub = group_by(
        select(exams_as("e2"), col("s.id").eq(col("e2.sid"))),
        attrs(&[]),
        vec![("m", Agg::Min("e2.grade".into()))],
    );
    let q = project(
        select(dep_join(outer, sub, Expr::always()), col("e.grade").eq(col("m"))),
        attrs(&["s.name", "e.course"]),
    );
    let out = check_decorrelate(&q);
    println!("{}", explain_short(&out));
    // Ann's best is DB (twice, bag semantics), Bob's is DB.
    assert_eq!(run(&out).len(), 3);
}

/// Q2 from the 2015 paper, which no system could unnest at the time. The
/// subquery's correlation is a disjunction over s.id, s.major and s.year,
/// so it cannot be turned into an equi-join on a single attribute.
///
/// We use `min(...) + 1` where the paper has `avg(...) + 1`, because the
/// toy has no floating point. The structure is the same.
///
/// The query reads columns the book's tables leave out, so this test uses
/// its own copies of the tables with the paper's columns.
///
/// ```sql
/// select s.name, e.course
/// from students s, exams e
/// where s.id = e.sid and (s.major = 'CS' or s.major = 'Games Eng') and
///       e.grade >= (select min(e2.grade) + 1 from exams e2
///                   where s.id = e2.sid or
///                         (e2.curriculum = s.major and s.year > e2.date))
/// ```
#[test]
fn paper_q2_disjunctive_correlation() {
    let students = scan(
        "s",
        &["id", "name", "major", "year"],
        vec![
            row![1, "Ann", "CS", 2],
            row![2, "Bob", "Games Eng", 3],
            row![3, "Cid", "Math", 1],
            row![Value::Null, "Dee", "CS", 2],
        ],
    );
    let exams_as = |alias: &str| {
        scan(
            alias,
            &["sid", "course", "curriculum", "date", "grade"],
            vec![
                row![1, "DB", "CS", 1, 2],
                row![1, "DB", "CS", 1, 2],
                row![1, "OS", "CS", 2, 4],
                row![2, "DB", "Games Eng", 1, 1],
                row![2, "AI", "Games Eng", 2, 5],
                row![Value::Null, "AI", "CS", 1, 3],
            ],
        )
    };
    let outer = select(
        join(students, exams_as("e"), col("s.id").eq(col("e.sid"))),
        col("s.major").eq(lit("CS")).or(col("s.major").eq(lit("Games Eng"))),
    );
    let sub = map(
        group_by(
            select(
                exams_as("e2"),
                col("s.id").eq(col("e2.sid")).or(col("e2.curriculum")
                    .eq(col("s.major"))
                    .and(col("e2.date").lt(col("s.year")))),
            ),
            attrs(&[]),
            vec![("m0", Agg::Min("e2.grade".into()))],
        ),
        "m",
        col("m0").plus(lit(1)),
    );
    let q = project(
        select(dep_join(outer, sub, Expr::always()), col("m").lt(col("e.grade")).or(col("m").eq(col("e.grade")))),
        attrs(&["s.name", "e.course"]),
    );
    let out = check_decorrelate(&q);
    println!("{}", explain_short(&out));
    assert!(!run(&out).is_empty());
}

/// The count bug: students with no exams.
///
/// ```sql
/// select s.name from students s
/// where (select count(*) from exams e where e.sid = s.id) = 0
/// ```
///
/// Cid has no exams. Dee's id is NULL, so `e.sid = s.id` never holds and
/// her count is 0 too. A naive rewrite to `Γ_{e.sid; count(*)}` and an
/// inner join would lose both.
#[test]
fn count_bug() {
    let sub = group_by(select(exams(), corr("e")), attrs(&[]), vec![("n", Agg::CountStar)]);
    let q = project(
        select(dep_join(students(), sub, Expr::always()), col("n").eq(lit(0))),
        attrs(&["s.name"]),
    );
    let out = check_decorrelate(&q);
    let names: Vec<Value> = bag(&out).iter().map(|t| t.get("s.name").unwrap().clone()).collect();
    assert_eq!(names, vec![Value::from("Cid"), Value::from("Dee")]);
}

/// The count query after `decorrelate`, with the optional substitution step
/// from Neumann and Kemper 2015, §3.3: instead of joining `D` with `exams`,
/// compute `s.id` from `e.sid`. With `keep_filter`, `σ[e.sid = s.id]` stays
/// above the substitution.
fn count_query_with_substitution(keep_filter: bool) -> Rel {
    let substituted = map(exams(), "s.id", col("e.sid"));
    let input = if keep_filter { select(substituted, corr("e")) } else { substituted };
    let groups = group_by(input, attrs(&["s.id"]), vec![("n'", Agg::CountStar)]);
    let d = set_project(students(), attrs(&["s.id"]));
    let counts = project(
        map(
            join_with(JoinKind::LeftOuter, d, groups, Expr::always(), attrs(&["s.id"])),
            "n",
            col("n'").coalesce(lit(0)),
        ),
        attrs(&["n", "s.id"]),
    );
    project(
        select(
            join_with(JoinKind::Inner, students(), counts, Expr::always(), attrs(&["s.id"])),
            col("n").eq(lit(0)),
        ),
        attrs(&["s.name"]),
    )
}

/// The substitution is correct only while `σ[e.sid = s.id]` stays. Without
/// it, the exam with a NULL student id becomes a group with a NULL `s.id`,
/// which the IS-semantics join on `D` matches to Dee: her count becomes 1
/// and she drops out of the result.
#[test]
fn substitution_needs_the_filter_for_null() {
    let sub = group_by(select(exams(), corr("e")), attrs(&[]), vec![("n", Agg::CountStar)]);
    let q = project(
        select(dep_join(students(), sub, Expr::always()), col("n").eq(lit(0))),
        attrs(&["s.name"]),
    );
    assert_equivalent(&q, &count_query_with_substitution(true));
    let diff = assert_not_equivalent(&q, &count_query_with_substitution(false));
    let missing: Vec<Value> = diff.only_lhs.iter().map(|t| t.get("s.name").unwrap().clone()).collect();
    assert_eq!(missing, vec![Value::from("Dee")]);
    assert!(diff.only_rhs.is_empty());
}

/// Two levels of nesting, where the innermost subquery reads both the
/// middle (e.course) and the outer (s.id) query. The bottom-up algorithm
/// unnests the inner dependent join first; its D is computed from an expression
/// that still has s.id free, and the outer pass then pushes the outer D
/// through all of it.
///
/// Students with an exam on which nobody else did better:
///
/// ```sql
/// select s.name from students s
/// where exists (
///   select * from exams e
///   where e.sid = s.id and
///         e.grade <= (select min(e2.grade) from exams e2
///                     where e2.course = e.course and not (e2.sid = s.id)))
/// ```
#[test]
fn two_levels_of_nesting() {
    let inner = group_by(
        select(
            exams_as("e2"),
            col("e2.course").eq(col("e.course")).and(col("e2.sid").eq(col("s.id")).negate()),
        ),
        attrs(&[]),
        vec![("m", Agg::Min("e2.grade".into()))],
    );
    let middle = select(
        dep_join(select(exams(), corr("e")), inner, Expr::always()),
        col("e.grade").lt(col("m")).or(col("e.grade").eq(col("m"))),
    );
    let q = project(dep_semi_join(students(), middle, Expr::always()), attrs(&["s.name"]));
    let out = check_decorrelate(&q);
    println!("{}", explain_short(&out));
}

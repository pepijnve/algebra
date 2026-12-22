//! The plans of the magic-and-apply explainer: one correlated subquery,
//! unnested with a domain, as IBM's magic decorrelation and Neumann and
//! Kemper do, and with the Apply laws of Galindo-Legaria and Joshi; and one
//! subquery with a union, where the Apply laws copy the outer query and the
//! domain laws copy the domain.
//!
//! `cargo run` writes their diagrams to `../src/diagrams`. The tests check
//! that the diagrams are up to date, and that the results and row counts
//! are the ones the page quotes.

use cod::*;
use diagram::{svg_with, Glyphs, Options};
use std::path::PathBuf;

/// exams(sid, course, grade) under `alias`: the book's table. Ann (1) took
/// DB twice with the same grade, so the table has a duplicate row. The AI
/// exam with grade 3 has no student id.
pub fn exams(alias: &str) -> Rel {
    scan(
        alias,
        &["sid", "course", "grade"],
        vec![
            row![1, "DB", 2],
            row![1, "DB", 2],
            row![1, "OS", 4],
            row![2, "DB", 1],
            row![2, "AI", 5],
            row![Value::Null, "AI", 3],
        ],
    )
}

/// The subquery of the worst-grade query: the worst grade of the course of
/// the outer exam `e`.
///
/// ```sql
/// select max(e2.grade) from exams e2 where e2.course = e.course
/// ```
fn worst_of_course() -> Rel {
    group_by(
        select(exams("e2"), col("e2.course").eq(col("e.course"))),
        attrs(&[]),
        vec![("m", Agg::Max("e2.grade".into()))],
    )
}

/// The filter that keeps an exam with the worst grade of its course.
fn is_worst() -> Expr {
    col("e.grade").eq(col("m"))
}

/// The exams with the worst grade of their course:
///
/// ```sql
/// select e.* from exams e
/// where e.grade = (select max(e2.grade) from exams e2 where e2.course = e.course)
/// ```
pub fn worst_grade() -> Rel {
    select(
        dep_join(exams("e"), worst_of_course(), Expr::always()),
        is_worst(),
    )
}

/// The domain of the worst-grade query: the distinct courses of `exams e`.
pub fn course_domain() -> Rel {
    domain(set_project(exams("e"), attrs(&["e.course"])))
}

/// The worst-grade query after introducing the domain: the subquery is
/// computed once per course, and joined back to the exams on the course.
pub fn with_domain() -> Rel {
    let per_course = dep_join(course_domain(), worst_of_course(), Expr::always());
    select(
        join_with(
            JoinKind::Inner,
            exams("e"),
            per_course,
            Expr::always(),
            attrs(&["e.course"]),
        ),
        is_worst(),
    )
}

/// The worst-grade query with every dependent join removed by pushing the
/// domain down, as cod does it (Neumann and Kemper, 2015).
pub fn with_domain_unnested() -> Rel {
    decorrelate(&worst_grade())
}

/// The left outer join of the Apply plan: every exam with every exam of its
/// course.
pub fn apply_outer_join() -> Rel {
    left_outer_join(
        exams("e"),
        exams("e2"),
        col("e2.course").eq(col("e.course")),
    )
}

/// The worst-grade query unnested with Galindo-Legaria and Joshi's laws
/// (9) and (2), ignoring their condition that `exams e` has a key: the
/// outer join, grouped by every attribute of `exams e`.
pub fn with_apply() -> Rel {
    select(
        group_by(
            apply_outer_join(),
            attrs(&["e.sid", "e.course", "e.grade"]),
            vec![("m", Agg::Max("e2.grade".into()))],
        ),
        is_worst(),
    )
}

/// The join of the domain-unnested plan that the Apply plan's outer join
/// corresponds to: every course in the domain with every exam of it.
pub fn domain_join() -> Rel {
    join(
        course_domain(),
        exams("e2"),
        col("e2.course").eq(col("e.course")),
    )
}

/// The union subquery: the exams of the same course as `e`, and the exams
/// of the same student.
///
/// ```sql
/// select * from exams e2 where e2.course = e.course
/// union all
/// select * from exams e2 where e2.sid = e.sid
/// ```
fn same_course_or_student() -> Rel {
    union_all(
        select(exams("e2"), col("e2.course").eq(col("e.course"))),
        select(exams("e2"), col("e2.sid").eq(col("e.sid"))),
    )
}

/// Every exam, paired with each exam of the same course and each exam of
/// the same student, as a dependent join over the union.
pub fn pairs() -> Rel {
    dep_join(exams("e"), same_course_or_student(), Expr::always())
}

/// [`pairs`] after Galindo-Legaria and Joshi's laws (5) and (2): one join
/// with `exams e` for each branch of the union.
pub fn pairs_with_apply() -> Rel {
    union_all(
        join(
            exams("e"),
            exams("e2"),
            col("e2.course").eq(col("e.course")),
        ),
        join(exams("e"), exams("e2"), col("e2.sid").eq(col("e.sid"))),
    )
}

/// [`pairs`] with the dependent join removed by pushing the domain down,
/// as cod does it.
pub fn pairs_with_domain() -> Rel {
    decorrelate(&pairs())
}

/// Every diagram on the page, by the file name it is included as.
pub fn diagrams() -> Vec<(&'static str, Rel)> {
    vec![
        ("worst-grade", worst_grade()),
        ("with-domain", with_domain()),
        ("with-domain-unnested", with_domain_unnested()),
        ("with-apply", with_apply()),
        ("pairs", pairs()),
        ("pairs-with-apply", pairs_with_apply()),
        ("pairs-with-domain", pairs_with_domain()),
    ]
}

/// The directory the page includes the diagrams from.
pub fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../src/diagrams")
}

/// The diagram of `rel`, with outlined glyphs, so it looks the same
/// wherever the SVG is shown. Every plan on the page has at most one
/// domain, so the diagram calls it D, as the text does.
pub fn render(rel: &Rel) -> String {
    svg_with(
        rel,
        &Options::new(Glyphs::Outlines).domain_names(|_| Some("D".to_string())),
    )
}

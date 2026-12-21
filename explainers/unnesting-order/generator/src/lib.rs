//! The plans of the unnesting-order explainer: one two-level query, unnested
//! bottom-up with late and with early materialisation, and top-down, stage by
//! stage, with and without substitution.
//!
//! `cargo run` writes their diagrams to `../src/diagrams`. The tests check
//! that the diagrams are up to date, that every plan gives the query's rows,
//! and that the row counts are the ones the page quotes.

use cod::*;
use diagram::{svg_with, Glyphs, Options};
use std::path::PathBuf;
use std::rc::Rc;

const NAMES: [&str; 12] = [
    "Ann", "Bob", "Cid", "Dee", "Eva", "Fay", "Gus", "Hal", "Ida", "Jan", "Kim", "Lea",
];

/// The number of students in the data the page walks through.
pub const STUDENTS: i64 = 12;

/// The numbers of students in the page's table of how the work grows.
pub const SCALES: [i64; 3] = [12, 24, 48];

/// students(id, name, major): `n` students, every other one in CS, starting
/// with the first. The first 12 have names; the others are numbered.
pub fn students_of(n: i64) -> Rel {
    let rows = (0..n)
        .map(|i| {
            let name = match NAMES.get(i as usize) {
                Some(name) => name.to_string(),
                None => format!("Student {}", i + 1),
            };
            let major = if i % 2 == 0 { "CS" } else { "Math" };
            row![i + 1, name.as_str(), major]
        })
        .collect();
    scan("s", &["id", "name", "major"], rows)
}

/// exams(sid, course, grade) under `alias`, one row per attempt, for the
/// `n` students of [`students_of`]: there are `2n` courses, and student `i`
/// (counting from 0) sits the 3 consecutive courses from `2i` on, so each
/// student shares one course with the next. The first student retakes all
/// three, and every fourth student from the third on retakes their first.
pub fn exams_of(alias: &str, n: i64) -> Rel {
    let courses = 2 * n;
    let mut rows = Vec::new();
    for i in 0..n {
        for k in 0..3i64 {
            let course = format!("Course {}", (2 * i + k) % courses + 1);
            rows.push(row![i + 1, course.as_str(), 5 + (i + k) % 5]);
            if i == 0 || (i % 4 == 2 && k == 0) {
                rows.push(row![i + 1, course.as_str(), 6 + (i + k) % 4]);
            }
        }
    }
    scan(alias, &["sid", "course", "grade"], rows)
}

/// The students of the page's data: [`students_of`] with [`STUDENTS`].
pub fn students() -> Rel {
    students_of(STUDENTS)
}

/// The exams of the page's data: [`exams_of`] with [`STUDENTS`].
pub fn exams(alias: &str) -> Rel {
    exams_of(alias, STUDENTS)
}

/// CS students with a course they sat only once:
///
/// ```sql
/// select s.name from students s
/// where s.major = 'CS' and exists (
///   select * from exams e
///   where e.sid = s.id and (
///     select count(*) from exams e2
///     where e2.course = e.course and e2.sid = s.id) < 2)
/// ```
///
/// The filter accepts a count of 0, so an optimizer can't replace the outer
/// join of the count-bug fix with an inner join.
struct Query {
    outer_left: Rel,
    middle_left: Rel,
    inner_right: Rel,
}

/// The query on the data of `n` students.
fn query_of(n: i64) -> Query {
    let inner = col("e2.course")
        .eq(col("e.course"))
        .and(col("e2.sid").eq(col("s.id")));
    Query {
        outer_left: select(students_of(n), col("s.major").eq(lit("CS"))),
        middle_left: select(exams_of("e", n), col("e.sid").eq(col("s.id"))),
        inner_right: group_by(
            select(exams_of("e2", n), inner),
            attrs(&[]),
            vec![("n", Agg::CountStar)],
        ),
    }
}

/// The middle level's filter on the count of attempts, `n < 2`.
fn sat_once() -> Expr {
    col("n").lt(lit(2))
}

impl Query {
    /// The query, built around a given inner part.
    fn around(&self, inner: Rel) -> Rel {
        let exists = select(inner, sat_once());
        project(
            dep_semi_join(self.outer_left.clone(), exists, Expr::always()),
            attrs(&["s.name"]),
        )
    }

    fn inner(&self) -> Rel {
        dep_join(
            self.middle_left.clone(),
            self.inner_right.clone(),
            Expr::always(),
        )
    }
}

/// Every plan the page shows. "Stage 1" unnests the first dependent join of
/// the order, "stage 2" the second; late materialisation adds a third stage
/// that materialises the domains.
pub struct Plans {
    pub base: Rel,
    pub bottom_up_late_1: Rel,
    pub bottom_up_late_2: Rel,
    pub bottom_up_late_3: Rel,
    pub bottom_up_early_1: Rel,
    pub bottom_up_early_2: Rel,
    pub top_down_1: Rel,
    pub top_down_2: Rel,
    pub bottom_up_late_substituted: Rel,
    pub bottom_up_early_substituted: Rel,
    pub top_down_substituted: Rel,
}

impl Plans {
    pub fn new() -> Plans {
        let q = query_of(STUDENTS);
        let base = q.around(q.inner());
        let full = |order, when, substitute| decorrelate_with(&base, order, when, substitute);
        Plans {
            bottom_up_late_1: bottom_up_stage_1(&q, Materialise::Afterwards),
            bottom_up_late_2: full(Order::BottomUp, Materialise::Afterwards, Substitute::Never),
            bottom_up_late_3: materialise(&full(
                Order::BottomUp,
                Materialise::Afterwards,
                Substitute::Never,
            )),
            bottom_up_early_1: bottom_up_stage_1(&q, Materialise::Immediately),
            bottom_up_early_2: full(Order::BottomUp, Materialise::Immediately, Substitute::Never),
            top_down_1: top_down_stage_1(&q),
            top_down_2: materialise(&full(
                Order::TopDown,
                Materialise::Afterwards,
                Substitute::Never,
            )),
            bottom_up_late_substituted: materialise(&full(
                Order::BottomUp,
                Materialise::Afterwards,
                Substitute::Always,
            )),
            bottom_up_early_substituted: materialise(&full(
                Order::BottomUp,
                Materialise::Immediately,
                Substitute::Always,
            )),
            top_down_substituted: materialise(&full(
                Order::TopDown,
                Materialise::Afterwards,
                Substitute::Always,
            )),
            base,
        }
    }

    /// Every diagram on the page, by the file name it is included as.
    pub fn diagrams(&self) -> Vec<(&'static str, &Rel)> {
        vec![
            ("base", &self.base),
            ("bu1-late", &self.bottom_up_late_1),
            ("bu2-late-open", &self.bottom_up_late_2),
            ("bu2-late", &self.bottom_up_late_3),
            ("bu1-early", &self.bottom_up_early_1),
            ("bu2-early", &self.bottom_up_early_2),
            ("td1", &self.top_down_1),
            ("td2", &self.top_down_2),
            ("bu-late-subst", &self.bottom_up_late_substituted),
            ("bu-early-subst", &self.bottom_up_early_substituted),
            ("td-subst", &self.top_down_substituted),
        ]
    }
}

impl Default for Plans {
    fn default() -> Plans {
        Plans::new()
    }
}

/// The final plans without substitution on the data of `n` students, for the
/// page's table of how the work grows: bottom-up with late materialisation,
/// bottom-up with early materialisation, and top-down, each with its domains
/// materialised.
pub fn final_plans_of(n: i64) -> [Rel; 3] {
    let q = query_of(n);
    let base = q.around(q.inner());
    let full = |order, when| materialise(&decorrelate_with(&base, order, when, Substitute::Never));
    [
        full(Order::BottomUp, Materialise::Afterwards),
        full(Order::BottomUp, Materialise::Immediately),
        full(Order::TopDown, Materialise::Afterwards),
    ]
}

/// Bottom-up after the first pass: the inner dependent join unnested by
/// cod, the outer one still dependent.
fn bottom_up_stage_1(q: &Query, when: Materialise) -> Rel {
    q.around(decorrelate_with(
        &q.inner(),
        Order::BottomUp,
        when,
        Substitute::Never,
    ))
}

/// Top-down after the first pass: the outer dependent join unnested, and its
/// domain pushed down to the inner dependent join and into that join's left
/// side only (Neumann 2024, Lemma 4.18). cod has no way to stop after one
/// pass, so this plan is built by hand; a test checks that cod's top-down
/// run continues from it to the same final plan.
fn top_down_stage_1(q: &Query) -> Rel {
    let d = domain(set_project(q.outer_left.clone(), attrs(&["s.id"])));
    let middle = select(
        join(d, exams("e"), Expr::always()),
        col("e.sid").eq(col("s.id")),
    );
    let exists = select(
        dep_join(middle, q.inner_right.clone(), Expr::always()),
        sat_once(),
    );
    project(
        join_with(
            JoinKind::Semi,
            q.outer_left.clone(),
            exists,
            Expr::always(),
            attrs(&["s.id"]),
        ),
        attrs(&["s.name"]),
    )
}

/// The directory the page includes the diagrams from.
pub fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../src/diagrams")
}

/// The diagram of `rel`, with outlined glyphs, each domain named after its
/// attributes, as `D_{s.id}`, and [`note`]s on the nodes that need them.
pub fn render(rel: &Rel) -> String {
    let options = Options::new(Glyphs::Outlines)
        .domain_names(|d| {
            let attrs: Vec<String> = d
                .attrs()
                .iter()
                .map(|a| format!("\\mathrm{{{a}}}"))
                .collect();
            Some(format!("D_{{{}}}", attrs.join(", ")))
        })
        .notes(note);
    svg_with(rel, &options)
}

/// What `rel` means in this query, for the domains, the dependent joins,
/// and the joins that replace them. The diagram shows it after the node's
/// description, which says what the operator does.
///
/// cod's rewrites build most of these nodes, so they are recognised by
/// their kind and attributes, not by identity. The levels are named as on
/// the page: the outermost query over students, the middle level's EXISTS
/// over `exams e`, and the innermost count over `exams e2`.
pub fn note(rel: &Rel) -> Option<String> {
    let text = if let Some(d) = downcast::<Domain>(rel) {
        domain_note(d)?
    } else if let Some(j) = downcast::<DependentJoin>(rel) {
        match j.kind {
            JoinKind::Semi => {
                "The EXISTS: for each CS student, the middle level looks for an exam \
                 of theirs whose course they sat only once."
            }
            JoinKind::Inner => {
                "The innermost subquery: for each exam of the student, it counts the \
                 student's attempts at that exam's course."
            }
            _ => return None,
        }
        .to_string()
    } else {
        join_note(downcast::<Join>(rel)?, &rel.free())?
    };
    Some(format!("In this query: {text}"))
}

fn domain_note(d: &Domain) -> Option<String> {
    let attrs = d.attrs();
    let attrs: Vec<&str> = attrs.iter().map(String::as_str).collect();
    let text = match (attrs.as_slice(), d.free().is_empty()) {
        (["s.id"], _) => {
            "the ids of the CS students: the values of s.id that the subqueries \
             need from the outermost level."
        }
        (["e.course"], false) => {
            "the courses of one student's exams. It still reads s.id, which only \
             the outer pass can supply."
        }
        (["e.course"], true) => {
            "the courses of the middle level's exams, without the students who sat \
             them: those of the CS students, or with substitution those of every \
             student. Early materialisation crosses it with the domain of s.id, \
             which pairs every CS student with every one of these courses."
        }
        (["e.course", "s.id"], _) => {
            "each pair of a student and a course they sat: the values the \
             innermost subquery needs. Without substitution only the CS students' \
             pairs, with substitution every student's."
        }
        _ => return None,
    };
    Some(text.to_string())
}

/// A domain, read directly or through a materialised node.
fn is_domain(rel: &Rel) -> bool {
    let rel = match downcast::<Materialised>(rel) {
        Some(m) => &m.input,
        None => rel,
    };
    downcast::<Domain>(rel).is_some()
}

/// `free` are the free attributes of the join.
fn join_note(j: &Join, free: &Attrs) -> Option<String> {
    let natural: Vec<&str> = j.natural.iter().map(String::as_str).collect();
    let text = match (&j.kind, natural.as_slice()) {
        (JoinKind::Semi, ["s.id"]) => {
            "the EXISTS after unnesting. It keeps a CS student when the unnested \
             middle level produced a row for their id."
        }
        (JoinKind::LeftOuter, [_, ..]) => {
            "the count-bug fix. Every row of its left input gets a count, also one \
             for which exams e2 has no attempts. That row's count is NULL, which \
             the map above turns into 0."
        }
        (JoinKind::Inner, ["e.course", "s.id"]) => {
            "the innermost subquery after unnesting. It gives each exam the count \
             computed for its course and student."
        }
        (JoinKind::Inner, ["e.course"]) if !free.is_empty() => {
            "the innermost subquery after unnesting. It gives each exam of the \
             current student the count computed for its course."
        }
        (JoinKind::Inner, ["e.course"]) => {
            "the innermost subquery after unnesting. It gives each exam the counts \
             computed for its course, one for each student the domain pairs with \
             that course. The semi join above keeps the count of the exam's own \
             student."
        }
        (JoinKind::Inner, []) if is_domain(&j.left) && is_domain(&j.right) => {
            "the domain cross product. It pairs every CS student with every course \
             in the domain of e.course, so it grows with the number of students \
             times the number of courses."
        }
        _ => return None,
    };
    Some(text.to_string())
}

/// The work a plan does, as the page counts it: the rows every node of
/// `eliminate_cross_join(rel)` produces, added up. The pass turns each
/// selection on a cross product into a join, as an engine's optimizer does,
/// so that the count doesn't include rows that no engine computes. A
/// materialised node and everything below it count once; a domain node only
/// marks its input, so its own rows don't count, but its input counts at
/// every place that reads it. Otherwise the same count as `cost` in cod's
/// tests.
///
/// Panics if `rel` contains a dependent join.
pub fn cost(rel: &Rel) -> usize {
    fn go(rel: &Rel, counted: &mut Vec<Rel>) -> usize {
        if downcast::<Materialised>(rel).is_some() {
            if counted.iter().any(|m| Rc::ptr_eq(m, rel)) {
                return 0;
            }
            counted.push(rel.clone());
        }
        let own = if downcast::<Domain>(rel).is_some() {
            0
        } else {
            run(rel).len()
        };
        own + rel.inputs().iter().map(|i| go(i, counted)).sum::<usize>()
    }
    assert!(
        !contains_dependent_join(rel),
        "cost needs a plan without dependent joins"
    );
    go(&eliminate_cross_join(rel), &mut Vec::new())
}

/// The most rows any single node of `eliminate_cross_join(rel)` produces, a
/// domain node's own rows not counted. See [`cost`].
pub fn largest(rel: &Rel) -> usize {
    fn go(rel: &Rel) -> usize {
        let own = if downcast::<Domain>(rel).is_some() {
            0
        } else {
            run(rel).len()
        };
        rel.inputs().iter().map(go).fold(own, usize::max)
    }
    go(&eliminate_cross_join(rel))
}

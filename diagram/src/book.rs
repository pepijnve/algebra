//! The diagrams in the book. `cargo run` in this crate writes them to
//! `book/src/diagrams`, and a page includes one with
//! `{{#include diagrams/<name>.svg}}`. A test fails when a file there is out
//! of date.

use crate::{tree_svg, Glyphs, Options, Tree};
use cod::*;
use std::path::PathBuf;

/// The directory the book's diagrams are written to.
pub fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../book/src/diagrams")
}

/// Every diagram in the book, by file name without `.svg`.
pub fn diagrams() -> Vec<(&'static str, Tree)> {
    let q1 = paper_q1();
    vec![
        ("notation-arithmetic", arithmetic()),
        ("selection-predicate", predicate()),
        ("rewrite-start", book_tree(&rewrite_start())),
        ("rewrite-end", book_tree(&rewrite_end())),
        ("subqueries-exists", book_tree(&exists_query())),
        ("count-query", book_tree(&count_query())),
        (
            "count-decorrelated",
            book_tree(&decorrelate(&count_query())),
        ),
        ("beaten", book_tree(&beaten())),
        ("beaten-decorrelated", book_tree(&decorrelate(&beaten()))),
        ("nested", book_tree(&nested())),
        (
            "nested-bottom-up",
            book_tree(&materialise(&decorrelate(&nested()))),
        ),
        (
            "nested-bottom-up-early",
            book_tree(&decorrelate_with(
                &nested(),
                Order::BottomUp,
                Materialise::Immediately,
                Substitute::Never,
            )),
        ),
        (
            "nested-top-down",
            book_tree(&materialise(&decorrelate_with(
                &nested(),
                Order::TopDown,
                Materialise::Afterwards,
                Substitute::Never,
            ))),
        ),
        ("q1", Tree::of(&q1)),
        ("q1-decorrelated", Tree::of(&decorrelate(&q1))),
    ]
}

/// The SVG of a book diagram, with text glyphs for the book's fonts.
pub fn render(tree: &Tree) -> String {
    tree_svg(tree, Glyphs::Text)
}

/// `(a + b) · c`, the notation chapter's example of reading a tree, before
/// the book has introduced relations.
fn arithmetic() -> Tree {
    let var = |name: &str| Tree::leaf(name, &format!("The variable {name}."));
    let sum = Tree::new("+", "Adds a and b.", vec![var("a"), var("b")]);
    Tree::new("\\cdot", "Multiplies a + b by c.", vec![sum, var("c")])
}

/// `e.grade >= 8`, the selection chapter's predicate, drawn by hand because
/// `Tree::of` draws relational expressions and shows a predicate as a
/// subscript.
fn predicate() -> Tree {
    let attr = Tree::leaf(
        "\\mathrm{e.grade}",
        "Reads the attribute e.grade of the row.",
    );
    let constant = Tree::leaf("8", "The constant 8.");
    Tree::new(
        "\\geq",
        "True when e.grade is 8 or more.",
        vec![attr, constant],
    )
}

/// Q1 from the 2015 paper: each student's best exams.
///
/// ```sql
/// select s.name, e.course
/// from students s, exams e
/// where s.id = e.sid and
///       e.grade = (select max(e2.grade) from exams e2 where s.id = e2.sid)
/// ```
fn paper_q1() -> Rel {
    // A diagram shows only the expression, so the tables have no rows.
    let students = scan("s", &["id", "name", "major"], vec![]);
    let exams = |alias: &str| scan(alias, &["sid", "course", "grade"], vec![]);
    let outer = join(students, exams("e"), col("s.id").eq(col("e.sid")));
    let sub = group_by(
        select(exams("e2"), col("s.id").eq(col("e2.sid"))),
        attrs(&[]),
        vec![("m", Agg::Max("e2.grade".into()))],
    );
    project(
        select(
            dep_join(outer, sub, Expr::always()),
            col("e.grade").eq(col("m")),
        ),
        attrs(&["s.name", "e.course"]),
    )
}

/// The tree of `rel`, with the tables labelled as the book's formulas write
/// them. The book renames `students` to `s` and `exams` to `e` up front and
/// leaves that rename out of its formulas, so a scan of `s` is labelled
/// `students`, and one of `e` is labelled `exams`. A domain is named after
/// its attributes, as in `D_{s.id}`.
fn book_tree(rel: &Rel) -> Tree {
    fn relabel(tree: &mut Tree) {
        for (alias, table) in [("s", "students"), ("e", "exams")] {
            if tree.inputs.is_empty() && tree.latex == format!("\\mathrm{{{alias}}}") {
                tree.latex = format!("\\mathrm{{{table}}}");
                tree.title = format!(
                    "Scan: reads all rows of the table {table}, with its attributes renamed to {alias}."
                );
            }
        }
        // Another alias of exams, such as `e2`, is drawn as ρ_e2(exams).
        if tree.inputs.is_empty() && tree.latex == "\\mathrm{e2}" {
            tree.latex = "\\rho_{\\mathrm{e2}}(\\mathrm{exams})".to_string();
            tree.title =
                "Scan: reads all rows of the table exams, with its attributes renamed to e2."
                    .to_string();
        }
        tree.inputs.iter_mut().for_each(relabel);
    }
    let options = Options::new(Glyphs::Text).domain_names(|d| {
        let attrs: Vec<String> = d
            .attrs()
            .iter()
            .map(|a| format!("\\mathrm{{{a}}}"))
            .collect();
        Some(format!("D_{{{}}}", attrs.join(", ")))
    });
    let mut tree = Tree::with(rel, &options);
    relabel(&mut tree);
    tree
}

/// The book's `students` table, renamed to `s`, without rows.
fn students() -> Rel {
    scan("s", &["id", "name", "major"], vec![])
}

/// The book's `exams` table, renamed to `e`, without rows.
fn exams() -> Rel {
    scan("e", &["sid", "course", "grade"], vec![])
}

/// The query of the chapter "Rewriting a query", read literally from its
/// SQL:
///
/// ```sql
/// SELECT s.name
/// FROM students s, exams e
/// WHERE s.id = e.sid AND s.major = 'CS' AND e.grade >= 5
/// ```
fn rewrite_start() -> Rel {
    let on = col("s.id").eq(col("e.sid"));
    let cs = col("s.major").eq(lit("CS"));
    let passed = col("e.grade").ge(lit(5));
    project(
        select(
            join(students(), exams(), Expr::always()),
            on.and(cs).and(passed),
        ),
        attrs(&["s.name"]),
    )
}

/// The same query at the end of the chapter's rewrite: each filter on the
/// table it reads, a join on `s.id = e.sid`, and only the attributes the
/// query needs above each table.
fn rewrite_end() -> Rel {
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

/// The `EXISTS` query of the chapter "Correlated subqueries":
///
/// ```sql
/// SELECT * FROM students s
/// WHERE EXISTS (SELECT * FROM exams e WHERE e.sid = s.id)
/// ```
fn exists_query() -> Rel {
    let body = select(exams(), col("e.sid").eq(col("s.id")));
    dep_semi_join(students(), body, Expr::always())
}

/// The `count(*)` query of the introduction, which the chapter "The domain"
/// unnests:
///
/// ```sql
/// SELECT s.name FROM students s
/// WHERE (SELECT count(*) FROM exams e WHERE e.sid = s.id) = 0
/// ```
fn count_query() -> Rel {
    let sub = group_by(
        select(exams(), col("e.sid").eq(col("s.id"))),
        attrs(&[]),
        vec![("n", Agg::CountStar)],
    );
    project(
        select(
            dep_join(students(), sub, Expr::always()),
            col("n").eq(lit(0)),
        ),
        attrs(&["s.name"]),
    )
}

/// The query of the chapter "Unnesting through joins": for each student,
/// how often another exam in the same course got a better grade.
///
/// ```sql
/// SELECT s.name,
///        (SELECT count(*) FROM exams e JOIN exams e2
///           ON e2.course = e.course AND e2.grade > e.grade
///         WHERE e.sid = s.id) AS n
/// FROM students s
/// ```
///
/// The filter on `e.sid` is pushed into the left side of the join.
fn beaten() -> Rel {
    let e2 = scan("e2", &["sid", "course", "grade"], vec![]);
    let better = col("e2.course")
        .eq(col("e.course"))
        .and(col("e2.grade").gt(col("e.grade")));
    let pairs = join(select(exams(), col("e.sid").eq(col("s.id"))), e2, better);
    let sub = group_by(pairs, attrs(&[]), vec![("n", Agg::CountStar)]);
    project(
        dep_join(students(), sub, Expr::always()),
        attrs(&["s.name", "n"]),
    )
}

/// The query of the chapter "Nesting deeper": CS students with a course they
/// sat only once.
///
/// ```sql
/// SELECT s.name FROM students s
/// WHERE s.major = 'CS' AND EXISTS (
///   SELECT * FROM exams e
///   WHERE e.sid = s.id AND (
///     SELECT count(*) FROM exams e2
///     WHERE e2.course = e.course AND e2.sid = s.id) < 2)
/// ```
fn nested() -> Rel {
    let e2 = scan("e2", &["sid", "course", "grade"], vec![]);
    let attempts = group_by(
        select(
            e2,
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
        dep_semi_join(
            select(students(), col("s.major").eq(lit("CS"))),
            middle,
            Expr::always(),
        ),
        attrs(&["s.name"]),
    )
}

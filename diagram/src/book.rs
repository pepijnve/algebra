//! The diagrams in the book. `cargo run` in this crate writes them to
//! `book/src/diagrams`, and a page includes one with
//! `{{#include diagrams/<name>.svg}}`. A test fails when a file there is out
//! of date.

use crate::{tree_svg, Glyphs, Tree};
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

/// Q1 from the 2015 paper: each student's best exams.
///
/// ```sql
/// select s.name, e.course
/// from students s, exams e
/// where s.id = e.sid and
///       e.grade = (select min(e2.grade) from exams e2 where s.id = e2.sid)
/// ```
fn paper_q1() -> Rel {
    // A diagram shows only the expression, so the tables have no rows.
    let students = scan("s", &["id", "name", "major"], vec![]);
    let exams = |alias: &str| scan(alias, &["sid", "course", "grade"], vec![]);
    let outer = join(students, exams("e"), col("s.id").eq(col("e.sid")));
    let sub = group_by(
        select(exams("e2"), col("s.id").eq(col("e2.sid"))),
        attrs(&[]),
        vec![("m", Agg::Min("e2.grade".into()))],
    );
    project(
        select(
            dep_join(outer, sub, Expr::always()),
            col("e.grade").eq(col("m")),
        ),
        attrs(&["s.name", "e.course"]),
    )
}

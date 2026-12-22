//! The diagrams in `book/src/diagrams` match the expressions they draw.

use diagram::book;
use std::fs;

#[test]
fn book_diagrams_are_up_to_date() {
    let mut out_of_date = Vec::new();
    for (name, tree) in book::diagrams() {
        let path = book::dir().join(format!("{name}.svg"));
        let committed = fs::read_to_string(&path).unwrap_or_default();
        if committed != book::render(&tree) {
            out_of_date.push(path.display().to_string());
        }
    }
    assert!(
        out_of_date.is_empty(),
        "these diagrams are missing or out of date: {}; run `cargo run` in diagram to write them",
        out_of_date.join(", ")
    );
}

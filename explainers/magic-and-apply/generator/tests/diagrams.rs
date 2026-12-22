//! The diagrams in `../src/diagrams` match the plans they draw.

use magic_and_apply::{diagrams, dir, render};
use std::fs;

#[test]
fn diagrams_are_up_to_date() {
    let mut out_of_date = Vec::new();
    for (name, rel) in diagrams() {
        let path = dir().join(format!("{name}.svg"));
        let committed = fs::read_to_string(&path).unwrap_or_default();
        if committed != render(&rel) {
            out_of_date.push(path.display().to_string());
        }
    }
    assert!(
        out_of_date.is_empty(),
        "these diagrams are missing or out of date: {}; run `cargo run` in \
         explainers/magic-and-apply/generator to write them",
        out_of_date.join(", ")
    );
}

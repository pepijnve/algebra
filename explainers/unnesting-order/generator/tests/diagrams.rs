//! The diagrams in `../src/diagrams` match the plans they draw, and the
//! nodes a reader needs the query's meaning for have a note.

use cod::*;
use std::fs;
use unnesting_order::{dir, note, render, Plans};

#[test]
fn diagrams_are_up_to_date() {
    let plans = Plans::new();
    let mut out_of_date = Vec::new();
    for (name, rel) in plans.diagrams() {
        let path = dir().join(format!("{name}.svg"));
        let committed = fs::read_to_string(&path).unwrap_or_default();
        if committed != render(rel) {
            out_of_date.push(path.display().to_string());
        }
    }
    assert!(
        out_of_date.is_empty(),
        "these diagrams are missing or out of date: {}; run `cargo run` in \
         explainers/unnesting-order/generator to write them",
        out_of_date.join(", ")
    );
}

/// The nodes a reader needs the query's meaning for: the domains, the
/// dependent joins, the joins on a domain, and the cross product of two.
fn needs_note(rel: &Rel) -> bool {
    let domain = |rel: &Rel| match downcast::<Materialised>(rel) {
        Some(m) => downcast::<Domain>(&m.input).is_some(),
        None => downcast::<Domain>(rel).is_some(),
    };
    downcast::<Domain>(rel).is_some()
        || downcast::<DependentJoin>(rel).is_some()
        || downcast::<Join>(rel)
            .is_some_and(|j| !j.natural.is_empty() || (domain(&j.left) && domain(&j.right)))
}

#[test]
fn every_domain_and_join_on_one_has_a_note() {
    fn missing(rel: &Rel, out: &mut Vec<String>) {
        if needs_note(rel) && note(rel).is_none() {
            out.push(rel.label());
        }
        for input in rel.inputs() {
            missing(&input, out);
        }
    }
    let plans = Plans::new();
    for (name, rel) in plans.diagrams() {
        let mut out = Vec::new();
        missing(rel, &mut out);
        assert!(out.is_empty(), "{name}: no note for {out:?}");
    }
}

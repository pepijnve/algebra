//! SVGs with outlined glyphs can be put in one HTML page together.

use cod::*;
use diagram::{svg, Glyphs};
use std::collections::BTreeSet;

/// The values of every `attr="…"` in `svg`.
fn attribute_values(svg: &str, attr: &str) -> Vec<String> {
    let pattern = format!(r#" {attr}=""#);
    svg.split(&pattern)
        .skip(1)
        .map(|rest| rest[..rest.find('"').unwrap()].to_string())
        .collect()
}

fn ids(svg: &str) -> Vec<String> {
    attribute_values(svg, "id")
}

fn two_diagrams() -> (String, String) {
    let s = scan("s", &["id", "name"], vec![]);
    let e = scan("e", &["sid", "course"], vec![]);
    let joined = join(s.clone(), e.clone(), col("s.id").eq(col("e.sid")));
    let selected = select(e, col("e.course").eq(lit("DB")));
    (
        svg(&joined, Glyphs::Outlines),
        svg(&selected, Glyphs::Outlines),
    )
}

#[test]
fn every_reference_resolves_within_its_own_diagram() {
    let (a, b) = two_diagrams();
    for svg in [&a, &b] {
        let defined: BTreeSet<String> = ids(svg).into_iter().collect();
        assert_eq!(defined.len(), ids(svg).len(), "an id is defined twice");
        for href in attribute_values(svg, "href") {
            let id = href.strip_prefix('#').expect("a reference within the SVG");
            assert!(defined.contains(id), "#{id} is not defined in {svg}");
        }
    }
}

#[test]
fn two_diagrams_share_no_ids() {
    let (a, b) = two_diagrams();
    let a: BTreeSet<String> = ids(&a).into_iter().collect();
    let b: BTreeSet<String> = ids(&b).into_iter().collect();
    assert!(!a.is_empty() && !b.is_empty());
    assert!(a.is_disjoint(&b), "shared ids: {:?}", a.intersection(&b));
}

/// The glyph definitions set no colour, so that a page can colour the
/// glyphs, for example in a dark theme, through the `fill` they inherit.
#[test]
fn glyph_definitions_leave_the_colour_to_where_they_are_used() {
    let (a, _) = two_diagrams();
    let defs = &a[a.find("<defs>").unwrap()..a.find("</defs>").unwrap()];
    assert!(!defs.contains(" fill=\""), "{defs}");
}

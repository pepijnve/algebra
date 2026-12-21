//! Domains named by the caller.

use cod::*;
use diagram::{svg, svg_with, Glyphs, Options};

/// The number of `<text>` glyphs that draw `ch`. With `Glyphs::Text`, every
/// character of a label is one `<text>` element.
fn glyphs_of(svg: &str, ch: char) -> usize {
    svg.matches(&format!(">{ch}</text>")).count()
}

/// Each student's number of exams, as a scalar subquery. Its domain is read
/// twice, by the count-bug fix, so materialising it gives a materialised
/// node and a second reference to it.
fn plan() -> Rel {
    let s = scan("s", &["id", "name"], vec![]);
    let e = scan("e", &["sid", "course"], vec![]);
    let count = group_by(
        select(e, col("e.sid").eq(col("s.id"))),
        attrs(&[]),
        vec![("n", Agg::CountStar)],
    );
    materialise(&decorrelate(&dep_join(s, count, Expr::always())))
}

#[test]
fn a_named_domain_is_labelled_with_its_name_everywhere() {
    let plan = plan();
    let numbered = svg(&plan, Glyphs::Text);
    let named = svg_with(
        &plan,
        &Options::new(Glyphs::Text).domain_names(|_| Some("\\Omega".to_string())),
    );

    assert_eq!(glyphs_of(&numbered, 'Ω'), 0);
    assert!(glyphs_of(&numbered, '1') > 0, "the domain is numbered");
    // The domain, the materialised node over it, and the second reference.
    assert_eq!(glyphs_of(&named, 'Ω'), 3);
    assert_eq!(glyphs_of(&named, '1'), 0, "a named domain has no number");
}

#[test]
fn unnamed_domains_are_numbered_as_without_names() {
    let plan = plan();
    assert_eq!(
        svg_with(&plan, &Options::new(Glyphs::Text).domain_names(|_| None)),
        svg(&plan, Glyphs::Text)
    );
}

/// The `font-size` of every `<text>` glyph that draws `ch`.
fn sizes_of(svg: &str, ch: char) -> Vec<String> {
    svg.split("<text")
        .filter(|t| t.contains(&format!(">{ch}</text>")))
        .map(|t| {
            let rest = &t[t.find("font-size=\"").unwrap() + 11..];
            rest[..rest.find('"').unwrap()].to_string()
        })
        .collect()
}

/// A name such as `D_{s.id}` has a subscript of its own, so a materialised
/// node writes it at the size of the label, not as a subscript.
#[test]
fn a_materialised_node_writes_the_name_at_the_size_of_the_label() {
    let named = svg_with(
        &plan(),
        &Options::new(Glyphs::Text).domain_names(|_| Some("\\Omega".to_string())),
    );
    let sizes = sizes_of(&named, 'Ω');
    assert_eq!(sizes.len(), 3);
    assert!(sizes.iter().all(|s| *s == sizes[0]), "sizes: {sizes:?}");
}

/// A domain that two places read, and that isn't materialised: the
/// diagram draws it once, and a reference at the second place.
#[test]
fn a_shared_domain_is_drawn_once_and_referenced_elsewhere() {
    let s = scan("s", &["id", "name"], vec![]);
    let e = scan("e", &["sid", "course"], vec![]);
    let count = group_by(
        select(e, col("e.sid").eq(col("s.id"))),
        attrs(&[]),
        vec![("n", Agg::CountStar)],
    );
    let plan = decorrelate(&dep_join(s, count, Expr::always()));
    let named = svg_with(
        &plan,
        &Options::new(Glyphs::Text).domain_names(|_| Some("\\Omega".to_string())),
    );
    assert_eq!(glyphs_of(&named, 'Ω'), 2);
    assert_eq!(glyphs_of(&named, '→'), 1);
}

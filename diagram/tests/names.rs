//! Domains named by the caller.

use cod::*;
use diagram::{svg, svg_named, Glyphs};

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
    let named = svg_named(&plan, Glyphs::Text, |_| Some("\\Omega".to_string()));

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
        svg_named(&plan, Glyphs::Text, |_| None),
        svg(&plan, Glyphs::Text)
    );
}

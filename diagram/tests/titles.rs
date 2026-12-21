//! Each label has a title that says what the node does.

use cod::*;
use diagram::{svg, svg_with, Glyphs, Options};
use std::rc::Rc;

/// The text of every `<title>` in `svg`, in the order they appear.
fn titles(svg: &str) -> Vec<String> {
    svg.split("<title>")
        .skip(1)
        .map(|rest| rest[..rest.find("</title>").unwrap()].to_string())
        .collect()
}

#[test]
fn each_label_has_the_description_of_its_node() {
    let s = scan("s", &["id"], vec![]);
    let e = scan("e", &["sid"], vec![]);
    let pred = col("s.id").eq(col("e.sid"));
    let q = join(s.clone(), e.clone(), pred);
    assert_eq!(
        titles(&svg(&q, Glyphs::Outlines)),
        [q.describe(), s.describe(), e.describe()]
    );
}

#[test]
fn a_note_follows_the_description_of_its_node() {
    let s = scan("s", &["id"], vec![]);
    let e = scan("e", &["sid"], vec![]);
    let q = join(s.clone(), e, col("s.id").eq(col("e.sid")));
    let options =
        Options::new(Glyphs::Text).notes(|rel| Rc::ptr_eq(rel, &s).then(|| "The students.".into()));
    let titles = titles(&svg_with(&q, &options));
    assert_eq!(titles[1], format!("{}\nThe students.", s.describe()));
    assert_eq!(titles[0], q.describe(), "other nodes have no note");
}

#[test]
fn a_reference_says_it_is_one() {
    // The count-bug fix reads the domain twice.
    let s = scan("s", &["id"], vec![]);
    let e = scan("e", &["sid"], vec![]);
    let count = group_by(
        select(e, col("e.sid").eq(col("s.id"))),
        attrs(&[]),
        vec![("n", Agg::CountStar)],
    );
    let plan = decorrelate(&dep_join(s, count, Expr::always()));
    let domain_titles: Vec<String> = titles(&svg(&plan, Glyphs::Text))
        .into_iter()
        .filter(|t| t.starts_with("Domain:"))
        .collect();
    assert_eq!(domain_titles.len(), 2);
    assert!(!domain_titles[0].contains("The same node"));
    assert!(domain_titles[1].contains("The same node"));
}

#[test]
fn titles_are_escaped() {
    let e = scan("e", &["grade"], vec![]);
    let q = select(e, col("e.grade").lt(lit(5)));
    assert!(svg(&q, Glyphs::Text).contains(
        "<title>Selection: keeps the rows of its input where e.grade &lt; 5 is true.</title>"
    ));
}

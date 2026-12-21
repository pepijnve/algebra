//! What the page says about the plans: every plan gives the query's rows,
//! and the row counts are the ones the page quotes. A change to cod that
//! changes them fails here, so the text has to be updated with it. The
//! stages come from cod's `decorrelate_steps`, which cod's own tests check.

use cod::*;
use unnesting_order::{cost, exams, final_plans_of, largest, Plans, SCALES};

fn names(ns: &[&str]) -> Vec<Tuple> {
    bag(&scan("s", &["name"], ns.iter().map(|n| row![*n]).collect()))
}

#[test]
fn every_plan_returns_every_cs_student_but_ann() {
    let plans = Plans::new();
    for (name, rel) in plans.diagrams() {
        assert_eq!(
            bag(rel),
            names(&["Cid", "Eva", "Gus", "Ida", "Kim"]),
            "{name}"
        );
    }
}

#[test]
fn exams_has_42_rows() {
    assert_eq!(run(&exams("e")).len(), 42);
}

/// The table in "The work each plan does": rows over all nodes, and the
/// largest node, with each selection on a cross product run as a join.
#[test]
fn the_row_counts_are_the_ones_on_the_page() {
    let plans = Plans::new();
    let counts = |rel: &Rel| (cost(rel), largest(rel));
    assert_eq!(counts(&plans.bottom_up_late_3), (395, 42));
    assert_eq!(counts(&plans.bottom_up_early_2), (1241, 216));
    assert_eq!(counts(&plans.top_down_2), (400, 42));
    assert_eq!(cost(&plans.bottom_up_late_substituted), 705);
    assert_eq!(cost(&plans.bottom_up_early_substituted), 1541);
    assert_eq!(cost(&plans.top_down_substituted), 736);
}

/// The table of how the work grows: rows over all nodes of the three plans
/// without substitution, for each number of students, and the plans give
/// the query's rows at every size.
#[test]
fn the_growth_table_is_the_one_on_the_page() {
    let work: Vec<[usize; 3]> = SCALES
        .iter()
        .map(|&n| {
            let plans = final_plans_of(n);
            for rel in &plans {
                assert_eq!(bag(rel), bag(&plans[2]), "{n} students");
            }
            plans.map(|rel| cost(&rel))
        })
        .collect();
    assert_eq!(
        work,
        vec![[395, 1241, 400], [779, 4349, 784], [1547, 16181, 1552]]
    );
}

//! What the page says about the plans: every plan gives the query's rows,
//! the stages are stages of cod's own runs, and the row counts are the ones
//! the page quotes. A change to cod that changes them fails here, so the
//! text has to be updated with it.

use cod::*;
use unnesting_order::{cost, exams, largest, Plans};

fn names(ns: &[&str]) -> Vec<Tuple> {
    bag(&scan("s", &["name"], ns.iter().map(|n| row![*n]).collect()))
}

#[test]
fn every_plan_returns_ann_eva_and_ida() {
    let plans = Plans::new();
    for (name, rel) in plans.diagrams() {
        assert_eq!(bag(rel), names(&["Ann", "Eva", "Ida"]), "{name}");
    }
}

#[test]
fn exams_has_42_rows() {
    assert_eq!(run(&exams("e")).len(), 42);
}

/// Each first stage leads to the same final plan as unnesting the base
/// query in one run, so it is a stage of what cod does.
#[test]
fn the_first_stages_continue_to_cods_final_plans() {
    let plans = Plans::new();
    let continue_from = |rel: &Rel, order, when| {
        explain_short(&decorrelate_with(rel, order, when, Substitute::Never))
    };
    let at_once = |order, when| continue_from(&plans.base, order, when);

    for (stage_1, order, when) in [
        (
            &plans.bottom_up_late_1,
            Order::BottomUp,
            Materialise::Afterwards,
        ),
        (
            &plans.bottom_up_early_1,
            Order::BottomUp,
            Materialise::Immediately,
        ),
        (&plans.top_down_1, Order::TopDown, Materialise::Afterwards),
    ] {
        assert_eq!(
            continue_from(stage_1, order, when),
            at_once(order, when),
            "{order:?}, {when:?}"
        );
    }
}

/// The table in "The work each plan does": rows over all nodes, and the
/// largest node, with each selection on a cross product run as a join.
#[test]
fn the_row_counts_are_the_ones_on_the_page() {
    let plans = Plans::new();
    let counts = |rel: &Rel| (cost(rel), largest(rel));
    assert_eq!(counts(&plans.bottom_up_late_3), (402, 60));
    assert_eq!(counts(&plans.bottom_up_early_2), (888, 252));
    assert_eq!(counts(&plans.top_down_2), (378, 42));
    assert_eq!(cost(&plans.bottom_up_late_substituted), 726);
    assert_eq!(cost(&plans.bottom_up_early_substituted), 1002);
    assert_eq!(cost(&plans.top_down_substituted), 714);
}

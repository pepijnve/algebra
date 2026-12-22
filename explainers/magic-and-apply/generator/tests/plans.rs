//! What the page says about the plans: which rows each one returns, and the
//! row counts it quotes. A change to cod that changes them fails here, so
//! the text has to be updated with it.

use cod::*;
use magic_and_apply::*;

#[test]
fn the_query_returns_both_of_anns_db_exams_her_os_exam_and_bobs_ai_exam() {
    assert_eq!(
        show(&bag(&worst_grade())),
        "\
[e.course: 'AI', e.grade: 5, e.sid: 2, m: 5]
[e.course: 'DB', e.grade: 2, e.sid: 1, m: 2]
[e.course: 'DB', e.grade: 2, e.sid: 1, m: 2]
[e.course: 'OS', e.grade: 4, e.sid: 1, m: 4]
"
    );
}

#[test]
fn introducing_the_domain_and_pushing_it_down_keep_the_result() {
    assert_eq!(bag(&with_domain()), bag(&worst_grade()));
    let unnested = with_domain_unnested();
    assert!(!contains_dependent_join(&unnested));
    assert_eq!(bag(&unnested), bag(&worst_grade()));
}

#[test]
fn the_domain_has_three_courses_for_six_exams() {
    assert_eq!(bag(&course_domain()).len(), 3);
    assert_eq!(bag(&exams("e")).len(), 6);
}

/// Without a key on `exams e`, the group by merges Ann's two DB exams.
#[test]
fn the_apply_plan_without_a_key_keeps_one_of_anns_db_exams() {
    assert_eq!(
        show(&bag(&with_apply())),
        "\
[e.course: 'AI', e.grade: 5, e.sid: 2, m: 5]
[e.course: 'DB', e.grade: 2, e.sid: 1, m: 2]
[e.course: 'OS', e.grade: 4, e.sid: 1, m: 4]
"
    );
}

#[test]
fn the_apply_outer_join_has_14_rows_and_the_join_with_the_domain_6() {
    assert_eq!(run(&apply_outer_join()).len(), 14);
    assert_eq!(run(&domain_join()).len(), 6);
}

#[test]
fn both_unnestings_of_the_union_keep_its_27_rows() {
    let pairs = bag(&pairs());
    assert_eq!(pairs.len(), 27);
    assert_eq!(bag(&pairs_with_apply()), pairs);
    let with_domain = pairs_with_domain();
    assert!(!contains_dependent_join(&with_domain));
    assert_eq!(bag(&with_domain), pairs);
}

/// Ann's two DB exams give one pair of course and student id.
#[test]
fn the_domain_of_the_union_has_five_pairs() {
    let d = set_project(exams("e"), attrs(&["e.course", "e.sid"]));
    assert_eq!(bag(&d).len(), 5);
}

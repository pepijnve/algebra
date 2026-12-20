#![allow(dead_code)]
//! Shared test data and helpers.

use cod::*;

/// Check an equivalence `lhs ≡ rhs` by evaluating both sides to bags.
/// On failure, print both expressions and both results.
pub fn assert_equivalent(lhs: &Rel, rhs: &Rel) {
    let (l, r) = (bag(lhs), bag(rhs));
    assert!(
        l == r,
        "not equivalent\n\nlhs expression:\n{}\nrhs expression:\n{}\nlhs result:\n{}\nrhs result:\n{}",
        explain(lhs),
        explain(rhs),
        show(&l),
        show(&r)
    );
}

/// students(id, name, major, year), from the 2015 paper's running example.
/// Includes a student with a NULL id.
pub fn students() -> Rel {
    scan(
        "s",
        &["id", "name", "major", "year"],
        vec![
            row![1, "Ann", "CS", 2],
            row![2, "Bob", "Games Eng", 3],
            row![3, "Cid", "Math", 1],
            row![Value::Null, "Dee", "CS", 2],
        ],
    )
}

/// exams(sid, course, curriculum, date, grade). Ann took one course twice
/// (a duplicate row); Cid took nothing; one exam has a NULL student id.
pub fn exams() -> Rel {
    exams_as("e")
}

/// exams under its own name, as stored: exams.sid, exams.course, ...
pub fn exams_table() -> Rel {
    exams_as("exams")
}

/// The same exams under another alias, e.g. `e2` for a subquery.
pub fn exams_as(alias: &str) -> Rel {
    scan(
        alias,
        &["sid", "course", "curriculum", "date", "grade"],
        vec![
            row![1, "DB", "CS", 1, 2],
            row![1, "DB", "CS", 1, 2],
            row![1, "OS", "CS", 2, 4],
            row![2, "DB", "Games Eng", 1, 1],
            row![2, "AI", "Games Eng", 2, 5],
            row![Value::Null, "AI", "CS", 1, 3],
        ],
    )
}

/// lineitem, twice under two aliases, for the TPC-H Q21 fragment.
pub fn lineitem(alias: &str) -> Rel {
    scan(
        alias,
        &["okey", "item"],
        vec![
            row![10, 1],
            row![10, 2],
            row![20, 1],
            row![30, 1],
            row![30, 1],
            row![Value::Null, 7],
        ],
    )
}

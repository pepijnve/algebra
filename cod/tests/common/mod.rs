#![allow(dead_code)]
//! Shared test data and helpers.

use cod::*;
use std::rc::Rc;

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

/// The rows two bags don't share, counting copies: a row that appears three
/// times in `lhs` and once in `rhs` is in `only_lhs` twice.
#[derive(Debug, PartialEq)]
pub struct BagDifference {
    pub only_lhs: Vec<Tuple>,
    pub only_rhs: Vec<Tuple>,
}

/// Check that a rewrite is incorrect: `lhs` and `rhs` give different bags.
/// Prints the rows that differ, so the text can quote them, and returns
/// them, so a test can assert which named row is missing or extra.
pub fn assert_not_equivalent(lhs: &Rel, rhs: &Rel) -> BagDifference {
    let (l, r) = (bag(lhs), bag(rhs));
    assert!(
        l != r,
        "expected different results, but both sides return the same bag\n\nlhs expression:\n{}\nrhs expression:\n{}\nresult:\n{}",
        explain(lhs),
        explain(rhs),
        show(&l)
    );
    let diff = bag_difference(&l, &r);
    print!(
        "only in lhs:\n{}only in rhs:\n{}",
        show(&diff.only_lhs),
        show(&diff.only_rhs)
    );
    diff
}

/// Both multiset differences of two sorted bags, in one merge pass.
fn bag_difference(l: &[Tuple], r: &[Tuple]) -> BagDifference {
    let mut diff = BagDifference {
        only_lhs: vec![],
        only_rhs: vec![],
    };
    let (mut i, mut j) = (0, 0);
    while i < l.len() || j < r.len() {
        if j == r.len() || (i < l.len() && l[i] < r[j]) {
            diff.only_lhs.push(l[i].clone());
            i += 1;
        } else if i == l.len() || r[j] < l[i] {
            diff.only_rhs.push(r[j].clone());
            j += 1;
        } else {
            i += 1;
            j += 1;
        }
    }
    diff
}

/// The work a plan does: the number of rows each node produces, added up.
/// A [`Materialised`] node and everything below it count once, wherever it
/// appears, because it computes its rows once. A [`Domain`] node only marks
/// its input, so its own rows don't count; its input counts wherever it
/// appears. It counts rows, not time: it ignores that every join is a
/// nested loop.
///
/// `rel` must contain no dependent join, so that every node is closed and
/// is evaluated once for each place it appears.
pub fn cost(rel: &Rel) -> usize {
    fn go(rel: &Rel, counted: &mut Vec<Rel>) -> usize {
        if downcast::<Materialised>(rel).is_some() {
            if counted.iter().any(|m| Rc::ptr_eq(m, rel)) {
                return 0;
            }
            counted.push(rel.clone());
        }
        let own = if downcast::<Domain>(rel).is_some() {
            0
        } else {
            run(rel).len()
        };
        own + rel.inputs().iter().map(|i| go(i, counted)).sum::<usize>()
    }
    assert!(
        !contains_dependent_join(rel),
        "cost needs a plan without dependent joins:\n{}",
        explain(rel)
    );
    go(rel, &mut Vec::new())
}

/// students(id, name, major), adapted from the 2015 paper's running example,
/// with only the columns the book reads. Includes a student with a NULL id.
pub fn students() -> Rel {
    students_as("s")
}

/// The same students under another alias, e.g. `t` for a subquery.
pub fn students_as(alias: &str) -> Rel {
    scan(
        alias,
        &["id", "name", "major"],
        vec![
            row![1, "Ann", "CS"],
            row![2, "Bob", "Games Eng"],
            row![3, "Cid", "Math"],
            row![Value::Null, "Dee", "CS"],
        ],
    )
}

/// exams(sid, course, date, grade). Ann took DB twice, failing the first
/// time; Cid took nothing; one exam has a NULL student id.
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
        &["sid", "course", "date", "grade"],
        vec![
            row![1, "DB", "2025-02-10", 4],
            row![1, "DB", "2025-07-14", 8],
            row![1, "OS", "2025-02-12", 6],
            row![2, "DB", "2025-02-10", 9],
            row![2, "AI", "2025-07-16", 4],
            row![Value::Null, "AI", "2025-07-16", 7],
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

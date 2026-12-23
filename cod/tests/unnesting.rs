//! General unnesting: the push-down rules, and whole queries decorrelated by
//! [`decorrelate`]. Every test evaluates the original and the rewritten
//! expression and checks they give the same bag.

mod common;
use cod::ops::Agg;
use cod::*;
use common::*;

/// Every order, with every time to materialise the domains, with and without
/// substitution.
const VARIANTS: [(Order, Materialise, Substitute); 8] = {
    use Materialise::*;
    use Order::*;
    use Substitute::*;
    [
        (BottomUp, Afterwards, Never),
        (BottomUp, Immediately, Never),
        (TopDown, Afterwards, Never),
        (TopDown, Immediately, Never),
        (BottomUp, Afterwards, Always),
        (BottomUp, Immediately, Always),
        (TopDown, Afterwards, Always),
        (TopDown, Immediately, Always),
    ]
};

/// Decorrelate `rel` with one variant, and check that no dependent join is
/// left and that the result is unchanged, before and after [`materialise`].
/// Returns the rewritten expression, before [`materialise`].
fn check_decorrelate_with(
    rel: &Rel,
    order: Order,
    when: Materialise,
    substitute: Substitute,
) -> Rel {
    let out = decorrelate_with(rel, order, when, substitute);
    assert!(
        !contains_dependent_join(&out),
        "{order:?}, {when:?}, {substitute:?}: a dependent join is left:\n{}",
        explain(&out)
    );
    assert_equivalent(rel, &out);
    assert_equivalent(rel, &materialise(&out));
    check_steps(rel, order, when, substitute, &out);
    out
}

/// Check that [`decorrelate_steps`] ends with `out`, the plan that
/// [`decorrelate_with`] gives, that every step returns the same rows as
/// `rel`, and that every step has fewer dependent joins than the one before.
fn check_steps(rel: &Rel, order: Order, when: Materialise, substitute: Substitute, out: &Rel) {
    let steps = decorrelate_steps(rel, order, when, substitute);
    let variant = format!("{order:?}, {when:?}, {substitute:?}");
    assert_eq!(
        explain_short(steps.last().unwrap()),
        explain_short(out),
        "{variant}: the last step isn't decorrelate_with's plan"
    );
    let mut before = dependent_joins(rel);
    for step in &steps {
        assert_equivalent(rel, step);
        let now = dependent_joins(step);
        assert!(
            now < before,
            "{variant}: a step removed no dependent join:\n{}",
            explain(step)
        );
        before = now;
    }
}

/// The number of dependent join nodes in `rel`, each node counted once
/// however many places hold it.
fn dependent_joins(rel: &Rel) -> usize {
    fn go(rel: &Rel, seen: &mut Vec<Rel>) -> usize {
        if seen.iter().any(|r| std::rc::Rc::ptr_eq(r, rel)) {
            return 0;
        }
        seen.push(rel.clone());
        let own = usize::from(downcast::<DependentJoin>(rel).is_some());
        own + rel.inputs().iter().map(|i| go(i, seen)).sum::<usize>()
    }
    go(rel, &mut Vec::new())
}

/// Check every variant with [`check_decorrelate_with`]. Returns the
/// expression [`decorrelate`] gives.
fn check_decorrelate(rel: &Rel) -> Rel {
    for (order, when, substitute) in VARIANTS {
        check_decorrelate_with(rel, order, when, substitute);
    }
    decorrelate(rel)
}

// ---------------------------------------------------------------------------
// The push-down rules, one at a time:  D ⋈dep T  ≡  push_down(D, T)
// ---------------------------------------------------------------------------

/// The domain: distinct (s.id, s.major) bindings, NULL id included.
fn d() -> Rel {
    set_project(students(), attrs(&["s.id", "s.major"]))
}

fn check_rule(t: Rel) {
    let d = d();
    let rewritten = push_down(&d, &t);
    assert!(
        !contains_dependent_join(&rewritten),
        "{}",
        explain(&rewritten)
    );
    assert_equivalent(&dep_join(d, t, Expr::always()), &rewritten);
}

/// `e.sid = s.id`: the usual correlation.
fn corr(e: &str) -> Expr {
    col(&format!("{e}.sid")).eq(col("s.id"))
}

#[test]
fn rule_independent_subtree_becomes_cross_product() {
    check_rule(select(exams(), col("e.grade").ge(lit(8))));
}

#[test]
fn rule_selection() {
    check_rule(select(exams(), corr("e")));
}

#[test]
fn rule_rename() {
    // D's s.id and s.major must keep their names; the exam attributes become t.*.
    check_rule(rename(select(exams(), corr("e")), "t"));
}

#[test]
fn rule_set_operations() {
    // Only the left side reads D; the right side still needs D's attributes.
    let courses = |e: Rel| project(e, attrs(&["e.course"]));
    let taken = || courses(select(exams(), corr("e")));
    let good = || courses(select(exams(), col("e.grade").ge(lit(8))));
    for kind in [SetOpKind::Union, SetOpKind::Intersect, SetOpKind::Except] {
        for distinct in [false, true] {
            check_rule(set_op(kind, taken(), good(), distinct));
            check_rule(set_op(kind, good(), taken(), distinct));
        }
    }
}

#[test]
fn rule_map() {
    check_rule(map(
        select(exams(), corr("e")),
        "e.next",
        col("e.grade").plus(lit(1)),
    ));
}

#[test]
fn rule_bag_projection() {
    check_rule(project(select(exams(), corr("e")), attrs(&["e.course"])));
}

#[test]
fn rule_set_projection() {
    check_rule(set_project(
        select(exams(), corr("e")),
        attrs(&["e.course"]),
    ));
}

#[test]
fn rule_group_by() {
    check_rule(group_by(
        select(exams(), corr("e")),
        attrs(&["e.course"]),
        vec![("n", Agg::CountStar), ("best", Agg::Max("e.grade".into()))],
    ));
}

#[test]
fn rule_scalar_aggregate_and_the_count_bug() {
    // Γ_∅ returns one row per binding, even for Cid and Dee who have no
    // exams. Grouping by s.id alone would lose them.
    check_rule(group_by(
        select(exams(), corr("e")),
        attrs(&[]),
        vec![
            ("n", Agg::CountStar),
            ("c", Agg::Count("e.grade".into())),
            ("total", Agg::Sum("e.grade".into())),
        ],
    ));
}

#[test]
fn rule_inner_join_dependent_on_one_side() {
    let other = scan("c", &["name"], vec![row!["DB"], row!["AI"]]);
    let on = || col("e.course").eq(col("c.name"));
    check_rule(join(select(exams(), corr("e")), other.clone(), on()));
    check_rule(join(other, select(exams(), corr("e")), on()));
}

#[test]
fn rule_inner_join_dependent_on_both_sides() {
    // e1 and e2 both read s.id: D goes into both, joined on natural s.id.
    check_rule(join(
        select(exams_as("e1"), corr("e1")),
        select(exams_as("e2"), corr("e2")),
        col("e1.course").eq(col("e2.course")),
    ));
}

#[test]
fn rule_join_predicate_reads_d() {
    check_rule(join(
        exams_as("e1"),
        exams_as("e2"),
        col("e1.sid").eq(col("s.id")),
    ));
}

#[test]
fn rule_domain() {
    check_rule(domain(set_project(
        select(exams(), corr("e")),
        attrs(&["e.course"]),
    )));
}

/// A materialised domain that reads D. On its own, `D ⋈dep S` and its
/// rewrite differ: the rewrite pairs every binding of D with the rows of S
/// for all bindings. They agree where S is used as a domain, as here, in a
/// join that was already unnested: each student's exams, with every exam in
/// the same course.
///
/// ```text
/// σ[e.sid = s.id](e)  ⋈_{natural e.course}  σ[e2.course = e.course](S × e2)
///   where S = materialised(domain(Π_set[e.course](σ[e.sid = s.id](e))))
/// ```
#[test]
fn rule_materialised_domain() {
    let taken = || select(exams(), corr("e"));
    let courses = materialised(domain(set_project(taken(), attrs(&["e.course"]))));
    let same_course = select(
        join(courses, exams_as("e2"), Expr::always()),
        col("e2.course").eq(col("e.course")),
    );
    check_rule(join_with(
        JoinKind::Inner,
        taken(),
        same_course,
        Expr::always(),
        attrs(&["e.course"]),
    ));
}

#[test]
fn rule_semi_anti_outer_joins() {
    let courses = || {
        scan(
            "c",
            &["name", "level"],
            vec![row!["DB", 1], row!["OS", 2], row!["ML", 3]],
        )
    };
    let on = || col("e.course").eq(col("c.name"));
    for kind in [JoinKind::Semi, JoinKind::Anti, JoinKind::LeftOuter] {
        // dependent left side only
        check_rule(join_with(
            kind.clone(),
            select(exams(), corr("e")),
            courses(),
            on(),
            attrs(&[]),
        ));
        // dependent right side: D on both sides
        check_rule(join_with(
            kind.clone(),
            courses(),
            select(exams(), corr("e")),
            col("c.name").eq(col("e.course")),
            attrs(&[]),
        ));
        // only the predicate reads D
        check_rule(join_with(
            kind,
            exams(),
            courses(),
            on().and(col("c.level").lt(col("s.id"))),
            attrs(&[]),
        ));
    }
}

/// `D ⋈dep (T1 ⋈dep T2)`, for every kind of inner dependent join: D goes
/// into T1 only (Neumann 2024, Lemma 4.18), and T2 reads both D and T1.
/// T1 is each student's exams; T2 is the exams of other students in the
/// same course, and the join predicate asks whether they did better.
#[test]
fn rule_nested_dependent_join() {
    let taken = || select(exams(), corr("e"));
    let others = || {
        select(
            exams_as("e2"),
            col("e2.course")
                .eq(col("e.course"))
                .and(col("e2.sid").eq(col("s.id")).negate()),
        )
    };
    let better = || col("e2.grade").gt(col("e.grade"));
    for kind in [
        JoinKind::Inner,
        JoinKind::Semi,
        JoinKind::Anti,
        JoinKind::LeftOuter,
        JoinKind::Mark("beaten".into()),
    ] {
        check_rule(dep_join_with(kind, taken(), others(), better(), attrs(&[])));
    }
    // A single join needs at most one match: the best grade of the others.
    let best = group_by(
        others(),
        attrs(&[]),
        vec![("m", Agg::Max("e2.grade".into()))],
    );
    check_rule(dep_join_with(
        JoinKind::Single,
        taken(),
        best,
        Expr::always(),
        attrs(&[]),
    ));
}

/// A dependent join in the side of a join that doesn't read D. Bottom-up
/// unnests it before D arrives. Top-down meets it while it is still a
/// dependent join, and has to unnest it although D doesn't go into it.
#[test]
fn rule_join_beside_an_uncorrelated_dependent_join() {
    // The exams of students who also took another course.
    let other_course = || {
        dep_semi_join(
            exams_as("x"),
            select(
                exams_as("y"),
                col("y.sid")
                    .eq(col("x.sid"))
                    .and(col("y.course").eq(col("x.course")).negate()),
            ),
            Expr::always(),
        )
    };
    let count = || {
        group_by(
            select(exams(), corr("e")),
            attrs(&[]),
            vec![("n", Agg::CountStar)],
        )
    };
    // Only the right side reads D.
    let right_reads_d = || join(other_course(), count(), Expr::always());
    // Only the left side reads D: a semi join keeps D out of its right side.
    let left_reads_d = || semi_join(count(), other_course(), col("x.grade").lt(col("n")));
    for t in [right_reads_d(), left_reads_d()] {
        check_rule(t.clone());
        check_decorrelate(&dep_join(students(), t, Expr::always()));
    }
}

/// A materialised node that isn't a domain, such as a common table
/// expression, can't take D: the places that read it were built against its
/// attributes. Decorrelation fails visibly rather than leaving the dependent
/// join in place.
#[test]
#[should_panic(expected = "push_down has no rule for `materialised`")]
fn rule_materialised_common_table_expression_panics() {
    check_rule(materialised(select(exams(), corr("e"))));
}

// ---------------------------------------------------------------------------
// Whole queries
// ---------------------------------------------------------------------------

/// The EXISTS case is handled by simple unnesting alone: no D needed.
#[test]
fn exists_is_simple_unnesting() {
    let q = dep_semi_join(students(), select(exams(), corr("e")), Expr::always());
    let out = check_decorrelate(&q);
    assert!(
        !explain(&out).contains("Π_set"),
        "simple unnesting should not introduce D:\n{}",
        explain(&out)
    );
}

/// Q1 from the 2015 paper: each student's best exams.
///
/// ```sql
/// select s.name, e.course
/// from students s, exams e
/// where s.id = e.sid and
///       e.grade = (select max(e2.grade) from exams e2 where s.id = e2.sid)
/// ```
///
/// The paper grades from 1 (best) down and writes `min`; the book grades
/// from 0 to 10 and writes `max`.
///
/// The correlation sits below an aggregate, so it can't be pulled up: this
/// needs D.
#[test]
fn paper_q1_best_exams() {
    let outer = join(students(), exams(), col("s.id").eq(col("e.sid")));
    let sub = group_by(
        select(exams_as("e2"), col("s.id").eq(col("e2.sid"))),
        attrs(&[]),
        vec![("m", Agg::Max("e2.grade".into()))],
    );
    let q = project(
        select(
            dep_join(outer, sub, Expr::always()),
            col("e.grade").eq(col("m")),
        ),
        attrs(&["s.name", "e.course"]),
    );
    let out = check_decorrelate(&q);
    println!("{}", explain_short(&out));
    // Ann's best is her second DB attempt, Bob's is DB.
    assert_eq!(run(&out).len(), 2);
}

/// Q2 from the 2015 paper. The authors knew of no system other than HyPer
/// that could unnest it. The subquery's correlation is a disjunction over s.id, s.major and s.year,
/// so it cannot be turned into an equi-join on a single attribute.
///
/// We use `min(...) + 1` where the paper has `avg(...) + 1`, because the
/// toy has no floating point. The structure is the same.
///
/// The query reads columns the book's tables leave out, so this test uses
/// its own copies of the tables with the paper's columns.
///
/// ```sql
/// select s.name, e.course
/// from students s, exams e
/// where s.id = e.sid and (s.major = 'CS' or s.major = 'Games Eng') and
///       e.grade >= (select min(e2.grade) + 1 from exams e2
///                   where s.id = e2.sid or
///                         (e2.curriculum = s.major and s.year > e2.date))
/// ```
#[test]
fn paper_q2_disjunctive_correlation() {
    let students = scan(
        "s",
        &["id", "name", "major", "year"],
        vec![
            row![1, "Ann", "CS", 2],
            row![2, "Bob", "Games Eng", 3],
            row![3, "Cid", "Math", 1],
            row![Value::Null, "Dee", "CS", 2],
        ],
    );
    let exams_as = |alias: &str| {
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
    };
    let outer = select(
        join(students, exams_as("e"), col("s.id").eq(col("e.sid"))),
        col("s.major")
            .eq(lit("CS"))
            .or(col("s.major").eq(lit("Games Eng"))),
    );
    let sub = map(
        group_by(
            select(
                exams_as("e2"),
                col("s.id").eq(col("e2.sid")).or(col("e2.curriculum")
                    .eq(col("s.major"))
                    .and(col("e2.date").lt(col("s.year")))),
            ),
            attrs(&[]),
            vec![("m0", Agg::Min("e2.grade".into()))],
        ),
        "m",
        col("m0").plus(lit(1)),
    );
    let q = project(
        select(
            dep_join(outer, sub, Expr::always()),
            col("m").lt(col("e.grade")).or(col("m").eq(col("e.grade"))),
        ),
        attrs(&["s.name", "e.course"]),
    );
    let out = check_decorrelate(&q);
    println!("{}", explain_short(&out));
    assert!(!run(&out).is_empty());
}

/// The count bug: students with no exams.
///
/// ```sql
/// select s.name from students s
/// where (select count(*) from exams e where e.sid = s.id) = 0
/// ```
///
/// Cid has no exams. Dee's id is NULL, so `e.sid = s.id` never holds and
/// her count is 0 too. A naive rewrite to `Γ_{e.sid; count(*)}` and an
/// inner join would lose both.
#[test]
fn count_bug() {
    let sub = group_by(
        select(exams(), corr("e")),
        attrs(&[]),
        vec![("n", Agg::CountStar)],
    );
    let q = project(
        select(
            dep_join(students(), sub, Expr::always()),
            col("n").eq(lit(0)),
        ),
        attrs(&["s.name"]),
    );
    let out = check_decorrelate(&q);
    let names: Vec<Value> = bag(&out)
        .iter()
        .map(|t| t.get("s.name").unwrap().clone())
        .collect();
    assert_eq!(names, vec![Value::from("Cid"), Value::from("Dee")]);
}

/// The count query after `decorrelate`, with the optional substitution step
/// from Neumann and Kemper 2015, §3.3: instead of joining `D` with `exams`,
/// compute `s.id` from `e.sid`. With `keep_filter`, `σ[e.sid = s.id]` stays
/// above the substitution.
fn count_query_with_substitution(keep_filter: bool) -> Rel {
    let substituted = map(exams(), "s.id", col("e.sid"));
    let input = if keep_filter {
        select(substituted, corr("e"))
    } else {
        substituted
    };
    let groups = group_by(input, attrs(&["s.id"]), vec![("n'", Agg::CountStar)]);
    let d = set_project(students(), attrs(&["s.id"]));
    let counts = project(
        map(
            join_with(
                JoinKind::LeftOuter,
                d,
                groups,
                Expr::always(),
                attrs(&["s.id"]),
            ),
            "n",
            col("n'").coalesce(lit(0)),
        ),
        attrs(&["n", "s.id"]),
    );
    project(
        select(
            join_with(
                JoinKind::Inner,
                students(),
                counts,
                Expr::always(),
                attrs(&["s.id"]),
            ),
            col("n").eq(lit(0)),
        ),
        attrs(&["s.name"]),
    )
}

/// The substitution is correct only while `σ[e.sid = s.id]` stays. Without
/// it, the exam with a NULL student id becomes a group with a NULL `s.id`,
/// which the IS-semantics join on `D` matches to Dee: her count becomes 1
/// and she drops out of the result.
#[test]
fn substitution_needs_the_filter_for_null() {
    let sub = group_by(
        select(exams(), corr("e")),
        attrs(&[]),
        vec![("n", Agg::CountStar)],
    );
    let q = project(
        select(
            dep_join(students(), sub, Expr::always()),
            col("n").eq(lit(0)),
        ),
        attrs(&["s.name"]),
    );
    assert_equivalent(&q, &count_query_with_substitution(true));
    let diff = assert_not_equivalent(&q, &count_query_with_substitution(false));
    let missing: Vec<Value> = diff
        .only_lhs
        .iter()
        .map(|t| t.get("s.name").unwrap().clone())
        .collect();
    assert_eq!(missing, vec![Value::from("Dee")]);
    assert!(diff.only_rhs.is_empty());
}

/// Two levels of nesting, where the innermost subquery reads both the
/// middle (e.course) and the outer (s.id) query. The bottom-up algorithm
/// unnests the inner dependent join first; its D is computed from an expression
/// that still has s.id free, and the outer pass then pushes the outer D
/// through all of it.
///
/// Students with an exam on which nobody else did better:
///
/// ```sql
/// select s.name from students s
/// where exists (
///   select * from exams e
///   where e.sid = s.id and
///         e.grade >= (select max(e2.grade) from exams e2
///                     where e2.course = e.course and not (e2.sid = s.id)))
/// ```
fn two_levels_query() -> Rel {
    let inner = group_by(
        select(
            exams_as("e2"),
            col("e2.course")
                .eq(col("e.course"))
                .and(col("e2.sid").eq(col("s.id")).negate()),
        ),
        attrs(&[]),
        vec![("m", Agg::Max("e2.grade".into()))],
    );
    let middle = select(
        dep_join(select(exams(), corr("e")), inner, Expr::always()),
        col("e.grade").ge(col("m")),
    );
    project(
        dep_semi_join(students(), middle, Expr::always()),
        attrs(&["s.name"]),
    )
}

#[test]
fn two_levels_of_nesting() {
    let out = check_decorrelate(&two_levels_query());
    println!("{}", explain_short(&out));
}

/// The dependent joins left in `rel`: the kind of each, and whether its left
/// side contains a domain. Each node counted once.
fn dependent_joins_left(rel: &Rel) -> Vec<(JoinKind, bool)> {
    fn has_domain(rel: &Rel) -> bool {
        downcast::<Domain>(rel).is_some() || rel.inputs().iter().any(has_domain)
    }
    fn go(rel: &Rel, seen: &mut Vec<Rel>, found: &mut Vec<(JoinKind, bool)>) {
        if seen.iter().any(|r| std::rc::Rc::ptr_eq(r, rel)) {
            return;
        }
        seen.push(rel.clone());
        if let Some(dj) = downcast::<DependentJoin>(rel) {
            found.push((dj.kind.clone(), has_domain(&dj.left)));
        }
        for i in rel.inputs() {
            go(&i, seen, found);
        }
    }
    let mut found = Vec::new();
    go(rel, &mut Vec::new(), &mut found);
    found
}

/// The two-level query takes two steps in either order. Bottom-up unnests
/// the inner dependent join first, so the outer semi join is left after the
/// first step, over the students. Top-down unnests the outer one first, so
/// the inner join is left, with the outer domain pushed into its left side
/// (2024, Lemma 4.18).
#[test]
fn decorrelate_steps_unnests_one_dependent_join_at_a_time() {
    let q = two_levels_query();
    for (order, left_after_one) in [
        (Order::BottomUp, (JoinKind::Semi, false)),
        (Order::TopDown, (JoinKind::Inner, true)),
    ] {
        let steps = decorrelate_steps(&q, order, Materialise::Afterwards, Substitute::Never);
        assert_eq!(steps.len(), 2, "{order:?}");
        assert_eq!(
            dependent_joins_left(&steps[0]),
            vec![left_after_one],
            "{order:?}"
        );
        assert!(dependent_joins_left(&steps[1]).is_empty(), "{order:?}");
    }
}

/// With substitution, top-down gives the cheapest plan for the two-level
/// query. The filter `e.sid = s.id` stays above `exams` in the inner
/// dependent join's left side, so when D reaches `exams`, top-down computes
/// `s.id` from `e.sid` instead of joining with D, and builds the inner domain
/// from exams alone. Bottom-up unnests the inner join first, while `s.id` is
/// still free; the only equality on it there is negated, so it can't
/// substitute it, and the outer pass crosses the outer domain with the inner
/// one.
#[test]
fn substitution_makes_top_down_cheapest_on_two_levels_of_nesting() {
    let q = two_levels_query();
    let cost_of = |order, substitute| {
        let rows = cost(&materialise(&check_decorrelate_with(
            &q,
            order,
            Materialise::Afterwards,
            substitute,
        )));
        println!("{order:?}, {substitute:?}: {rows} rows materialised");
        rows
    };
    let top_down = cost_of(Order::TopDown, Substitute::Always);
    assert!(top_down < cost_of(Order::BottomUp, Substitute::Always));
    assert!(top_down < cost_of(Order::BottomUp, Substitute::Never));
    assert!(top_down < cost_of(Order::TopDown, Substitute::Never));
}

/// Each row's `s.name` with the value of `attr`, sorted by name.
fn name_and(rel: &Rel, attr: &str) -> Vec<(Value, Value)> {
    let mut pairs: Vec<(Value, Value)> = run(rel)
        .iter()
        .map(|t| {
            (
                t.get("s.name").unwrap().clone(),
                t.get(attr).unwrap().clone(),
            )
        })
        .collect();
    pairs.sort();
    pairs
}

/// A scalar subquery whose correlation is a filter: simple unnesting turns
/// the dependent single join into a regular one.
///
/// ```sql
/// select s.name, (select e.grade from exams e
///                 where e.sid = s.id and e.course = 'AI') as ai
/// from students s
/// ```
#[test]
fn scalar_subquery_is_a_single_join() {
    let sub = project(
        select(exams(), corr("e").and(col("e.course").eq(lit("AI")))),
        attrs(&["e.grade"]),
    );
    let q = project(
        dep_single_join(students(), sub, Expr::always()),
        attrs(&["s.name", "e.grade"]),
    );
    let out = check_decorrelate(&q);
    let null = Value::Null;
    assert_eq!(
        name_and(&out, "e.grade"),
        vec![
            ("Ann".into(), null.clone()),
            ("Bob".into(), 4.into()),
            ("Cid".into(), null.clone()),
            ("Dee".into(), null)
        ]
    );
}

/// Decorrelating a single join keeps its error: Ann took DB twice.
#[test]
#[should_panic(expected = "has 2 matches")]
fn decorrelated_single_join_still_fails_on_two_matches() {
    let sub = project(
        select(exams(), corr("e").and(col("e.course").eq(lit("DB")))),
        attrs(&["e.grade"]),
    );
    let q = dep_single_join(students(), sub, Expr::always());
    bag(&decorrelate(&q));
}

/// A scalar aggregate as a single join. The correlation sits below the
/// aggregate, so this needs D.
///
/// ```sql
/// select s.name, (select max(e.grade) from exams e where e.sid = s.id) as best
/// from students s
/// ```
#[test]
fn scalar_aggregate_single_join_needs_d() {
    let sub = group_by(
        select(exams(), corr("e")),
        attrs(&[]),
        vec![("best", Agg::Max("e.grade".into()))],
    );
    let q = project(
        dep_single_join(students(), sub, Expr::always()),
        attrs(&["s.name", "best"]),
    );
    let out = check_decorrelate(&q);
    assert!(explain(&out).contains("Π_set"), "{}", explain(&out));
    let null = Value::Null;
    assert_eq!(
        name_and(&out, "best"),
        vec![
            ("Ann".into(), 8.into()),
            ("Bob".into(), 9.into()),
            ("Cid".into(), null.clone()),
            ("Dee".into(), null)
        ]
    );
}

/// The count bug under a single join. Unnesting the scalar aggregate gives
/// one row per student, with 0 for Cid and Dee, so the single join sees
/// exactly one match for everyone.
///
/// ```sql
/// select s.name, (select count(*) from exams e where e.sid = s.id) as n
/// from students s
/// ```
#[test]
fn count_bug_under_a_single_join() {
    let sub = group_by(
        select(exams(), corr("e")),
        attrs(&[]),
        vec![("n", Agg::CountStar)],
    );
    let q = project(
        dep_single_join(students(), sub, Expr::always()),
        attrs(&["s.name", "n"]),
    );
    let out = check_decorrelate(&q);
    assert_eq!(
        name_and(&out, "n"),
        vec![
            ("Ann".into(), 3.into()),
            ("Bob".into(), 2.into()),
            ("Cid".into(), 0.into()),
            ("Dee".into(), 0.into())
        ]
    );
}

/// The paper's motivating example for the mark join: `EXISTS` inside a
/// disjunction, which a semi join can't express.
///
/// ```sql
/// select s.name from students s
/// where exists (select * from exams e where e.sid = s.id) or s.major = 'Math'
/// ```
#[test]
fn exists_in_a_disjunction_is_a_mark_join() {
    let marked = dep_mark_join(
        students(),
        select(exams(), corr("e")),
        "has_exam",
        Expr::always(),
    );
    let q = project(
        select(marked, col("has_exam").or(col("s.major").eq(lit("Math")))),
        attrs(&["s.name"]),
    );
    let out = check_decorrelate(&q);
    // Ann and Bob have exams; Cid has none but studies Math.
    let names: Vec<Value> = bag(&out)
        .iter()
        .map(|t| t.get("s.name").unwrap().clone())
        .collect();
    assert_eq!(
        names,
        vec![Value::from("Ann"), Value::from("Bob"), Value::from("Cid")]
    );
}

/// A mark join whose correlation sits below an aggregate, so it needs D.
///
/// ```sql
/// select s.name, exists (select e.course from exams e where e.sid = s.id
///                        group by e.course having count(*) > 1) as retook
/// from students s
/// ```
#[test]
fn mark_join_with_correlation_below_an_aggregate_needs_d() {
    let per_course = group_by(
        select(exams(), corr("e")),
        attrs(&["e.course"]),
        vec![("n", Agg::CountStar)],
    );
    let retakes = select(per_course, lit(1).lt(col("n")));
    let q = project(
        dep_mark_join(students(), retakes, "retook", Expr::always()),
        attrs(&["s.name", "retook"]),
    );
    let out = check_decorrelate(&q);
    assert!(explain(&out).contains("Π_set"), "{}", explain(&out));
    // Only Ann took a course (DB) twice.
    let f = || Value::Bool(false);
    assert_eq!(
        name_and(&out, "retook"),
        vec![
            ("Ann".into(), Value::Bool(true)),
            ("Bob".into(), f()),
            ("Cid".into(), f()),
            ("Dee".into(), f())
        ]
    );
}

/// `EXISTS` is never NULL. Dee's NULL id drops every exam in the subquery's
/// `WHERE`, so her marker is false. Simple unnesting moves that filter into
/// the mark join's predicate, where the same unknown comparison would make
/// the marker NULL; decorrelation must keep it false.
///
/// ```sql
/// select s.name, exists (select * from exams e where e.sid = s.id) as has_exam
/// from students s
/// ```
#[test]
fn lifting_a_filter_into_a_mark_join_keeps_exists_two_valued() {
    let q = project(
        dep_mark_join(
            students(),
            select(exams(), corr("e")),
            "has_exam",
            Expr::always(),
        ),
        attrs(&["s.name", "has_exam"]),
    );
    let out = check_decorrelate(&q);
    let (t, f) = (|| Value::Bool(true), || Value::Bool(false));
    assert_eq!(
        name_and(&out, "has_exam"),
        vec![
            ("Ann".into(), t()),
            ("Bob".into(), t()),
            ("Cid".into(), f()),
            ("Dee".into(), f())
        ]
    );
}

/// A rename that doesn't touch the correlation: `exams` is stored under its
/// own name and renamed to `e` in the query.
///
/// ```sql
/// select s.name from students s
/// where exists (select * from exams as e where e.sid = s.id)
/// ```
#[test]
fn decorrelate_rebuilds_a_rename() {
    let q = project(
        dep_semi_join(
            students(),
            select(exams_table().rename("e"), corr("e")),
            Expr::always(),
        ),
        attrs(&["s.name"]),
    );
    let out = check_decorrelate(&q);
    let names: Vec<Value> = bag(&out)
        .iter()
        .map(|t| t.get("s.name").unwrap().clone())
        .collect();
    assert_eq!(names, vec![Value::from("Ann"), Value::from("Bob")]);
}

/// A subquery that scans a table under the name of an outer relation, `o`,
/// below a projection that drops `o.k`. Above the projection, `o.k` is the
/// outer `o.k`; below it, the inner one. The rewrites look attributes up by
/// name, so `decorrelate` rejects the query.
///
/// ```sql
/// select o.k, m.k, (select count(*) from (select o.z from t as o where o.z = m.k)
///                   where m.k = o.k) as n
/// from o, m
/// ```
#[test]
#[should_panic(expected = "scan o in its right side produces o.k")]
fn decorrelate_rejects_a_right_side_that_reuses_a_name_of_the_left_side() {
    let t = scan("o", &["k", "z"], vec![row![1, 1], row![2, 1], row![9, 2]]);
    let per_m = group_by(
        select(
            project(select(t, col("o.z").eq(col("m.k"))), attrs(&["o.z"])),
            col("m.k").eq(col("o.k")),
        ),
        attrs(&[]),
        vec![("n", Agg::CountStar)],
    );
    let m = scan("m", &["k"], vec![row![1], row![2]]);
    let o = scan("o", &["k"], vec![row![1], row![2]]);
    let q = dep_join(
        o,
        project(dep_join(m, per_m, Expr::always()), attrs(&["m.k", "n"])),
        Expr::always(),
    );
    decorrelate(&q);
}

/// A correlated derived table with an alias: the rename sits above the
/// aggregate that holds the correlation, so D is pushed through `ρ`.
///
/// ```sql
/// select s.name from students s
/// where exists (select * from (select e.course, count(*) as n from exams e
///                              where e.sid = s.id group by e.course) as t
///               where t.n > 1)
/// ```
#[test]
fn correlated_derived_table_with_an_alias() {
    let per_course = group_by(
        select(exams(), corr("e")),
        attrs(&["e.course"]),
        vec![("n", Agg::CountStar)],
    );
    let t = per_course.rename("t");
    let q = project(
        dep_semi_join(students(), select(t, lit(1).lt(col("t.n"))), Expr::always()),
        attrs(&["s.name"]),
    );
    let out = check_decorrelate(&q);
    assert!(
        explain(&out).contains("ρ[t; keep s.id]"),
        "{}",
        explain(&out)
    );
    // Only Ann took a course (DB) twice.
    let names: Vec<Value> = bag(&out)
        .iter()
        .map(|t| t.get("s.name").unwrap().clone())
        .collect();
    assert_eq!(names, vec![Value::from("Ann")]);
}

/// The number of courses in `op(taken, good)` per student, where `taken`
/// are the courses of the student's exams and `good` those with a grade
/// below 3. Both sides read `s.id`, below an aggregate, so this needs D.
///
/// ```sql
/// select s.name, (select count(*) from (
///          select e.course from exams e where e.sid = s.id
///          <op>
///          select e2.course from exams e2 where e2.sid = s.id and e2.grade >= 8) c) as n
/// from students s
/// ```
fn courses_per_student(op: fn(Rel, Rel) -> Rel) -> Vec<(Value, Value)> {
    let taken = project(select(exams(), corr("e")), attrs(&["e.course"])).rename("c");
    let good = project(
        select(exams_as("e2"), corr("e2").and(col("e2.grade").ge(lit(8)))),
        attrs(&["e2.course"]),
    )
    .rename("c");
    let n = group_by(op(taken, good), attrs(&[]), vec![("n", Agg::CountStar)]);
    let q = project(
        dep_join(students(), n, Expr::always()),
        attrs(&["s.name", "n"]),
    );
    let out = check_decorrelate(&q);
    name_and(&out, "n")
}

#[test]
fn set_operations_in_a_correlated_subquery() {
    // Ann took DB, DB, OS with a good grade in her second DB attempt.
    // Bob took DB, AI with a good grade in DB. Cid and Dee took nothing.
    let counts = |ann: i64, bob: i64| {
        vec![
            ("Ann".into(), ann.into()),
            ("Bob".into(), bob.into()),
            ("Cid".into(), 0.into()),
            ("Dee".into(), 0.into()),
        ]
    };
    assert_eq!(courses_per_student(union_all), counts(4, 3));
    assert_eq!(courses_per_student(union), counts(2, 2));
    assert_eq!(courses_per_student(intersect_all), counts(1, 1));
    assert_eq!(courses_per_student(intersect), counts(1, 1));
    assert_eq!(courses_per_student(except_all), counts(2, 1));
    assert_eq!(courses_per_student(except), counts(1, 1));
}

/// A domain that the query reads in two places stays one domain, so that
/// [`materialise`] computes it once.
///
/// ```sql
/// select c.course from (select distinct e.course from exams e) c
/// where exists (select * from exams e2 where e2.course = c.course)
/// union all
/// select c.course from c
/// ```
#[test]
fn decorrelate_keeps_a_domain_one_domain() {
    let courses = domain(set_project(exams(), attrs(&["e.course"])));
    let taken = select(exams_as("e2"), col("e2.course").eq(col("e.course")));
    let q = union_all(
        dep_semi_join(courses.clone(), taken, Expr::always()),
        courses,
    );
    let out = materialise(&check_decorrelate(&q));
    assert!(
        explain_short(&out).contains("→ materialised#1"),
        "{}",
        explain_short(&out)
    );
}

/// A domain that contains a dependent join is decorrelated once, and stays
/// one domain.
///
/// ```sql
/// select c.course from (select distinct e.course from exams e
///                       where exists (select * from students s where s.id = e.sid)) c
/// where exists (select * from exams e2 where e2.course = c.course)
/// union all
/// select c.course from c
/// ```
#[test]
fn decorrelate_keeps_a_domain_with_a_dependent_join_one_domain() {
    let enrolled = dep_semi_join(exams(), select(students(), corr("e")), Expr::always());
    let courses = domain(set_project(enrolled, attrs(&["e.course"])));
    let taken = select(exams_as("e2"), col("e2.course").eq(col("e.course")));
    let q = union_all(
        dep_semi_join(courses.clone(), taken, Expr::always()),
        courses,
    );
    let out = materialise(&check_decorrelate(&q));
    assert!(
        explain_short(&out).contains("→ materialised#1"),
        "{}",
        explain_short(&out)
    );
}

/// The example from Neumann 2025, §2.3, where bottom-up unnesting with
/// materialised domains builds the cross product of two domains.
///
/// ```sql
/// select * from t1
/// where t1.f = 123 and 1 < (
///   select count(*) from t2
///   where t2.a = t1.a and 1 < (
///     select sum(t3.v) from t3 where t3.b = t2.b and t3.a = t1.a))
/// ```
///
/// The paper's thresholds are lowered to 1, so that these small tables give
/// a result. `t1` has 12 values of `a`, of which 6 have `f = 123`; `t2` has
/// 3 values of `b` for each `a`; `t3` has 2 rows for each `(a, b)`.
fn paper_2025_example() -> Rel {
    let n = 12;
    let t1 = scan(
        "t1",
        &["a", "f"],
        (0..n)
            .map(|a| row![a, if a % 2 == 0 { 123 } else { 7 }])
            .collect(),
    );
    let t2 = scan(
        "t2",
        &["a", "b"],
        (0..n)
            .flat_map(|a| (0..3).map(move |k| row![a, 10 * a + k]))
            .collect(),
    );
    let t3 = scan(
        "t3",
        &["a", "b", "v"],
        (0..n)
            .flat_map(|a| (0..3).flat_map(move |k| (0..2).map(move |j| row![a, 10 * a + k, j + k])))
            .collect(),
    );
    let sum = group_by(
        select(
            t3,
            col("t3.b").eq(col("t2.b")).and(col("t3.a").eq(col("t1.a"))),
        ),
        attrs(&[]),
        vec![("t", Agg::Sum("t3.v".into()))],
    );
    let count = group_by(
        select(
            dep_join(select(t2, col("t2.a").eq(col("t1.a"))), sum, Expr::always()),
            lit(1).lt(col("t")),
        ),
        attrs(&[]),
        vec![("cnt", Agg::CountStar)],
    );
    select(
        dep_join(select(t1, col("t1.f").eq(lit(123))), count, Expr::always()),
        lit(1).lt(col("cnt")),
    )
}

/// The number of selections on a cross product in `rel` whose predicate
/// reads both sides, and the number of distinct materialised nodes, each
/// node counted once however many places hold it.
fn cross_products_and_materialised(rel: &Rel) -> (usize, usize) {
    fn go(rel: &Rel, seen: &mut Vec<Rel>, counts: &mut (usize, usize)) {
        if seen.iter().any(|r| std::rc::Rc::ptr_eq(r, rel)) {
            return;
        }
        seen.push(rel.clone());
        if downcast::<Materialised>(rel).is_some() {
            counts.1 += 1;
        }
        if let Some(s) = downcast::<Select>(rel) {
            if let Some(j) = downcast::<Join>(&s.input) {
                let (l, r) = (j.left.attrs(), j.right.attrs());
                let on_both = |e: &Expr| {
                    let cols = e.cols();
                    !cols.is_disjoint(&l) && !cols.is_disjoint(&r)
                };
                if j.label().starts_with("⋈[true]") && on_both(&s.pred) {
                    counts.0 += 1;
                }
            }
        }
        for i in rel.inputs() {
            go(&i, seen, counts);
        }
    }
    let mut counts = (0, 0);
    go(rel, &mut Vec::new(), &mut counts);
    counts
}

/// The decorrelated plans of the two queries with nested dependent joins
/// contain selections on cross products. After [`eliminate_cross_join`]
/// none is left, every plan gives the same rows, and every materialised
/// domain is still one node.
#[test]
fn eliminate_cross_join_on_decorrelated_plans() {
    for q in [two_levels_query(), paper_2025_example()] {
        for (order, when, substitute) in VARIANTS {
            let plan = materialise(&check_decorrelate_with(&q, order, when, substitute));
            let out = eliminate_cross_join(&plan);
            assert_equivalent(&q, &out);
            let (before, materialised) = cross_products_and_materialised(&plan);
            let after = cross_products_and_materialised(&out);
            assert_eq!(
                after,
                (0, materialised),
                "{order:?}, {when:?}, {substitute:?}"
            );
            if substitute == Substitute::Never {
                assert!(before > 0, "{order:?}, {when:?}: nothing to eliminate");
            }
        }
    }
}

/// Materialised immediately, the inner domain can no longer be widened when
/// the bottom-up outer pass reaches it: it keeps its attributes and is
/// crossed with the outer domain. Materialised afterwards, the outer pass
/// widens it to the pairs that occur together.
#[test]
fn materialising_immediately_crosses_the_domains() {
    let q = paper_2025_example();
    let check = |when| check_decorrelate_with(&q, Order::BottomUp, when, Substitute::Never);
    let afterwards = cost(&materialise(&check(Materialise::Afterwards)));
    let immediately = cost(&check(Materialise::Immediately));
    println!("materialised afterwards: {afterwards} rows, immediately: {immediately} rows");
    assert!(afterwards < immediately);
}

/// Bottom-up with domains materialised immediately, the outer pass reaches
/// the inner domain after it is materialised, keeps its attributes, and
/// crosses it with the outer domain. Top-down builds the inner domain from
/// the outer one, so it has no cross product. Materialised, each domain is
/// computed once, which is cheaper than computing every copy.
#[test]
fn top_down_avoids_the_cross_product_of_materialised_domains() {
    let q = paper_2025_example();
    assert!(!bag(&q).is_empty());
    let cost_of = |order, when| {
        let copies = check_decorrelate_with(&q, order, when, Substitute::Never);
        let (copies_cost, materialised_cost) = (cost(&copies), cost(&materialise(&copies)));
        println!("{order:?}, {when:?}: {copies_cost} rows, {materialised_cost} rows materialised");
        (copies_cost, materialised_cost)
    };
    let (bottom_up_copies, _) = cost_of(Order::BottomUp, Materialise::Afterwards);
    let (_, bottom_up_immediately) = cost_of(Order::BottomUp, Materialise::Immediately);
    let (top_down_copies, top_down) = cost_of(Order::TopDown, Materialise::Afterwards);
    assert!(top_down < bottom_up_immediately);
    assert!(top_down < bottom_up_copies);
    assert!(top_down < top_down_copies);
}

/// Substitution through a group by. The equality `e.sid = s.id` sits above
/// the group by, and a second correlation below it, which isn't an equality,
/// makes D pass the group by. Where D reaches `exams`, the equality from
/// above lets substitution compute `s.id` from `e.sid` (Substitute::Always).
/// That is correct because `e.sid` is a grouping attribute: a group either
/// has `e.sid = s.id` in every row or in none, and the filter keeps or drops
/// it whole.
///
/// `coalesce(s.id, 0)` lets the exam with a NULL student id reach the group
/// by. It forms a group with a NULL `s.id`, which only the filter above the
/// group by keeps away from Dee: without it, the IS semantics of the join on
/// D would give Dee a count of 1.
///
/// ```sql
/// select s.name, (select g.n
///                 from (select e.sid, count(*) as n from exams e
///                       where coalesce(s.id, 0) < e.grade group by e.sid) g
///                 where g.sid = s.id) as n
/// from students s
/// ```
#[test]
fn substitution_through_a_group_by() {
    let above_id = col("s.id").coalesce(lit(0)).lt(col("e.grade"));
    let per_student = group_by(
        select(exams(), above_id),
        attrs(&["e.sid"]),
        vec![("n", Agg::CountStar)],
    );
    let sub = project(select(per_student, corr("e")), attrs(&["n"]));
    let q = project(
        dep_single_join(students(), sub, Expr::always()),
        attrs(&["s.name", "n"]),
    );
    let out = check_decorrelate(&q);
    // Ann's grades 4, 8 and 6 are above her id 1; Bob's 9 and 4 are both
    // above 2. Cid has no exams, and no exam has Dee's NULL id.
    let null = Value::Null;
    assert_eq!(
        name_and(&out, "n"),
        vec![
            ("Ann".into(), 3.into()),
            ("Bob".into(), 2.into()),
            ("Cid".into(), null.clone()),
            ("Dee".into(), null)
        ]
    );
    // Substitution replaces D × exams, so the plan does less work.
    let cost_of = |substitute| {
        cost(&materialise(&check_decorrelate_with(
            &q,
            Order::BottomUp,
            Materialise::Afterwards,
            substitute,
        )))
    };
    assert!(cost_of(Substitute::Always) < cost_of(Substitute::Never));
}

/// The query of [`substitution_through_a_group_by`], with a join of `kind`
/// below the group by: each exam joined with the exams of other students
/// with the same grade. The equality `e.sid = s.id` above the group by holds
/// on the join's left rows whatever its kind, so substitution can use it
/// there. A single join is left out: see
/// [`substitution_skips_the_left_side_of_a_single_join`].
fn substitution_beside_a_join_query(kind: JoinKind, s: Rel, e: Rel) -> Rel {
    let above_id = col("s.id").coalesce(lit(0)).lt(col("e.grade"));
    let same_grade = col("f.grade")
        .eq(col("e.grade"))
        .and(col("f.sid").eq(col("e.sid")).negate());
    let joined = join_with(
        kind,
        select(e.clone(), above_id),
        e.rename("f"),
        same_grade,
        attrs(&[]),
    );
    let per_student = group_by(joined, attrs(&["e.sid"]), vec![("n", Agg::CountStar)]);
    let n = project(select(per_student, corr("e")), attrs(&["n"]));
    dep_single_join(s, n, Expr::always())
}

/// The join kinds [`substitution_beside_a_join_query`] is checked with.
fn kinds_beside_d() -> [JoinKind; 5] {
    [
        JoinKind::Inner,
        JoinKind::Semi,
        JoinKind::Anti,
        JoinKind::LeftOuter,
        JoinKind::Mark("m".into()),
    ]
}

/// Equalities from above a join reach its left side, for every kind of
/// join except a single join, so substitution replaces `D × exams` there.
#[test]
fn substitution_in_the_left_side_of_a_join() {
    for kind in kinds_beside_d() {
        let q = substitution_beside_a_join_query(kind.clone(), students(), exams());
        check_decorrelate(&q);
        let cost_of = |substitute| {
            cost(&materialise(&check_decorrelate_with(
                &q,
                Order::BottomUp,
                Materialise::Afterwards,
                substitute,
            )))
        };
        assert!(
            cost_of(Substitute::Always) < cost_of(Substitute::Never),
            "{kind:?}"
        );
    }
}

/// CS students with each of their exams and, for each exam, the row of `x`
/// for its course and that student, if there is one. `single` builds the
/// single join of the exams with `x`, given the predicate that reads `s.id`.
/// `x` has two rows for Bob's AI exam, but Bob isn't a CS student, so the
/// query never evaluates them.
///
/// ```sql
/// select s.name, e.course,
///        (select x.k from x where x.course = e.course and x.k = s.id)
/// from students s, exams e
/// where s.major = 'CS' and e.sid = s.id
/// ```
fn single_join_beside_d_query(single: fn(Rel, Rel, Expr) -> Rel) -> Rel {
    let x = scan("x", &["k", "course"], vec![row![2, "AI"], row![2, "AI"]]);
    let matches = col("x.course")
        .eq(col("e.course"))
        .and(col("x.k").eq(col("s.id")));
    let sub = select(single(exams(), x, matches), corr("e"));
    project(
        dep_join(
            select(students(), col("s.major").eq(lit("CS"))),
            sub,
            Expr::always(),
        ),
        attrs(&["s.name", "e.course", "x.k"]),
    )
}

/// Substitution produces extra rows, here one for Bob's exams, which the join
/// on D removes further up. In the left side of a single join, such a row
/// can have two matches and make the whole query fail, so equalities from
/// above don't reach the left side of a single join, regular or dependent.
#[test]
fn substitution_skips_the_left_side_of_a_single_join() {
    let regular = single_join_beside_d_query(|e, x, matches| {
        join_with(JoinKind::Single, e, x, matches, attrs(&[]))
    });
    let dependent = single_join_beside_d_query(|e, x, matches| {
        dep_single_join(e, select(x, matches), Expr::always())
    });
    for q in [regular, dependent] {
        assert!(!bag(&q).is_empty());
        check_decorrelate(&q);
    }
}

// ---------------------------------------------------------------------------
// Exhaustive checks on every small table
// ---------------------------------------------------------------------------

/// The values the exhaustive checks draw from: two numbers and NULL.
fn small_values() -> Vec<Value> {
    vec![Value::from(1), Value::from(2), Value::Null]
}

/// Every bag of at most `max` rows drawn from `rows`, each bag once.
fn bags_of(rows: &[Vec<Value>], max: usize) -> Vec<Vec<Vec<Value>>> {
    // A bag is a sorted choice of row indexes; extend each bag only with
    // rows at or after its last index, so that no bag appears twice.
    let mut all = vec![vec![]];
    let mut last: Vec<(usize, Vec<Vec<Value>>)> = vec![(0, vec![])];
    for _ in 0..max {
        let mut longer = vec![];
        for (start, bag) in &last {
            for (i, row) in rows.iter().enumerate().skip(*start) {
                let mut bag = bag.clone();
                bag.push(row.clone());
                all.push(bag.clone());
                longer.push((i, bag));
            }
        }
        last = longer;
    }
    all
}

/// Every set of `values`, as one-column rows.
fn sets_of(values: &[Value]) -> Vec<Vec<Vec<Value>>> {
    (0..1usize << values.len())
        .map(|mask| {
            (0..values.len())
                .filter(|i| mask & (1 << i) != 0)
                .map(|i| vec![values[i].clone()])
                .collect()
        })
        .collect()
}

/// The claim proved in the top-down notes under "Equalities above a group
/// by", for every `R` of at most three rows over 1, 2 and NULL, and every
/// domain `D` over the same values. Substituting `d` by `c` below a group by
/// on `c`, with the filter `d = c` above it, gives the plain result plus
/// tuples whose `d` isn't in `D`: joined with `D`, the two are equal. The
/// same holds with the filter directly above the cross product (Neumann
/// 2024, Lemma 4.2).
///
/// ```text
/// σ[d = c](Γ[d, c; …](S(D × R)))   against   σ[d = c](Γ[d, c; …](S(χ[d: c](R))))
/// ```
///
/// `S` is a selection that reads `d` and a map, so that the group by sees
/// rows that the filter above removes.
#[test]
fn substitution_lemma_on_every_small_table() {
    let values = small_values();
    let rows: Vec<Vec<Value>> = values
        .iter()
        .flat_map(|c| values.iter().map(move |v| vec![c.clone(), v.clone()]))
        .collect();
    let d_equals_c = || col("d.x").eq(col("r.c"));
    let s = |t: Rel| {
        map(
            select(t, col("d.x").coalesce(lit(0)).lt(col("r.v"))),
            "w",
            col("r.v").plus(lit(1)),
        )
    };
    let grouped = |t: Rel| {
        group_by(
            s(t),
            attrs(&["d.x", "r.c"]),
            vec![("n", Agg::CountStar), ("total", Agg::Sum("w".into()))],
        )
    };
    for r_rows in bags_of(&rows, 3) {
        for d_rows in sets_of(&values) {
            let r = || scan("r", &["c", "v"], r_rows.clone());
            let d = || scan("d", &["x"], d_rows.clone());
            let in_d = |t: Rel| join_with(JoinKind::Inner, d(), t, Expr::always(), attrs(&["d.x"]));
            let substituted = || map(r(), "d.x", col("r.c"));

            let plain = select(grouped(join(d(), r(), Expr::always())), d_equals_c());
            let through_group_by = select(grouped(substituted()), d_equals_c());
            assert_eq!(
                bag(&in_d(through_group_by)),
                bag(&plain),
                "group by, R = {r_rows:?}, D = {d_rows:?}"
            );

            let plain = select(join(d(), r(), Expr::always()), d_equals_c());
            let directly_above = select(substituted(), d_equals_c());
            assert_eq!(
                bag(&in_d(directly_above)),
                bag(&plain),
                "Lemma 4.2, R = {r_rows:?}, D = {d_rows:?}"
            );
        }
    }
}

/// Every variant of `decorrelate_with` on three queries, for every `students`
/// of at most three ids and every `exams` of at most three rows, over ids
/// 1, 2 and NULL and grades 1 and 2: the count bug, where substitution uses
/// an equality directly above `exams`; the query of
/// `substitution_through_a_group_by`, where it uses one from above a group
/// by; and that query with a mark join below the group by, where it uses
/// that equality in the join's left side. The mark join stands for every
/// kind but inner, because its NULL marker is the hardest case. Each result,
/// before and after `materialise`, must equal the nested query's.
#[test]
fn decorrelation_on_every_small_table() {
    let ids: Vec<Vec<Value>> = small_values().into_iter().map(|v| vec![v]).collect();
    let exam_rows: Vec<Vec<Value>> = small_values()
        .into_iter()
        .flat_map(|sid| [1, 2].map(|g| vec![sid.clone(), Value::from(g)]))
        .collect();
    let count_bug = |s: Rel, e: Rel| {
        let n = group_by(
            select(e, corr("e")),
            attrs(&[]),
            vec![("n", Agg::CountStar)],
        );
        dep_join(s, n, Expr::always())
    };
    let through_group_by = |s: Rel, e: Rel| {
        let above_id = col("s.id").coalesce(lit(0)).lt(col("e.grade"));
        let per_student = group_by(
            select(e, above_id),
            attrs(&["e.sid"]),
            vec![("n", Agg::CountStar)],
        );
        let n = project(select(per_student, corr("e")), attrs(&["n"]));
        dep_single_join(s, n, Expr::always())
    };
    for s_rows in bags_of(&ids, 3) {
        for e_rows in bags_of(&exam_rows, 3) {
            let s = || scan("s", &["id"], s_rows.clone());
            let e = || scan("e", &["sid", "grade"], e_rows.clone());
            let beside_a_join =
                substitution_beside_a_join_query(JoinKind::Mark("m".into()), s(), e());
            let queries = [
                ("count bug", count_bug(s(), e())),
                ("group by", through_group_by(s(), e())),
                ("beside a join", beside_a_join),
            ];
            for (name, q) in queries {
                let expected = bag(&q);
                for (order, when, substitute) in VARIANTS {
                    let out = decorrelate_with(&q, order, when, substitute);
                    let case = format!("{name}, {order:?}, {when:?}, {substitute:?}, s = {s_rows:?}, e = {e_rows:?}");
                    assert!(!contains_dependent_join(&out), "{case}");
                    assert_eq!(bag(&out), expected, "{case}");
                    assert_eq!(bag(&materialise(&out)), expected, "{case}, materialised");
                }
            }
        }
    }
}

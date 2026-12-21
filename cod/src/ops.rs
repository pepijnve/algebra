//! The operators.
//!
//! Each operator evaluates its input one tuple at a time. Joins are nested
//! loops. Set projection and the set operations remove duplicates with a
//! `BTreeSet` and a `BTreeMap`.
//!
//! Semantics follow Neumann's papers: everything is a bag (duplicates are
//! kept), except [`set_project`], the duplicate-eliminating projection the
//! papers use to compute the domain `D`, and the distinct forms of the set
//! operations, such as [`union`].
//!
//! [`domain`] and [`materialised`] are not operators of the papers' algebra.
//! [`domain`] marks the domain `D` of a dependent join, and [`materialised`]
//! computes an expression once and lets several places read it.
//!
//! Fields are public so that the rewrite rules in [`crate::unnest`] can take
//! nodes apart.
//!
//! The constructors check that an expression is well formed, and panic where
//! it isn't. In particular, no operator may output two attributes with the
//! same name, and the two sides of a join may only share the attributes it
//! joins on with `natural`. Two subtrees that never become the inputs of one
//! join may produce the same name, except that no node in a dependent join's
//! right side may produce a name that its left side produces. The
//! constructors don't check that, but [`crate::unnest::decorrelate_with`]
//! does.

use crate::expr::{latex_name, Expr};
use crate::rel::{downcast, Rel, Relation};
use crate::value::{Attr, Attrs, Tuple, Value};
use std::any::Any;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

fn set_str(s: &Attrs) -> String {
    s.iter().cloned().collect::<Vec<_>>().join(", ")
}

/// Attributes as a LaTeX list, `\emptyset` if there are none.
fn set_latex(s: &Attrs) -> String {
    if s.is_empty() {
        return "\\emptyset".to_string();
    }
    s.iter()
        .map(|a| latex_name(a))
        .collect::<Vec<_>>()
        .join(", ")
}

// ---------------------------------------------------------------------------
// Scan
// ---------------------------------------------------------------------------

/// A base table. Its attributes are `alias.column`.
pub struct Scan {
    /// The table's name in the query, the `alias` in `alias.column`.
    pub alias: String,
    /// The attributes, already qualified with `alias`.
    pub attrs: Attrs,
    /// The rows, each a tuple with exactly `attrs`.
    pub rows: Rc<Vec<Tuple>>,
}

/// `scan("s", &["id", "name"], vec![row![1, "Ann"], row![2, "Bob"]])`
/// produces tuples with attributes `s.id` and `s.name`.
pub fn scan(alias: &str, columns: &[&str], rows: Vec<Vec<Value>>) -> Rel {
    let names: Vec<Attr> = columns.iter().map(|c| format!("{alias}.{c}")).collect();
    let attrs: Attrs = names.iter().cloned().collect();
    assert_eq!(
        attrs.len(),
        names.len(),
        "scan {alias}: the columns {columns:?} repeat a name"
    );
    let tuples = rows
        .into_iter()
        .map(|row| {
            assert_eq!(row.len(), names.len(), "row width does not match columns");
            Tuple(names.iter().cloned().zip(row).collect())
        })
        .collect();
    Rc::new(Scan {
        alias: alias.to_string(),
        attrs,
        rows: Rc::new(tuples),
    })
}

impl Relation for Scan {
    fn attrs(&self) -> Attrs {
        self.attrs.clone()
    }
    fn free(&self) -> Attrs {
        Attrs::new()
    }
    fn eval(&self, _env: &Tuple) -> Box<dyn Iterator<Item = Tuple>> {
        let rows = self.rows.clone();
        Box::new((0..rows.len()).map(move |i| rows[i].clone()))
    }
    fn label(&self) -> String {
        format!("scan {}", self.alias)
    }
    fn latex(&self) -> String {
        latex_name(&self.alias)
    }
    fn describe(&self) -> String {
        format!("Scan: reads all rows of the table {}.", self.alias)
    }
    fn inputs(&self) -> Vec<Rel> {
        vec![]
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

// ---------------------------------------------------------------------------
// Rename  ρ_n(T)
// ---------------------------------------------------------------------------

/// `ρ_n(input)`: give a relation the name `n`. Every attribute `x.col`
/// becomes `n.col`, except those in `keep`. The rows are unchanged.
pub struct Rename {
    /// The relation to rename.
    pub input: Rel,
    /// The new name, which replaces the part before the `.`.
    pub name: String,
    /// Attributes that keep their name. Empty for a rename in a query;
    /// general unnesting uses it to keep the attributes of `D`.
    pub keep: Attrs,
}

/// `ρ_n(input)`: rename every attribute `x.col` of `input` to `n.col`.
/// Use it to scan the same table twice under different names.
pub fn rename(input: Rel, name: &str) -> Rel {
    rename_keeping(input, name, Attrs::new())
}

/// `ρ_{n; keep K}(input)`: like [`rename`], but the attributes in `keep`
/// keep their name.
///
/// Panics if two attributes would get the same name.
pub fn rename_keeping(input: Rel, name: &str, keep: Attrs) -> Rel {
    let rename = Rename {
        input,
        name: name.to_string(),
        keep,
    };
    let mut renamed: BTreeMap<Attr, Attr> = BTreeMap::new();
    for a in rename.input.attrs() {
        let new = rename.new_name(&a);
        if let Some(other) = renamed.insert(new.clone(), a.clone()) {
            panic!(
                "{}: both {other} and {a} would be named {new}",
                rename.label()
            );
        }
    }
    Rc::new(rename)
}

/// Method syntax for [`rename`]: `exams.rename("e")` is
/// `rename(exams, "e")`. `Rel` is an `Rc`, which can't have methods of its
/// own here, so this trait adds one.
pub trait RenameExt {
    /// `rename(self, name)`.
    fn rename(self, name: &str) -> Rel;
}

impl RenameExt for Rel {
    fn rename(self, name: &str) -> Rel {
        rename(self, name)
    }
}

impl Rename {
    fn new_name(&self, attr: &str) -> Attr {
        if self.keep.contains(attr) {
            return attr.to_string();
        }
        let col = attr.rsplit('.').next().unwrap_or(attr);
        format!("{}.{col}", self.name)
    }
}

impl Relation for Rename {
    fn attrs(&self) -> Attrs {
        self.input
            .attrs()
            .iter()
            .map(|a| self.new_name(a))
            .collect()
    }
    fn free(&self) -> Attrs {
        self.input.free()
    }
    fn eval(&self, env: &Tuple) -> Box<dyn Iterator<Item = Tuple>> {
        let names: BTreeMap<Attr, Attr> = self
            .input
            .attrs()
            .iter()
            .map(|a| (a.clone(), self.new_name(a)))
            .collect();
        Box::new(self.input.eval(env).map(move |t| {
            Tuple(
                t.0.into_iter()
                    .map(|(a, v)| (names[&a].clone(), v))
                    .collect(),
            )
        }))
    }
    fn label(&self) -> String {
        if self.keep.is_empty() {
            format!("ρ[{}]", self.name)
        } else {
            format!("ρ[{}; keep {}]", self.name, set_str(&self.keep))
        }
    }
    fn latex(&self) -> String {
        if self.keep.is_empty() {
            format!("\\rho_{{{}}}", latex_name(&self.name))
        } else {
            format!(
                "\\rho_{{{}; \\mathrm{{keep}}\\ {}}}",
                latex_name(&self.name),
                set_latex(&self.keep)
            )
        }
    }
    fn describe(&self) -> String {
        let rename = format!(
            "Rename: gives the attributes of its input the prefix {0}., so that x.col becomes {0}.col",
            self.name
        );
        if self.keep.is_empty() {
            format!("{rename}. The rows are unchanged.")
        } else {
            format!(
                "{rename}, except {}, which keep their names. The rows are unchanged.",
                set_str(&self.keep)
            )
        }
    }
    fn inputs(&self) -> Vec<Rel> {
        vec![self.input.clone()]
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

// ---------------------------------------------------------------------------
// Selection  σ_p(T)
// ---------------------------------------------------------------------------

/// `σ_p(T)`: the tuples of `T` for which `p` holds. See [`select`].
pub struct Select {
    /// The relation to filter.
    pub input: Rel,
    /// The predicate. A tuple is kept only if it is `true`, not NULL.
    pub pred: Expr,
}

/// `σ_p(input)`. The predicate may mention outer attributes; those become
/// free variables.
pub fn select(input: Rel, pred: Expr) -> Rel {
    Rc::new(Select { input, pred })
}

impl Relation for Select {
    fn attrs(&self) -> Attrs {
        self.input.attrs()
    }
    fn free(&self) -> Attrs {
        // F(σ_p(T)) := F(T) ∪ (cols(p) ∖ A(T))
        let mut f = self.input.free();
        f.extend(self.pred.cols().difference(&self.input.attrs()).cloned());
        f
    }
    fn eval(&self, env: &Tuple) -> Box<dyn Iterator<Item = Tuple>> {
        let env = env.clone();
        let pred = self.pred.clone();
        Box::new(
            self.input
                .eval(&env)
                .filter(move |t| pred.holds(&env.concat(t))),
        )
    }
    fn label(&self) -> String {
        format!("σ[{}]", self.pred)
    }
    fn latex(&self) -> String {
        format!("\\sigma_{{{}}}", self.pred.latex())
    }
    fn describe(&self) -> String {
        format!(
            "Selection: keeps the rows of its input where {} is true.",
            self.pred
        )
    }
    fn inputs(&self) -> Vec<Rel> {
        vec![self.input.clone()]
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

// ---------------------------------------------------------------------------
// Map  χ_{a:e}(T)
// ---------------------------------------------------------------------------

/// `χ_{a:e}(T)`: add a computed attribute `a` to every tuple.
pub struct Map {
    /// The relation to extend.
    pub input: Rel,
    /// The name of the new attribute.
    pub name: Attr,
    /// The expression that computes its value from each tuple.
    pub expr: Expr,
}

/// `χ_{name:expr}(input)`: add the attribute `name`, computed by `expr`,
/// to every tuple of `input`. `expr` may read outer attributes, which then
/// become free variables.
///
/// Panics if `input` already has an attribute `name`.
pub fn map(input: Rel, name: &str, expr: Expr) -> Rel {
    assert!(
        !input.attrs().contains(name),
        "χ[{name}: {expr}]: the input already has an attribute {name}"
    );
    Rc::new(Map {
        input,
        name: name.to_string(),
        expr,
    })
}

impl Relation for Map {
    fn attrs(&self) -> Attrs {
        let mut a = self.input.attrs();
        a.insert(self.name.clone());
        a
    }
    fn free(&self) -> Attrs {
        let mut f = self.input.free();
        f.extend(self.expr.cols().difference(&self.input.attrs()).cloned());
        f
    }
    fn eval(&self, env: &Tuple) -> Box<dyn Iterator<Item = Tuple>> {
        let (env, name, expr) = (env.clone(), self.name.clone(), self.expr.clone());
        Box::new(self.input.eval(&env).map(move |mut t| {
            let v = expr.eval(&env.concat(&t));
            t.0.insert(name.clone(), v);
            t
        }))
    }
    fn label(&self) -> String {
        format!("χ[{}: {}]", self.name, self.expr)
    }
    fn latex(&self) -> String {
        format!(
            "\\chi_{{{} : {}}}",
            latex_name(&self.name),
            self.expr.latex()
        )
    }
    fn describe(&self) -> String {
        format!(
            "Map: adds the attribute {} to each row of its input, computed as {}.",
            self.name, self.expr
        )
    }
    fn inputs(&self) -> Vec<Rel> {
        vec![self.input.clone()]
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

// ---------------------------------------------------------------------------
// Projection  Π_A(T)  (bag)  and set projection  Π^set_A(T)  (duplicates removed)
// ---------------------------------------------------------------------------

/// `Π_A(T)`: keep only the attributes `A`. See [`project`] and
/// [`set_project`].
pub struct Project {
    /// The relation to project.
    pub input: Rel,
    /// The attributes to keep.
    pub attrs: Attrs,
    /// Whether duplicate tuples are removed: `true` for [`set_project`].
    pub distinct: bool,
}

/// Bag projection: keeps duplicates, like SQL `SELECT` without `DISTINCT`.
///
/// Panics if `input` lacks one of `attrs`. A projection can't read an
/// attribute from the environment.
pub fn project(input: Rel, attrs: Attrs) -> Rel {
    projection(input, attrs, false)
}

/// Set projection: removes duplicates. NULLs count as equal (IS semantics),
/// so `{NULL, NULL}` collapses to one row. The papers compute the domain
/// `D` with this operator.
///
/// Panics if `input` lacks one of `attrs`, as [`project`] does.
pub fn set_project(input: Rel, attrs: Attrs) -> Rel {
    projection(input, attrs, true)
}

fn projection(input: Rel, attrs: Attrs, distinct: bool) -> Rel {
    let projection = Project {
        input,
        attrs,
        distinct,
    };
    let missing: Attrs = projection
        .attrs
        .difference(&projection.input.attrs())
        .cloned()
        .collect();
    assert!(
        missing.is_empty(),
        "{}: the input has no attribute {}",
        projection.label(),
        set_str(&missing)
    );
    Rc::new(projection)
}

impl Relation for Project {
    fn attrs(&self) -> Attrs {
        self.attrs.clone()
    }
    fn free(&self) -> Attrs {
        self.input.free()
    }
    fn eval(&self, env: &Tuple) -> Box<dyn Iterator<Item = Tuple>> {
        let attrs = self.attrs.clone();
        let projected = self.input.eval(env).map(move |t| t.project(&attrs));
        if self.distinct {
            let mut seen = BTreeSet::new();
            Box::new(projected.filter(move |t| seen.insert(t.clone())))
        } else {
            Box::new(projected)
        }
    }
    fn label(&self) -> String {
        if self.distinct {
            format!("Π_set[{}]", set_str(&self.attrs))
        } else {
            format!("Π[{}]", set_str(&self.attrs))
        }
    }
    fn latex(&self) -> String {
        let set = if self.distinct {
            "^{\\mathrm{set}}"
        } else {
            ""
        };
        format!("\\Pi{set}_{{{}}}", set_latex(&self.attrs))
    }
    fn describe(&self) -> String {
        if self.distinct {
            format!(
                "Set projection: keeps only the attributes {} of each row, and removes duplicate rows.",
                set_str(&self.attrs)
            )
        } else {
            format!(
                "Projection: keeps only the attributes {} of each row. Duplicate rows are kept.",
                set_str(&self.attrs)
            )
        }
    }
    fn inputs(&self) -> Vec<Rel> {
        vec![self.input.clone()]
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

// ---------------------------------------------------------------------------
// Group by  Γ_{A; a:f}(T)
// ---------------------------------------------------------------------------

/// An aggregate function.
#[derive(Clone, Debug)]
pub enum Agg {
    /// `count(*)`: number of tuples.
    CountStar,
    /// `count(a)`: number of non-NULL values.
    Count(Attr),
    /// `sum(a)`: the sum of the non-NULL values, NULL if there are none.
    Sum(Attr),
    /// `min(a)`: the smallest non-NULL value, NULL if there are none.
    Min(Attr),
    /// `max(a)`: the largest non-NULL value, NULL if there are none.
    Max(Attr),
}

impl Agg {
    fn input_attr(&self) -> Option<&Attr> {
        match self {
            Agg::CountStar => None,
            Agg::Count(a) | Agg::Sum(a) | Agg::Min(a) | Agg::Max(a) => Some(a),
        }
    }

    /// Aggregate a group. As in SQL, NULLs are ignored, and `sum`, `min`
    /// and `max` of nothing are NULL. Panics if `sum` meets a value that
    /// isn't an integer, or `min` or `max` meets values of two types.
    pub fn compute(&self, group: &[Tuple]) -> Value {
        let values = || {
            let a = self.input_attr().unwrap();
            group
                .iter()
                .map(move |t| t.get(a).unwrap().clone())
                .filter(|v| *v != Value::Null)
        };
        let comparable = |values: Vec<Value>| {
            if let Some([x, y]) = values
                .windows(2)
                .find(|w| std::mem::discriminant(&w[0]) != std::mem::discriminant(&w[1]))
            {
                panic!("{self}: can't compare {x} with {y}");
            }
            values.into_iter()
        };
        match self {
            Agg::CountStar => Value::Int(group.len() as i64),
            Agg::Count(_) => Value::Int(values().count() as i64),
            Agg::Sum(_) => values()
                .map(|v| match v {
                    Value::Int(i) => i,
                    other => panic!("{self}: can't add {other}"),
                })
                .reduce(|x, y| x + y)
                .map_or(Value::Null, Value::Int),
            Agg::Min(_) => comparable(values().collect()).min().unwrap_or(Value::Null),
            Agg::Max(_) => comparable(values().collect()).max().unwrap_or(Value::Null),
        }
    }

    /// `f(∅)`: the value over an empty input. This is NULL, except for the
    /// counts, which are 0. That difference causes the "count bug".
    pub fn empty_value(&self) -> Value {
        self.compute(&[])
    }
}

impl std::fmt::Display for Agg {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Agg::CountStar => write!(f, "count(*)"),
            Agg::Count(a) => write!(f, "count({a})"),
            Agg::Sum(a) => write!(f, "sum({a})"),
            Agg::Min(a) => write!(f, "min({a})"),
            Agg::Max(a) => write!(f, "max({a})"),
        }
    }
}

impl Agg {
    /// The aggregate as LaTeX, such as `\mathrm{min}(\mathrm{e.grade})`.
    pub fn latex(&self) -> String {
        let (name, attr) = match self {
            Agg::CountStar => return "\\mathrm{count}(*)".to_string(),
            Agg::Count(a) => ("count", a),
            Agg::Sum(a) => ("sum", a),
            Agg::Min(a) => ("min", a),
            Agg::Max(a) => ("max", a),
        };
        format!("\\mathrm{{{name}}}({})", latex_name(attr))
    }
}

/// `Γ_{A; a:f}(T)`: group the tuples of `T` and aggregate each group. See
/// [`group_by`].
pub struct GroupBy {
    /// The relation to group.
    pub input: Rel,
    /// The grouping attributes `A`. Empty for an aggregate without
    /// `GROUP BY`.
    pub group: Attrs,
    /// The aggregates, each with the name of the attribute it produces.
    pub aggs: Vec<(Attr, Agg)>,
}

/// `Γ_{A; a1:f1, a2:f2}(input)`. With an empty `group`, it always produces
/// exactly one tuple, even for an empty input, like SQL without `GROUP BY`.
///
/// Panics if `input` lacks a grouping attribute or an attribute an aggregate
/// reads, or if an aggregate's name is a grouping attribute or another
/// aggregate's name.
pub fn group_by(input: Rel, group: Attrs, aggs: Vec<(&str, Agg)>) -> Rel {
    let aggs = aggs.into_iter().map(|(n, f)| (n.to_string(), f)).collect();
    let g = GroupBy { input, group, aggs };
    let input_attrs = g.input.attrs();
    let missing: Attrs = g.group.difference(&input_attrs).cloned().collect();
    assert!(
        missing.is_empty(),
        "{}: the input has no attribute {}",
        g.label(),
        set_str(&missing)
    );
    let mut names = g.group.clone();
    for (name, f) in &g.aggs {
        if let Some(a) = f.input_attr() {
            assert!(
                input_attrs.contains(a),
                "{}: the input has no attribute {a}",
                g.label()
            );
        }
        assert!(
            names.insert(name.clone()),
            "{}: two attributes are named {name}",
            g.label()
        );
    }
    Rc::new(g)
}

impl Relation for GroupBy {
    fn attrs(&self) -> Attrs {
        let mut a = self.group.clone();
        a.extend(self.aggs.iter().map(|(n, _)| n.clone()));
        a
    }
    fn free(&self) -> Attrs {
        self.input.free()
    }
    fn eval(&self, env: &Tuple) -> Box<dyn Iterator<Item = Tuple>> {
        let mut groups: BTreeMap<Tuple, Vec<Tuple>> = BTreeMap::new();
        for t in self.input.eval(env) {
            groups.entry(t.project(&self.group)).or_default().push(t);
        }
        if self.group.is_empty() && groups.is_empty() {
            groups.insert(Tuple::empty(), vec![]);
        }
        let aggs = self.aggs.clone();
        Box::new(groups.into_iter().map(move |(mut key, rows)| {
            for (name, f) in &aggs {
                key.0.insert(name.clone(), f.compute(&rows));
            }
            key
        }))
    }
    fn label(&self) -> String {
        let aggs: Vec<String> = self.aggs.iter().map(|(n, f)| format!("{n}: {f}")).collect();
        format!("Γ[{}; {}]", set_str(&self.group), aggs.join(", "))
    }
    fn latex(&self) -> String {
        let aggs: Vec<String> = self
            .aggs
            .iter()
            .map(|(n, f)| format!("{} : {}", latex_name(n), f.latex()))
            .collect();
        format!(
            "\\Gamma_{{{}; {}}}",
            set_latex(&self.group),
            aggs.join(", ")
        )
    }
    fn describe(&self) -> String {
        let aggs: Vec<String> = self
            .aggs
            .iter()
            .map(|(n, f)| format!("{n} = {f}"))
            .collect();
        if self.group.is_empty() {
            format!(
                "Aggregation: computes {} over all rows of its input, as one row, also when the input is empty.",
                aggs.join(", ")
            )
        } else {
            format!(
                "Grouping: groups the rows of its input by {}, and computes {} for each group, one row per group.",
                set_str(&self.group),
                aggs.join(", ")
            )
        }
    }
    fn inputs(&self) -> Vec<Rel> {
        vec![self.input.clone()]
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

// ---------------------------------------------------------------------------
// Joins
// ---------------------------------------------------------------------------

/// The join variants. They differ in what they output for a left tuple,
/// given its matching right tuples. The mark join also needs to know
/// whether the predicate was unknown for some right tuple.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JoinKind {
    /// `⋈`: one output per match, `l ∘ r`.
    Inner,
    /// `⋉`: `l` once if there is at least one match.
    Semi,
    /// `▷`: `l` once if there is no match.
    Anti,
    /// `⟕`: like inner, but `l ∘ NULLs` if there is no match.
    LeftOuter,
    /// `⟕¹`: like left outer, but more than one match is an error. This is
    /// how HyPer translates a scalar subquery, which must return at most one
    /// row. `cod` has no error path, so evaluation panics.
    Single,
    /// `⋈ᴹ`: `l` once, extended with a marker attribute of the given name
    /// that says whether `l` has a match. This is how HyPer translates a
    /// predicate subquery such as `EXISTS` or `= ANY` that a semi join can't
    /// express, for example inside a disjunction.
    ///
    /// The marker is three-valued, `∃r: p(l ∘ r)` in SQL logic: `true` if
    /// the predicate is true for some `r`, otherwise NULL if it is unknown
    /// for some `r`, otherwise `false`. With no `r` at all it is `false`.
    Mark(Attr),
}

impl JoinKind {
    fn symbol(&self) -> &'static str {
        match self {
            JoinKind::Inner => "⋈",
            JoinKind::Semi => "⋉",
            JoinKind::Anti => "▷",
            JoinKind::LeftOuter => "⟕",
            JoinKind::Single => "⟕¹",
            JoinKind::Mark(_) => "⋈ᴹ",
        }
    }

    /// The symbol as LaTeX, and the superscript that tells the single and
    /// mark joins apart from the outer and inner joins. `\leftouterjoin`
    /// and `\antijoin` are macros of the book.
    fn latex_symbol(&self) -> (&'static str, Option<&'static str>) {
        match self {
            JoinKind::Inner => ("\\bowtie", None),
            JoinKind::Semi => ("\\ltimes", None),
            JoinKind::Anti => ("\\antijoin", None),
            JoinKind::LeftOuter => ("\\leftouterjoin", None),
            JoinKind::Single => ("\\leftouterjoin", Some("1")),
            JoinKind::Mark(_) => ("\\bowtie", Some("M")),
        }
    }
}

/// The output for one left tuple. Shared by the regular and the dependent
/// join: they differ only in how `rights` was produced.
///
/// A right tuple matches when the predicate holds and it agrees with
/// `l` on the `natural` attributes. That is the papers' "natural join on
/// D": the attributes have the same name on both sides, are compared with
/// IS semantics (NULL matches NULL), and appear once in the output.
fn combine(j: &JoinSpec, env: &Tuple, l: &Tuple, rights: &[Tuple]) -> Vec<Tuple> {
    let candidates: Vec<Tuple> = rights
        .iter()
        .filter(|r| j.natural.iter().all(|a| l.get(a) == r.get(a)))
        .map(|r| l.concat(r))
        .collect();
    let matches: Vec<Tuple> = candidates
        .iter()
        .filter(|lr| j.pred.holds(&env.concat(lr)))
        .cloned()
        .collect();
    match &j.kind {
        JoinKind::Inner => matches,
        JoinKind::Semi => {
            if matches.is_empty() {
                vec![]
            } else {
                vec![l.clone()]
            }
        }
        JoinKind::Anti => {
            if matches.is_empty() {
                vec![l.clone()]
            } else {
                vec![]
            }
        }
        JoinKind::LeftOuter => {
            if matches.is_empty() {
                vec![padded(j, l)]
            } else {
                matches
            }
        }
        JoinKind::Single => match matches.len() {
            0 => vec![padded(j, l)],
            1 => matches,
            n => panic!(
                "single join: left tuple {l} has {n} matches, \
                 but a scalar subquery must return at most one row"
            ),
        },
        // The marker needs more than the matches: whether the predicate was
        // unknown for some candidate.
        JoinKind::Mark(marker) => {
            let values = candidates.iter().map(|lr| j.pred.eval(&env.concat(lr)));
            let mut t = l.clone();
            t.0.insert(marker.clone(), exists(values));
            vec![t]
        }
    }
}

/// `∃` in SQL's three-valued logic: the OR of all values, `false` for none.
fn exists(values: impl Iterator<Item = Value>) -> Value {
    let mut result = Value::Bool(false);
    for v in values {
        match v {
            Value::Bool(true) => return v,
            Value::Bool(false) => {}
            _ => result = Value::Null,
        }
    }
    result
}

/// `l ∘ NULLs`: `l` with NULL for every right attribute it doesn't share.
fn padded(j: &JoinSpec, l: &Tuple) -> Tuple {
    let pad = j.right_attrs.difference(&j.natural);
    l.concat(&Tuple(pad.map(|a| (a.clone(), Value::Null)).collect()))
}

/// Everything `combine` needs, captured once per `eval`.
#[derive(Clone)]
struct JoinSpec {
    kind: JoinKind,
    pred: Expr,
    natural: Attrs,
    right_attrs: Attrs,
}

fn join_attrs(kind: &JoinKind, left: &Rel, right: &Rel) -> Attrs {
    match kind {
        JoinKind::Semi | JoinKind::Anti => left.attrs(),
        JoinKind::Mark(marker) => {
            let mut a = left.attrs();
            a.insert(marker.clone());
            a
        }
        JoinKind::Inner | JoinKind::LeftOuter | JoinKind::Single => {
            let mut a = left.attrs();
            a.extend(right.attrs());
            a
        }
    }
}

/// Panic unless the two sides share exactly the `natural` attributes, and a
/// mark join's marker is a new name. `label` names the join in the message.
fn check_join(label: &str, kind: &JoinKind, left: &Rel, right: &Rel, natural: &Attrs) {
    let (l, r) = (left.attrs(), right.attrs());
    let shared: Attrs = l.intersection(&r).cloned().collect();
    let unmatched: Attrs = shared.difference(natural).cloned().collect();
    assert!(
        unmatched.is_empty(),
        "{label}: both sides have {}; rename one side, or join on them with `natural`",
        set_str(&unmatched)
    );
    let missing: Attrs = natural.difference(&shared).cloned().collect();
    assert!(
        missing.is_empty(),
        "{label}: natural join on {}, which not both sides have",
        set_str(&missing)
    );
    if let JoinKind::Mark(marker) = kind {
        assert!(
            !l.contains(marker),
            "{label}: the left side already has an attribute {marker}"
        );
    }
}

/// Attributes the predicate reads that neither side produces.
fn pred_free(pred: &Expr, left: &Rel, right: &Rel) -> Attrs {
    let mut produced = left.attrs();
    produced.extend(right.attrs());
    pred.cols().difference(&produced).cloned().collect()
}

fn join_label(kind: &JoinKind, dep: bool, pred: &Expr, natural: &Attrs) -> String {
    let dep = if dep { "dep" } else { "" };
    let pred = match kind {
        JoinKind::Mark(marker) => format!("{marker}: {pred}"),
        _ => pred.to_string(),
    };
    if natural.is_empty() {
        format!("{}{dep}[{pred}]", kind.symbol())
    } else {
        format!(
            "{}{dep}[{pred}; natural {}]",
            kind.symbol(),
            set_str(natural)
        )
    }
}

/// A join as LaTeX, in the book's notation: `\bowtie^{\mathrm{dep}}_{p}`
/// for a dependent join. An unconditional inner join is `\times`; other
/// unconditional joins have no subscript.
fn join_latex(kind: &JoinKind, dep: bool, pred: &Expr, natural: &Attrs) -> String {
    // An unconditional inner join is a cross product. We write it as `\times`
    // so that the expensive operation stands out.
    let unconditional = matches!(pred, Expr::Lit(Value::Bool(true)));
    if *kind == JoinKind::Inner && !dep && unconditional && natural.is_empty() {
        return "\\times".to_string();
    }
    let (symbol, kind_sup) = kind.latex_symbol();
    let mut sup: Vec<&str> = kind_sup.into_iter().collect();
    if dep {
        sup.push("\\mathrm{dep}");
    }
    let mut sub: Vec<String> = Vec::new();
    if !unconditional {
        sub.push(pred.latex());
    }
    if !natural.is_empty() {
        sub.push(format!("\\mathrm{{natural}}\\ {}", set_latex(natural)));
    }
    let mut sub = sub.join(" \\land ");
    if let JoinKind::Mark(marker) = kind {
        sub = format!("{} : {}", latex_name(marker), sub);
    }
    let mut out = symbol.to_string();
    if !sup.is_empty() {
        out.push_str(&format!("^{{{}}}", sup.join(", ")));
    }
    if !sub.is_empty() {
        out.push_str(&format!("_{{{sub}}}"));
    }
    out
}

/// A join's name for [`Relation::describe`], such as `Left outer join`, and
/// what it does with each left row, as a phrase that follows "it".
fn join_describe(
    kind: &JoinKind,
    dep: bool,
    pred: &Expr,
    natural: &Attrs,
) -> (&'static str, String) {
    // A dependent join's right input is evaluated for each left row.
    let right = if dep {
        "right row produced for it"
    } else {
        "row of the right input"
    };
    let mut conditions = Vec::new();
    if !matches!(pred, Expr::Lit(Value::Bool(true))) {
        conditions.push(format!("{pred} is true"));
    }
    if !natural.is_empty() {
        conditions.push(format!(
            "the values of {} are equal on both sides (NULL equals NULL)",
            set_str(natural)
        ));
    }
    let condition = if conditions.is_empty() {
        String::new()
    } else {
        format!(" where {}", conditions.join(" and "))
    };
    // Every kind is listed, so that a new kind needs a description.
    match kind {
        JoinKind::Inner if !dep && condition.is_empty() => (
            "Cross product",
            format!("pairs each row of the left input with each {right}"),
        ),
        JoinKind::Inner => (
            "Join",
            format!("pairs each row of the left input with each {right}{condition}"),
        ),
        JoinKind::Semi => (
            "Semi join",
            format!("keeps each row of the left input that has at least one {right}{condition}"),
        ),
        JoinKind::Anti => (
            "Anti join",
            format!("keeps each row of the left input that has no {right}{condition}"),
        ),
        JoinKind::LeftOuter => (
            "Left outer join",
            format!(
                "pairs each row of the left input with each {right}{condition}, \
                 and keeps a left row without such a match, with NULL for the attributes of the right input"
            ),
        ),
        JoinKind::Single => (
            "Single join",
            format!(
                "pairs each row of the left input with the one {right}{condition}, \
                 or with NULLs if there is none; more than one is an error. \
                 A scalar subquery is translated into this join"
            ),
        ),
        JoinKind::Mark(marker) => (
            "Mark join",
            format!(
                "keeps each row of the left input once, and adds the attribute {marker}: \
                 true if there is a {right}{condition}, NULL if there is none but the \
                 condition is unknown for some, and false otherwise"
            ),
        ),
    }
}

// --- Regular join  L ⋈_p R ---------------------------------------------------

/// A regular join. The right side is evaluated once, in the same
/// environment as the left side, so it cannot see the left tuple.
pub struct Join {
    /// Which join this is: inner, semi, anti and so on.
    pub kind: JoinKind,
    /// The left input. Every join kind outputs its attributes.
    pub left: Rel,
    /// The right input.
    pub right: Rel,
    /// The join predicate, evaluated against `env ∘ l ∘ r`.
    pub pred: Expr,
    /// Attributes both sides have, joined on with IS semantics (see
    /// `combine`). Empty for most joins.
    pub natural: Attrs,
}

/// The general constructor. The shorthands below cover the common cases.
///
/// Panics if the two sides share an attribute that isn't in `natural`, if
/// `natural` has an attribute that one side lacks, or if a mark join's
/// marker is an attribute of `left`.
pub fn join_with(kind: JoinKind, left: Rel, right: Rel, pred: Expr, natural: Attrs) -> Rel {
    check_join(
        &join_label(&kind, false, &pred, &natural),
        &kind,
        &left,
        &right,
        &natural,
    );
    Rc::new(Join {
        kind,
        left,
        right,
        pred,
        natural,
    })
}
/// `left ⋈_pred right`: an inner join. With [`Expr::always`] as the
/// predicate, it is a cross product.
pub fn join(left: Rel, right: Rel, pred: Expr) -> Rel {
    join_with(JoinKind::Inner, left, right, pred, Attrs::new())
}
/// `left ⋉_pred right`: the left tuples with at least one match.
pub fn semi_join(left: Rel, right: Rel, pred: Expr) -> Rel {
    join_with(JoinKind::Semi, left, right, pred, Attrs::new())
}
/// `left ▷_pred right`: the left tuples without a match.
pub fn anti_join(left: Rel, right: Rel, pred: Expr) -> Rel {
    join_with(JoinKind::Anti, left, right, pred, Attrs::new())
}
/// `left ⟕_pred right`: an inner join, plus each left tuple without a
/// match, with NULL for the right attributes.
pub fn left_outer_join(left: Rel, right: Rel, pred: Expr) -> Rel {
    join_with(JoinKind::LeftOuter, left, right, pred, Attrs::new())
}
/// `left ⟕¹_pred right`: a left outer join that panics when a left tuple
/// has more than one match. See [`JoinKind::Single`].
pub fn single_join(left: Rel, right: Rel, pred: Expr) -> Rel {
    join_with(JoinKind::Single, left, right, pred, Attrs::new())
}
/// `left ⋈ᴹ_pred right`, adding the marker attribute `marker`.
pub fn mark_join(left: Rel, right: Rel, marker: &str, pred: Expr) -> Rel {
    join_with(
        JoinKind::Mark(marker.to_string()),
        left,
        right,
        pred,
        Attrs::new(),
    )
}

impl Relation for Join {
    fn attrs(&self) -> Attrs {
        join_attrs(&self.kind, &self.left, &self.right)
    }
    fn free(&self) -> Attrs {
        // F(L ⋈_p R) := F(L) ∪ F(R) ∪ (cols(p) ∖ A(L) ∖ A(R))
        let mut f = self.left.free();
        f.extend(self.right.free());
        f.extend(pred_free(&self.pred, &self.left, &self.right));
        f
    }
    fn eval(&self, env: &Tuple) -> Box<dyn Iterator<Item = Tuple>> {
        let env = env.clone();
        let spec = JoinSpec {
            kind: self.kind.clone(),
            pred: self.pred.clone(),
            natural: self.natural.clone(),
            right_attrs: self.right.attrs(),
        };
        // Evaluate R once, in `env`: the left tuple isn't in scope.
        let rights: Vec<Tuple> = self.right.eval(&env).collect();
        Box::new(
            self.left
                .eval(&env)
                .flat_map(move |l| combine(&spec, &env, &l, &rights)),
        )
    }
    fn label(&self) -> String {
        join_label(&self.kind, false, &self.pred, &self.natural)
    }
    fn latex(&self) -> String {
        join_latex(&self.kind, false, &self.pred, &self.natural)
    }
    fn describe(&self) -> String {
        let (name, what) = join_describe(&self.kind, false, &self.pred, &self.natural);
        format!("{name}: {what}.")
    }
    fn inputs(&self) -> Vec<Rel> {
        vec![self.left.clone(), self.right.clone()]
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

// --- Dependent join  L ⋈dep_p R -----------------------------------------------

/// A dependent join. The right side is evaluated once for each left tuple,
/// with that tuple added to the environment. This is what makes the left
/// side's attributes visible to a correlated subquery on the right:
///
/// `L ⋈dep_p R := { l ∘ r | l ∈ L ∧ r ∈ R(l) ∧ p(l ∘ r) }`
pub struct DependentJoin {
    /// Which join this is: inner, semi, anti and so on.
    pub kind: JoinKind,
    /// The left input. Its tuples bind the free variables of `right`.
    pub left: Rel,
    /// The right input, evaluated once per left tuple.
    pub right: Rel,
    /// The join predicate, evaluated against `env ∘ l ∘ r`.
    pub pred: Expr,
    /// Attributes both sides have, joined on with IS semantics, as in
    /// [`Join::natural`]. Empty for most joins.
    pub natural: Attrs,
}

/// The general constructor. The shorthands below cover the common cases.
///
/// Panics in the same cases as [`join_with`].
pub fn dep_join_with(kind: JoinKind, left: Rel, right: Rel, pred: Expr, natural: Attrs) -> Rel {
    check_join(
        &join_label(&kind, true, &pred, &natural),
        &kind,
        &left,
        &right,
        &natural,
    );
    Rc::new(DependentJoin {
        kind,
        left,
        right,
        pred,
        natural,
    })
}
/// `left ⋈dep_pred right`: the dependent form of [`join`].
pub fn dep_join(left: Rel, right: Rel, pred: Expr) -> Rel {
    dep_join_with(JoinKind::Inner, left, right, pred, Attrs::new())
}
/// The dependent form of [`semi_join`], for `EXISTS`.
pub fn dep_semi_join(left: Rel, right: Rel, pred: Expr) -> Rel {
    dep_join_with(JoinKind::Semi, left, right, pred, Attrs::new())
}
/// The dependent form of [`anti_join`], for `NOT EXISTS`.
pub fn dep_anti_join(left: Rel, right: Rel, pred: Expr) -> Rel {
    dep_join_with(JoinKind::Anti, left, right, pred, Attrs::new())
}
/// The dependent form of [`left_outer_join`].
pub fn dep_left_outer_join(left: Rel, right: Rel, pred: Expr) -> Rel {
    dep_join_with(JoinKind::LeftOuter, left, right, pred, Attrs::new())
}
/// The dependent form of [`single_join`], for a scalar subquery.
pub fn dep_single_join(left: Rel, right: Rel, pred: Expr) -> Rel {
    dep_join_with(JoinKind::Single, left, right, pred, Attrs::new())
}
/// The dependent form of [`mark_join`], for a predicate subquery such as
/// `EXISTS` inside an `OR`.
pub fn dep_mark_join(left: Rel, right: Rel, marker: &str, pred: Expr) -> Rel {
    dep_join_with(
        JoinKind::Mark(marker.to_string()),
        left,
        right,
        pred,
        Attrs::new(),
    )
}

impl Relation for DependentJoin {
    fn attrs(&self) -> Attrs {
        join_attrs(&self.kind, &self.left, &self.right)
    }
    fn free(&self) -> Attrs {
        // F(L ⋈dep_p R) := F(L) ∪ (F(R) ∖ A(L)) ∪ (cols(p) ∖ A(L) ∖ A(R))
        // The left side binds R's free variables; whatever it doesn't bind
        // stays free and must come from further up.
        let mut f = self.left.free();
        f.extend(self.right.free().difference(&self.left.attrs()).cloned());
        f.extend(pred_free(&self.pred, &self.left, &self.right));
        f
    }
    fn eval(&self, env: &Tuple) -> Box<dyn Iterator<Item = Tuple>> {
        let env = env.clone();
        let right = self.right.clone();
        let spec = JoinSpec {
            kind: self.kind.clone(),
            pred: self.pred.clone(),
            natural: self.natural.clone(),
            right_attrs: right.attrs(),
        };
        Box::new(self.left.eval(&env).flat_map(move |l| {
            // Evaluate R again for every l, with l in scope: `env ∘ l`.
            let rights: Vec<Tuple> = right.eval(&env.concat(&l)).collect();
            combine(&spec, &env, &l, &rights)
        }))
    }
    fn label(&self) -> String {
        join_label(&self.kind, true, &self.pred, &self.natural)
    }
    fn latex(&self) -> String {
        join_latex(&self.kind, true, &self.pred, &self.natural)
    }
    fn describe(&self) -> String {
        let (name, what) = join_describe(&self.kind, true, &self.pred, &self.natural);
        let read: Attrs = self
            .right
            .free()
            .intersection(&self.left.attrs())
            .cloned()
            .collect();
        let read = if read.is_empty() {
            String::new()
        } else {
            format!(", reading {} from that row", set_str(&read))
        };
        format!(
            "Dependent {}: evaluates the right input once for each row of the left input{read}. Then it {what}.",
            name.to_lowercase()
        )
    }
    fn inputs(&self) -> Vec<Rel> {
        vec![self.left.clone(), self.right.clone()]
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

// ---------------------------------------------------------------------------
// Set operations  T1 ∪ T2,  T1 ∩ T2,  T1 ∖ T2
// ---------------------------------------------------------------------------

/// The set operations. Like the joins, they share one struct and differ in
/// how many copies of a tuple they output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetOpKind {
    /// `∪`: SQL `UNION`.
    Union,
    /// `∩`: SQL `INTERSECT`.
    Intersect,
    /// `∖`: SQL `EXCEPT`.
    Except,
}

/// `T1 ∪ T2`, `T1 ∩ T2` or `T1 ∖ T2`. Both inputs must have the same
/// attributes; rename them to the same name if they come from different
/// tables. Tuples compare with IS semantics (NULL matches NULL), as in SQL.
///
/// By default these are bag operations, SQL's `ALL` forms. For a tuple
/// that appears `a` times in `left` and `b` times in `right`, `∪` outputs
/// `a + b` copies, `∩` outputs `min(a, b)`, and `∖` outputs `max(a - b, 0)`.
/// With `distinct`, as in SQL's default forms, `a` and `b` are at most 1 and
/// so is the result: the same operation on the sets of tuples.
pub struct SetOp {
    /// Which operation this is: `∪`, `∩` or `∖`.
    pub kind: SetOpKind,
    /// The left input.
    pub left: Rel,
    /// The right input, with the same attributes as `left`.
    pub right: Rel,
    /// Whether this is the set form, SQL's default, rather than the `ALL`
    /// form.
    pub distinct: bool,
}

/// The general constructor. The shorthands below cover the six SQL forms.
///
/// Panics if `left` and `right` have different attributes.
pub fn set_op(kind: SetOpKind, left: Rel, right: Rel, distinct: bool) -> Rel {
    let op = SetOp {
        kind,
        left,
        right,
        distinct,
    };
    assert_eq!(
        op.left.attrs(),
        op.right.attrs(),
        "{} needs inputs with the same attributes; rename them to the same name",
        op.label()
    );
    Rc::new(op)
}
/// SQL `UNION ALL`.
pub fn union_all(left: Rel, right: Rel) -> Rel {
    set_op(SetOpKind::Union, left, right, false)
}
/// SQL `UNION`.
pub fn union(left: Rel, right: Rel) -> Rel {
    set_op(SetOpKind::Union, left, right, true)
}
/// SQL `INTERSECT ALL`.
pub fn intersect_all(left: Rel, right: Rel) -> Rel {
    set_op(SetOpKind::Intersect, left, right, false)
}
/// SQL `INTERSECT`.
pub fn intersect(left: Rel, right: Rel) -> Rel {
    set_op(SetOpKind::Intersect, left, right, true)
}
/// SQL `EXCEPT ALL`.
pub fn except_all(left: Rel, right: Rel) -> Rel {
    set_op(SetOpKind::Except, left, right, false)
}
/// SQL `EXCEPT`.
pub fn except(left: Rel, right: Rel) -> Rel {
    set_op(SetOpKind::Except, left, right, true)
}

impl Relation for SetOp {
    fn attrs(&self) -> Attrs {
        self.left.attrs()
    }
    fn free(&self) -> Attrs {
        let mut f = self.left.free();
        f.extend(self.right.free());
        f
    }
    fn eval(&self, env: &Tuple) -> Box<dyn Iterator<Item = Tuple>> {
        // Count the copies of every tuple on both sides.
        let mut counts: BTreeMap<Tuple, (usize, usize)> = BTreeMap::new();
        for t in self.left.eval(env) {
            counts.entry(t).or_default().0 += 1;
        }
        for t in self.right.eval(env) {
            counts.entry(t).or_default().1 += 1;
        }

        let (kind, distinct) = (self.kind, self.distinct);
        Box::new(counts.into_iter().flat_map(move |(t, (a, b))| {
            let (a, b) = if distinct {
                (a.min(1), b.min(1))
            } else {
                (a, b)
            };
            let n = match kind {
                SetOpKind::Union => a + b,
                SetOpKind::Intersect => a.min(b),
                SetOpKind::Except => a.saturating_sub(b),
            };
            let n = if distinct { n.min(1) } else { n };
            std::iter::repeat_n(t, n)
        }))
    }
    fn label(&self) -> String {
        let symbol = match self.kind {
            SetOpKind::Union => "∪",
            SetOpKind::Intersect => "∩",
            SetOpKind::Except => "∖",
        };
        if self.distinct {
            format!("{symbol}_set")
        } else {
            symbol.to_string()
        }
    }
    fn latex(&self) -> String {
        let symbol = match self.kind {
            SetOpKind::Union => "\\cup",
            SetOpKind::Intersect => "\\cap",
            SetOpKind::Except => "\\setminus",
        };
        if self.distinct {
            format!("{symbol}^{{\\mathrm{{set}}}}")
        } else {
            symbol.to_string()
        }
    }
    fn describe(&self) -> String {
        let what = match (self.kind, self.distinct) {
            (SetOpKind::Union, false) => "Union: the rows of both inputs, duplicates included",
            (SetOpKind::Union, true) => "Set union: the rows of both inputs, without duplicates",
            (SetOpKind::Intersect, false) => {
                "Intersection: the rows that are in both inputs, each as often as in the input that has it fewer times"
            }
            (SetOpKind::Intersect, true) => {
                "Set intersection: the rows that are in both inputs, without duplicates"
            }
            (SetOpKind::Except, false) => {
                "Difference: the rows of the left input, with one copy of a row removed for each copy of it in the right input"
            }
            (SetOpKind::Except, true) => {
                "Set difference: the rows of the left input that are not in the right input, without duplicates"
            }
        };
        format!("{what}.")
    }
    fn inputs(&self) -> Vec<Rel> {
        vec![self.left.clone(), self.right.clone()]
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

// ---------------------------------------------------------------------------
// Domain  D
// ---------------------------------------------------------------------------

/// The domain `D` of a dependent join. See [`domain`].
pub struct Domain {
    /// The set projection that computes the domain.
    pub input: Rel,
}

/// Mark the set projection `input` as a domain.
///
/// Every place that holds the returned `Rc` reads the same domain, but a
/// domain node evaluates its input wherever it appears, like any other
/// expression. [`crate::unnest::materialise`] later replaces it by one
/// [`materialised`] node, computed once.
///
/// `input` must be a set projection, [`set_project`]. Panics otherwise.
pub fn domain(input: Rel) -> Rel {
    assert!(
        downcast::<Project>(&input).is_some_and(|p| p.distinct),
        "a domain is a set projection, Π_set; got {}",
        input.label()
    );
    Rc::new(Domain { input })
}

impl Relation for Domain {
    fn attrs(&self) -> Attrs {
        self.input.attrs()
    }
    fn free(&self) -> Attrs {
        self.input.free()
    }
    fn eval(&self, env: &Tuple) -> Box<dyn Iterator<Item = Tuple>> {
        self.input.eval(env)
    }
    fn label(&self) -> String {
        "domain".to_string()
    }
    fn latex(&self) -> String {
        "D".to_string()
    }
    fn describe(&self) -> String {
        format!(
            "Domain: the distinct values of {}, the outer attributes that a correlated subquery reads. \
             The subquery is computed for each of these values rather than for each outer row, \
             and joined back to the outer rows on them.",
            set_str(&self.attrs())
        )
    }
    fn inputs(&self) -> Vec<Rel> {
        vec![self.input.clone()]
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

// ---------------------------------------------------------------------------
// Materialised common table expression
// ---------------------------------------------------------------------------

/// A materialised common table expression. See [`materialised`].
pub struct Materialised {
    /// The expression whose rows are computed once.
    pub input: Rel,
    /// The rows of `input`, keyed by the values of its free variables.
    cache: RefCell<BTreeMap<Tuple, Rc<Vec<Tuple>>>>,
}

/// `input`, computed once and read by every place that holds the returned
/// `Rc`, like SQL's `WITH … AS MATERIALIZED`. [`crate::explain`] prints its
/// subtree once, and a reference wherever the node appears again.
///
/// `input` may read attributes that an outer dependent join binds. It then
/// has rows for each binding of those attributes, and computes them once for
/// each binding.
pub fn materialised(input: Rel) -> Rel {
    Rc::new(Materialised {
        input,
        cache: RefCell::new(BTreeMap::new()),
    })
}

impl Relation for Materialised {
    fn attrs(&self) -> Attrs {
        self.input.attrs()
    }
    fn free(&self) -> Attrs {
        self.input.free()
    }
    fn eval(&self, env: &Tuple) -> Box<dyn Iterator<Item = Tuple>> {
        let key = env.project(&self.free());
        let rows = self
            .cache
            .borrow_mut()
            .entry(key)
            .or_insert_with_key(|key| Rc::new(self.input.eval(key).collect()))
            .clone();
        Box::new((0..rows.len()).map(move |i| rows[i].clone()))
    }
    fn label(&self) -> String {
        "materialised".to_string()
    }
    fn latex(&self) -> String {
        "\\mathrm{materialised}".to_string()
    }
    fn describe(&self) -> String {
        let free = self.free();
        let once = if free.is_empty() {
            "once".to_string()
        } else {
            format!("once for each value of {}", set_str(&free))
        };
        format!(
            "Materialised: computes its input {once} and keeps the rows, so that every place that reads this node reuses them."
        )
    }
    fn inputs(&self) -> Vec<Rel> {
        vec![self.input.clone()]
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

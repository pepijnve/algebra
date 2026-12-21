//! Values, attributes and tuples.
//!
//! A tuple is a map from attribute name to value ("s.id", "e.sid", ...).
//! The papers assume that "all relations occurring in a query will have
//! unique attribute names, even if they reference the same physical table".
//! cod requires less. The join constructors check that the two inputs of a
//! join share only the attributes it joins on with `natural`, and a join
//! combines only rows that agree on those. That makes concatenating two tuples (`l ∘ r` in the papers) a
//! plain map union. Other subtrees may produce the same name: the two inputs
//! of a set operation must, and unnesting creates copies on purpose, since a
//! domain keeps the names of the attributes it projects (`D_{s.id}` and the
//! scan of `students` both produce `s.id`). One restriction remains: no node
//! in a dependent join's right side may produce a name that the join's left
//! side produces. [`crate::unnest::decorrelate_with`] checks that.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// An attribute name, e.g. `"s.id"`.
pub type Attr = String;

/// A set of attributes, as returned by `A(T)` and `F(T)`.
pub type Attrs = BTreeSet<Attr>;

/// A single value.
///
/// `Null` is an ordinary variant, and the derived `PartialEq` says
/// `Null == Null`. That is the *IS* semantics (`IS NOT DISTINCT FROM`) the
/// papers use for the natural join on the domain `D` and for the `=_A`
/// attribute comparison. SQL's three-valued `=` lives in
/// [`crate::expr::Expr::Eq`] instead.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Value {
    /// SQL `NULL`: an unknown or missing value.
    Null,
    /// A boolean, the result of a comparison.
    Bool(bool),
    /// An integer.
    Int(i64),
    /// A string.
    Str(String),
}

impl From<i64> for Value {
    fn from(v: i64) -> Self {
        Value::Int(v)
    }
}
impl From<&str> for Value {
    fn from(v: &str) -> Self {
        Value::Str(v.to_string())
    }
}
impl From<bool> for Value {
    fn from(v: bool) -> Self {
        Value::Bool(v)
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Value::Null => write!(f, "NULL"),
            Value::Bool(b) => write!(f, "{b}"),
            Value::Int(i) => write!(f, "{i}"),
            Value::Str(s) => write!(f, "'{s}'"),
        }
    }
}

/// A tuple: attribute name -> value.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tuple(pub BTreeMap<Attr, Value>);

impl Tuple {
    /// The empty tuple. This is the environment you evaluate a closed
    /// (non-correlated) query in.
    pub fn empty() -> Tuple {
        Tuple::default()
    }

    /// The value of attribute `a`, or `None` if the tuple has no such
    /// attribute.
    pub fn get(&self, a: &str) -> Option<&Value> {
        self.0.get(a)
    }

    /// `A(t)`: the attributes this tuple has values for.
    pub fn attrs(&self) -> Attrs {
        self.0.keys().cloned().collect()
    }

    /// `self ∘ other`: tuple concatenation.
    ///
    /// If both tuples have an attribute, the value of `other` wins. A join
    /// only concatenates tuples that agree on the attributes they share (its
    /// `natural` attributes), so there the choice doesn't matter. An
    /// operator that evaluates an expression concatenates the input tuple
    /// over the environment, so a name the input produces hides the same
    /// name in the environment, as in SQL's scoping.
    pub fn concat(&self, other: &Tuple) -> Tuple {
        let mut out = self.0.clone();
        out.extend(other.0.iter().map(|(k, v)| (k.clone(), v.clone())));
        Tuple(out)
    }

    /// Keep only the given attributes.
    pub fn project(&self, attrs: &Attrs) -> Tuple {
        Tuple(
            self.0
                .iter()
                .filter(|(k, _)| attrs.contains(*k))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        )
    }
}

impl fmt::Display for Tuple {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let parts: Vec<String> = self.0.iter().map(|(k, v)| format!("{k}: {v}")).collect();
        write!(f, "[{}]", parts.join(", "))
    }
}

/// Build a set of attributes from string literals: `attrs(&["s.id", "s.name"])`.
pub fn attrs(names: &[&str]) -> Attrs {
    names.iter().map(|s| s.to_string()).collect()
}

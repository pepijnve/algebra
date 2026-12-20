//! Values, attributes and tuples.
//!
//! A tuple is a map from attribute name to value. Attribute names are
//! globally unique ("s.id", "e.sid", ...), just like Neumann assumes in the
//! papers: "all relations occurring in a query will have unique attribute
//! names, even if they reference the same physical table". That makes
//! concatenating two tuples (`l ∘ r` in the papers) a plain map union.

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
    /// Attribute names are unique, so this never has to pick between two
    /// values for the same name, except for a natural join, where both sides
    /// agree anyway.
    pub fn concat(&self, other: &Tuple) -> Tuple {
        let mut out = self.0.clone();
        out.extend(other.0.iter().map(|(k, v)| (k.clone(), v.clone())));
        Tuple(out)
    }

    /// Keep only the given attributes. Used by projection.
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

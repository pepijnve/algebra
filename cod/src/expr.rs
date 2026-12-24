//! Scalar expressions: the predicates in `σ_p` and `⋈_p`.
//!
//! An expression is evaluated against one tuple. For a join predicate that
//! tuple is `env ∘ l ∘ r`, so a column reference can resolve to the left
//! side, the right side, or an outer binding from a dependent join higher up.

use crate::value::{Attr, Attrs, Tuple, Value};
use std::fmt;

/// A scalar expression, evaluated against one tuple with [`Expr::eval`].
///
/// Build one with [`col`], [`lit`] and the methods below, such as
/// `col("s.id").eq(col("e.sid"))`.
#[derive(Clone, Debug)]
pub enum Expr {
    /// A column reference, e.g. `s.id`.
    Col(Attr),
    /// A constant.
    Lit(Value),
    /// SQL `=`: NULL if either side is NULL (three-valued logic).
    Eq(Box<Expr>, Box<Expr>),
    /// SQL `<>`: NULL if either side is NULL.
    Ne(Box<Expr>, Box<Expr>),
    /// SQL `<`: NULL if either side is NULL.
    Lt(Box<Expr>, Box<Expr>),
    /// SQL `<=`: NULL if either side is NULL.
    Le(Box<Expr>, Box<Expr>),
    /// SQL `>`: NULL if either side is NULL.
    Gt(Box<Expr>, Box<Expr>),
    /// SQL `>=`: NULL if either side is NULL.
    Ge(Box<Expr>, Box<Expr>),
    /// `IS NOT DISTINCT FROM`: never NULL, and NULL matches NULL.
    /// This is the comparison the papers use for the join on `D`.
    IsNotDistinct(Box<Expr>, Box<Expr>),
    /// SQL `AND`: `false` if either side is `false`, otherwise NULL if
    /// either side is NULL.
    And(Box<Expr>, Box<Expr>),
    /// SQL `OR`: `true` if either side is `true`, otherwise NULL if either
    /// side is NULL.
    Or(Box<Expr>, Box<Expr>),
    /// SQL `NOT`: NULL stays NULL.
    Not(Box<Expr>),
    /// Integer `+`: NULL if either side is NULL.
    Add(Box<Expr>, Box<Expr>),
    /// `COALESCE(a, b)`: `a` unless it is NULL, then `b`.
    Coalesce(Box<Expr>, Box<Expr>),
}

use Expr::*;

/// `col("s.id")`
pub fn col(name: &str) -> Expr {
    Col(name.to_string())
}

/// `lit(3)`, `lit("CS")`, `lit(Value::Null)`
pub fn lit(v: impl Into<Value>) -> Expr {
    Lit(v.into())
}

impl Expr {
    /// `self = other`, see [`Expr::Eq`].
    pub fn eq(self, other: Expr) -> Expr {
        Eq(Box::new(self), Box::new(other))
    }
    /// `self <> other`, see [`Expr::Ne`].
    pub fn ne(self, other: Expr) -> Expr {
        Ne(Box::new(self), Box::new(other))
    }
    /// `self < other`, see [`Expr::Lt`].
    pub fn lt(self, other: Expr) -> Expr {
        Lt(Box::new(self), Box::new(other))
    }
    /// `self <= other`, see [`Expr::Le`].
    pub fn le(self, other: Expr) -> Expr {
        Le(Box::new(self), Box::new(other))
    }
    /// `self > other`, see [`Expr::Gt`].
    pub fn gt(self, other: Expr) -> Expr {
        Gt(Box::new(self), Box::new(other))
    }
    /// `self >= other`, see [`Expr::Ge`].
    pub fn ge(self, other: Expr) -> Expr {
        Ge(Box::new(self), Box::new(other))
    }
    /// `self IS NOT DISTINCT FROM other`, see [`Expr::IsNotDistinct`].
    pub fn is_not_distinct(self, other: Expr) -> Expr {
        IsNotDistinct(Box::new(self), Box::new(other))
    }
    /// `self AND other`, see [`Expr::And`].
    pub fn and(self, other: Expr) -> Expr {
        And(Box::new(self), Box::new(other))
    }
    /// `self OR other`, see [`Expr::Or`].
    pub fn or(self, other: Expr) -> Expr {
        Or(Box::new(self), Box::new(other))
    }
    /// `NOT self`, see [`Expr::Not`].
    pub fn negate(self) -> Expr {
        Not(Box::new(self))
    }
    /// `self + other`, see [`Expr::Add`].
    pub fn plus(self, other: Expr) -> Expr {
        Add(Box::new(self), Box::new(other))
    }
    /// `COALESCE(self, other)`, see [`Expr::Coalesce`].
    pub fn coalesce(self, other: Expr) -> Expr {
        Coalesce(Box::new(self), Box::new(other))
    }

    /// The constant `true`, for an unconditional join (a cross product).
    pub fn always() -> Expr {
        Lit(Value::Bool(true))
    }

    /// Every attribute the expression reads.
    ///
    /// An operator's free variables are the attributes its predicate reads
    /// that its inputs don't produce, plus the free variables of its inputs.
    pub fn cols(&self) -> Attrs {
        let mut out = Attrs::new();
        self.collect_cols(&mut out);
        out
    }

    fn collect_cols(&self, out: &mut Attrs) {
        match self {
            Col(a) => {
                out.insert(a.clone());
            }
            Lit(_) => {}
            Eq(a, b)
            | Ne(a, b)
            | Lt(a, b)
            | Le(a, b)
            | Gt(a, b)
            | Ge(a, b)
            | IsNotDistinct(a, b)
            | And(a, b)
            | Or(a, b)
            | Add(a, b)
            | Coalesce(a, b) => {
                a.collect_cols(out);
                b.collect_cols(out);
            }
            Not(a) => a.collect_cols(out),
        }
    }

    /// Evaluate on one row. An attribute comes from `row`, or from `env`
    /// when `row` doesn't have it, so the row's attributes shadow those of
    /// the environment.
    ///
    /// Panics on an unbound column. That is the runtime version of the papers'
    /// remark that a free variable in `σ_{L.x<R.y}(R)` is a type error unless
    /// a dependent join binds it.
    ///
    /// Also panics on operands of the wrong type, such as `1 + 'a'`, `1 < 'a'`
    /// or `NOT 1`. NULL fits every type.
    pub fn eval(&self, env: &Tuple, row: &Tuple) -> Value {
        match self {
            Col(a) => row
                .get(a)
                .or_else(|| env.get(a))
                .cloned()
                .unwrap_or_else(|| {
                    panic!("unbound attribute {a} in row {row} with environment {env}")
                }),
            Lit(v) => v.clone(),
            Eq(a, b) => self.sql_cmp(a.eval(env, row), b.eval(env, row), |x, y| x == y),
            Ne(a, b) => self.sql_cmp(a.eval(env, row), b.eval(env, row), |x, y| x != y),
            Lt(a, b) => self.sql_cmp(a.eval(env, row), b.eval(env, row), |x, y| x < y),
            Le(a, b) => self.sql_cmp(a.eval(env, row), b.eval(env, row), |x, y| x <= y),
            Gt(a, b) => self.sql_cmp(a.eval(env, row), b.eval(env, row), |x, y| x > y),
            Ge(a, b) => self.sql_cmp(a.eval(env, row), b.eval(env, row), |x, y| x >= y),
            IsNotDistinct(a, b) => {
                let (x, y) = (a.eval(env, row), b.eval(env, row));
                self.check_comparable(&x, &y);
                Value::Bool(x == y)
            }
            And(a, b) => match (a.truth(env, row), b.truth(env, row)) {
                (Some(false), _) | (_, Some(false)) => Value::Bool(false),
                (Some(true), Some(true)) => Value::Bool(true),
                _ => Value::Null,
            },
            Or(a, b) => match (a.truth(env, row), b.truth(env, row)) {
                (Some(true), _) | (_, Some(true)) => Value::Bool(true),
                (Some(false), Some(false)) => Value::Bool(false),
                _ => Value::Null,
            },
            Not(a) => a.truth(env, row).map_or(Value::Null, |b| Value::Bool(!b)),
            Add(a, b) => match (a.eval(env, row), b.eval(env, row)) {
                (Value::Int(x), Value::Int(y)) => Value::Int(x + y),
                (Value::Null, Value::Int(_) | Value::Null) | (Value::Int(_), Value::Null) => {
                    Value::Null
                }
                (x, y) => panic!("{self}: can't add {x} and {y}"),
            },
            Coalesce(a, b) => match a.eval(env, row) {
                Value::Null => b.eval(env, row),
                v => v,
            },
        }
    }

    /// Does the predicate hold? NULL (unknown) counts as false, like a
    /// SQL `WHERE`. Panics if the predicate isn't a boolean.
    pub fn holds(&self, env: &Tuple, row: &Tuple) -> bool {
        self.truth(env, row) == Some(true)
    }

    /// The truth value of a boolean expression: `None` for NULL. Panics on a
    /// value of another type.
    fn truth(&self, env: &Tuple, row: &Tuple) -> Option<bool> {
        match self.eval(env, row) {
            Value::Bool(b) => Some(b),
            Value::Null => None,
            v => panic!("{self} is {v}, not a boolean"),
        }
    }

    /// Compare `a` and `b` with `f`, as SQL does: NULL if either is NULL.
    /// Panics if their types differ, naming `self` in the message.
    fn sql_cmp(&self, a: Value, b: Value, f: impl Fn(&Value, &Value) -> bool) -> Value {
        if a == Value::Null || b == Value::Null {
            return Value::Null;
        }
        self.check_comparable(&a, &b);
        Value::Bool(f(&a, &b))
    }

    /// Panic unless `a` and `b` have the same type or one is NULL. `Value`
    /// orders values of different types too, but SQL can't compare them.
    fn check_comparable(&self, a: &Value, b: &Value) {
        let comparable = *a == Value::Null
            || *b == Value::Null
            || std::mem::discriminant(a) == std::mem::discriminant(b);
        assert!(comparable, "{self}: can't compare {a} with {b}");
    }
}

impl Expr {
    /// The expression as LaTeX, in the book's notation: attributes upright,
    /// as in `\mathrm{s.id} = \mathrm{e.sid}`.
    pub fn latex(&self) -> String {
        match self {
            Col(a) => latex_name(a),
            Lit(v) => latex_value(v),
            Eq(a, b) => format!("{} = {}", a.latex(), b.latex()),
            Ne(a, b) => format!("{} \\neq {}", a.latex(), b.latex()),
            Lt(a, b) => format!("{} < {}", a.latex(), b.latex()),
            Le(a, b) => format!("{} \\leq {}", a.latex(), b.latex()),
            Gt(a, b) => format!("{} > {}", a.latex(), b.latex()),
            Ge(a, b) => format!("{} \\geq {}", a.latex(), b.latex()),
            IsNotDistinct(a, b) => format!(
                "{} \\mathrel{{\\text{{IS NOT DISTINCT FROM}}}} {}",
                a.latex(),
                b.latex()
            ),
            And(a, b) => format!("({} \\land {})", a.latex(), b.latex()),
            Or(a, b) => format!("({} \\lor {})", a.latex(), b.latex()),
            Not(a) => format!("\\lnot {}", a.latex()),
            Add(a, b) => format!("{} + {}", a.latex(), b.latex()),
            Coalesce(a, b) => format!("\\mathrm{{coalesce}}({}, {})", a.latex(), b.latex()),
        }
    }
}

/// A name, such as an attribute or a table alias, as upright LaTeX text.
pub(crate) fn latex_name(name: &str) -> String {
    format!("\\mathrm{{{}}}", latex_escape(name))
}

/// A constant as LaTeX. Strings use the book's `\str` macro, which prints
/// straight quotes.
fn latex_value(v: &Value) -> String {
    match v {
        Value::Null => "\\mathrm{NULL}".to_string(),
        Value::Bool(b) => format!("\\mathrm{{{b}}}"),
        Value::Int(i) => i.to_string(),
        Value::Str(s) => format!("\\str{{{}}}", latex_escape(s)),
    }
}

/// Escape the characters that LaTeX treats specially in text.
fn latex_escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '_' | '#' | '%' | '&' | '$' | '{' | '}' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Col(a) => write!(f, "{a}"),
            Lit(v) => write!(f, "{v}"),
            Eq(a, b) => write!(f, "{a} = {b}"),
            Ne(a, b) => write!(f, "{a} <> {b}"),
            Lt(a, b) => write!(f, "{a} < {b}"),
            Le(a, b) => write!(f, "{a} <= {b}"),
            Gt(a, b) => write!(f, "{a} > {b}"),
            Ge(a, b) => write!(f, "{a} >= {b}"),
            IsNotDistinct(a, b) => write!(f, "{a} IS NOT DISTINCT FROM {b}"),
            And(a, b) => write!(f, "({a} AND {b})"),
            Or(a, b) => write!(f, "({a} OR {b})"),
            Not(a) => write!(f, "NOT {a}"),
            Add(a, b) => write!(f, "{a} + {b}"),
            Coalesce(a, b) => write!(f, "COALESCE({a}, {b})"),
        }
    }
}

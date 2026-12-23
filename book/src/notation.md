# Mathematical notation

Relational algebra is written in mathematical notation, most of it borrowed from set theory.
This chapter collects that notation in tables, with an example for every symbol.
If you prefer, you can skip it for now and come back whenever a formula in a later chapter proves hard to read.
The symbols of relational algebra itself, such as $\sigma$ and $\Pi$, aren't in this chapter.
Each one is introduced in the chapter about its operator.

After each table, a Rust snippet writes the table's examples as code, with the notation in the comments.
The snippets show that the math symbols stand for idioms you probably already know from writing Rust.
They also show why the algebra uses symbols in the first place.
In the algebra, the collection of elements of $S$ that are greater than 1 is written as $\{ x \mid x \in S, x > 1 \}$.
In Rust, the same idea becomes `s.into_iter().filter(|&x| x > 1).collect::<Vec<_>>()`.
A law about relations often combines several such pieces.
Written as code, the law would be hard to take in at a glance.
Written in symbols, it fits on one line.

## Definitions

A definition gives a name to an expression.
The new notation goes on the left of $\coloneqq$, and its meaning goes on the right.
A definition can introduce a function, but it can also introduce an operator written between its operands.
Later chapters define every relational operator this way.

The symbol $=$ states a fact about values that already have a meaning, such as $2 + 2 = 4$.
The symbol $\coloneqq$ gives the left side its meaning in the first place.

| Notation                          | Meaning                          | Example                                                                            |
|-----------------------------------|----------------------------------|------------------------------------------------------------------------------------|
| $f(x) \coloneqq \ldots$           | defines a function $f$           | $\mathrm{sq}(x) \coloneqq x \cdot x$, so $\mathrm{sq}(3) = 9$                      |
| $x \downarrow y \coloneqq \ldots$ | defines an operator $\downarrow$ | $x \downarrow y \coloneqq x$ if $x \leq y$, otherwise $y$, so $3 \downarrow 5 = 3$ |

```rust
// sq(x) := x · x
fn sq(x: i64) -> i64 { x * x }
assert_eq!(sq(3), 9);

// x ↓ y := x if x ≤ y, otherwise y.
// Rust has no custom infix operators, so ↓ becomes a function.
fn down(x: i64, y: i64) -> i64 { if x <= y { x } else { y } }
assert_eq!(down(3, 5), 3);              // 3 ↓ 5 = 3
```

## Conditions

A condition is a statement that is either true or false for given values, such as $x > 1$.
Mathematics calls it a *predicate*.
In Rust terms, it's a function that returns a `bool`.
In SQL, a comparison with NULL is neither true nor false.
A SQL condition is therefore closer to a function that returns an `Option<bool>`, with `None` for that third case.
"[Filters and NULL](selection.md#filters-and-null)" in chapter 5 comes back to conditions with NULL.

| Notation    | Meaning                           | Example                                                    |
|-------------|-----------------------------------|------------------------------------------------------------|
| $p(x)$      | condition $p$ holds for $x$       | $p(x) \coloneqq x > 1$, so $p(2)$ holds and $p(0)$ doesn't |
| $p \land q$ | $p$ and $q$ both hold             | $x > 1 \land x < 3$                                        |
| $p \lor q$  | at least one of $p$ and $q$ holds | $x < 1 \lor x > 3$                                         |
| $\lnot p$   | $p$ does not hold                 | $\lnot(x = 3)$                                             |

```rust
// p(x) := x > 1 and q(x) := x < 3
fn p(x: i64) -> bool { x > 1 }
fn q(x: i64) -> bool { x < 3 }

assert!(p(2));            // p(2) holds
assert!(!p(0));           // ¬p(0): p(0) doesn't hold

let x = 2;
assert!(p(x) && q(x));    // p(x) ∧ q(x), that is x > 1 ∧ x < 3
assert!(p(x) || q(x));    // p(x) ∨ q(x)
assert!(!(x == 3));       // ¬(x = 3)
```

## Collections

Set theory works with collections of elements.
A *set* contains each element at most once.
A *bag*, also called a multiset, can contain the same element several times, and the number of copies matters.
Neither has an order.
The notation below works for both kinds.
Each example says which kind it uses.

| Notation        | Meaning                                                                                          | Example                                         |
|-----------------|--------------------------------------------------------------------------------------------------|-------------------------------------------------|
| $\{a, b, c\}$   | the collection of the listed elements. A set holds each element once. A bag can repeat elements. | $\{1, 2, 3\}$ (a set), $\{1, 2, 2, 3\}$ (a bag) |
| $x \in S$       | $x$ is an element of $S$. In a bag, one copy is sufficient.                                      | $2 \in \{1, 2, 2, 3\}$                          |
| $A \cup B$      | union: elements in $A$, in $B$ or in both                                                        | $\{1, 2\} \cup \{2, 3\} = \{1, 2, 3\}$          |
| $A \cap B$      | intersection: elements in both $A$ and $B$                                                       | $\{1, 2\} \cap \{2, 3\} = \{2\}$                |
| $A \setminus B$ | difference: elements of $A$ that are not in $B$                                                  | $\{1, 2\} \setminus \{2, 3\} = \{1\}$           |
| $\emptyset$     | the empty collection                                                                             | $\{1, 2\} \setminus \{1, 2\} = \emptyset$       |
| $A \subseteq B$ | subset: $A$ is a subset of $B$ or equal to it. Every element of $A$ is also in $B$.              | $\{1\} \subseteq \{1, 2\}$                      |
| $m_S(x)$        | multiplicity: the number of copies of $x$ in $S$, or 0 if $x \notin S$                           | $m_{\{1, 2, 2, 3\}}(2) = 2$                     |

```rust
let set = BTreeSet::from([1, 2, 3]);   // {1, 2, 3}, a set
let bag = vec![1, 2, 2, 3];            // {1, 2, 2, 3}, a bag
assert!(bag.contains(&2));             // 2 ∈ {1, 2, 2, 3}

let a = BTreeSet::from([1, 2]);
let b = BTreeSet::from([2, 3]);
assert_eq!(&a | &b, set);                   // A ∪ B = {1, 2, 3}
assert_eq!(&a & &b, BTreeSet::from([2]));   // A ∩ B = {2}
assert_eq!(&a - &b, BTreeSet::from([1]));   // A ∖ B = {1}
assert!((&a - &a).is_empty());              // A ∖ A = ∅
assert!(BTreeSet::from([1]).is_subset(&a)); // {1} ⊆ A

let m = |s: &[i64], x: i64| s.iter().filter(|&&y| y == x).count();
assert_eq!(m(&bag, 2), 2);                  // m_S(2) = 2 for S = {1, 2, 2, 3}
assert_eq!(m(&bag, 5), 0);                  // m_S(5) = 0
```

In this book, $\cup$, $\cap$, $\setminus$ and $\subseteq$ are always set operations.

The multiplicity $m_S(x)$ is how later chapters compare bags.
Two bags are equal when every element has the same number of copies in both.
$\{1, 2, 2\}$ and $\{2, 1, 2\}$ are the same bag, because the order doesn't matter.
$\{1, 2, 2\}$ and $\{1, 2\}$ are different bags, because 2 has two copies in the first and one in the second.
In a set, every multiplicity is 0 or 1.

## Set-builder notation

The tables so far list the elements of a collection one by one.
Set-builder notation describes a collection by a rule instead.
It's the most important formula in this chapter: later chapters define most relational operators with it.
Those definitions follow the notation of Moerkotte's *Building Query Compilers* [[Moerkotte, §7.1.2](bibliography.md#ref-moerkotte)].
Moerkotte calls the notation a *bag constructor* when it builds a bag, and marks it with a subscript: $\{ x \mid x \in B \}_{b}$.
This book leaves the subscript out, because its definitions all build bags.

The notation has two parts, separated by a vertical bar.
The right of the bar says where values come from and which conditions they must meet.
A comma there means "and".
The left of the bar says what each element of the result looks like.
Read $\{ x \mid x \in S, x > 1 \}$ as "every $x$, for each $x$ in $S$, where $x > 1$".

The examples use the bag $S = \{1, 2, 2, 3\}$.
When the values come from a bag, every copy that meets the conditions contributes its own element.
That's why $2$ and $4$ appear twice in the results below.

| Notation                             | Meaning                                          | Example                                                                                 |
|--------------------------------------|--------------------------------------------------|-----------------------------------------------------------------------------------------|
| $\{ x \mid x \in S, p(x) \}$         | every $x$ from $S$ for which $p(x)$ holds        | $\{ x \mid x \in S, x > 1 \} = \{2, 2, 3\}$                                             |
| $\{ f(x) \mid x \in S \}$            | $f(x)$ for every $x$ from $S$                    | $\{ x \cdot x \mid x \in S \} = \{1, 4, 4, 9\}$                                         |
| $\{ (x, y) \mid x \in X, y \in Y \}$ | every pair of an $x$ from $X$ and a $y$ from $Y$ | $\{ (x, y) \mid x \in \{1, 2\}, y \in \{a, b\} \} = \{(1, a), (1, b), (2, a), (2, b)\}$ |

When the values come from a finite collection, set-builder notation corresponds to an iterator chain in Rust.
The right of the bar becomes `into_iter` and `filter`.
The left of the bar becomes `map`.
Two or more sources become nested loops, one level for each source.
With two sources, the result pairs every element of the first with every element of the second.
That collection of pairs is called the *Cartesian product* of the two sources.
The standard library has no adaptor for it, so the snippet builds the pairs with `flat_map`.
The `itertools` crate offers it as `cartesian_product`.
In relational algebra, the same operation is also called the *cross product*, the name the rest of the book uses.
SQL writes it as `CROSS JOIN`.

```rust
let s = [1, 2, 2, 3];        // S = {1, 2, 2, 3}

// { x | x ∈ S, x > 1 } = {2, 2, 3}
let big: Vec<i64> = s.into_iter().filter(|&x| x > 1).collect();
assert_eq!(big, vec![2, 2, 3]);

// { x · x | x ∈ S } = {1, 4, 4, 9}
let squares: Vec<i64> = s.into_iter().map(|x| x * x).collect();
assert_eq!(squares, vec![1, 4, 4, 9]);

// { (x, y) | x ∈ X, y ∈ Y }
let xs = [1, 2];       // X = {1, 2}
let ys = ['a', 'b'];   // Y = {a, b}
let pairs: Vec<(i64, char)> = xs.into_iter()
    .flat_map(|x| ys.map(|y| (x, y)))
    .collect();
assert_eq!(pairs, vec![(1, 'a'), (1, 'b'), (2, 'a'), (2, 'b')]);
```

The notation can also draw from an infinite set, such as $\mathbb{Z}$, the set of all integers.
$\{ x \mid x \in \mathbb{Z}, x \text{ is even} \}$ describes every even integer, a collection no iterator chain can collect.
In Rust, you would represent such a set by its condition instead: a function `|x| x % 2 == 0` that says whether a value belongs to it.
The definitions in this book always draw from tables, which are finite, so each of them has an iterator chain in Rust.

Database theory has a name for set-builder notation whose condition is a logical formula over tables, combining conditions with *and*, *or*, *not* and "there exists": the *relational calculus*.
Codd defined it in 1972, next to the relational algebra, and showed that the two can express the same queries [[Codd 1972, §3, §4](bibliography.md#ref-codd1972); [Abiteboul, Hull and Vianu 1995, Theorem 5.3.10](bibliography.md#ref-abiteboul1995)].
A calculus query describes its result by the conditions its tuples must meet, while an algebra expression describes it by the operations that produce it.
This book uses the calculus only to define each operator of the algebra, and works with the operators from then on.

## Reading nested formulas and trees

Later chapters nest expressions inside each other, the way $(a + b) \cdot c$ nests an addition inside a multiplication.
A nested formula is evaluated from the inside out.
The innermost parentheses are worked out first, and what they produce becomes the input of the expression around them.
Small letters or expressions written below a symbol, called *subscripts*, are parameters rather than inputs.
In $m_S(x)$, the subscript $S$ says which bag to count in.
The element to count, $x$, is the input.

Here's a nested set-builder expression, again with $S = \{1, 2, 2, 3\}$:

<div class="f">$\{ x \cdot x \mid x \in \{ y \mid y \in S, y > 1 \} \}$</div>

The inner expression keeps the elements of $S$ greater than 1, which gives $\{2, 2, 3\}$.
The outer expression squares each of those elements, which gives $\{4, 4, 9\}$.

Later chapters also draw expressions as trees.
In a tree, each operation is a label with its inputs below it, from left to right.
A line connects the operation to each of its inputs.
Every label in the book's trees has a short description, which appears when you point at the label.
It says what the label stands for, so you can check what a symbol means without looking it up.
Here's $(a + b) \cdot c$ drawn as a tree, where you can try it:

{{#include diagrams/notation-arithmetic.svg}}

A tree is evaluated from the bottom up.
Evaluation starts at the leaves, the labels without inputs of their own, which are $a$, $b$ and $c$ here.
Each operation then works on what its inputs produce, up to the label at the top, which produces the final result.
The tree and the formula say the same thing.
The addition is an input of the multiplication, so it's computed first, as the parentheses in the formula say.

With the notation in place, the next chapter turns to the values that relational algebra works with: relations.

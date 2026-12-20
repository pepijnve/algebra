# Mathematical notation

Relational algebra is written in mathematical notation, most of it borrowed from set theory.
If you aren't familiar with the symbols or haven't used them in a while, the tables in this chapter are a lot to take in at once.
You don't need to learn them by heart now.
Whenever a formula in a later chapter is hard to read, come back to this chapter.

Each symbol comes with an example.
After each table, a Rust snippet writes the same examples as code, with the notation in the comments.
The snippets show that the math symbols stand for idioms you probably already know from writing Rust.
They also show why the algebra uses symbols in the first place.
In the algebra, the collection of elements of $S$ that are greater than 1 is written as $\{ x \mid x \in S, x > 1 \}$.
In Rust, the same idea becomes `s.into_iter().filter(|&x| x > 1).collect::<Vec<_>>()`.
A rule about relations often combines several such pieces.
Written as code, the rule would be hard to take in at a glance.
Written in symbols, it fits on one line.
The symbols take some getting used to.
Give them a little time, and you'll read them as fluently as the Rust they stand for.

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
| $x \downarrow y \coloneqq \ldots$ | defines an operator $\downarrow$ | $x \downarrow y \coloneqq x$ if $x \leq y$, otherwise $y$. So $3 \downarrow 5 = 3$ |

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
| $A \cup B$      | union: elements in $A$ or in $B$                                                                 | $\{1, 2\} \cup \{2, 3\} = \{1, 2, 3\}$          |
| $A \cap B$      | intersection: elements in both $A$ and $B$                                                       | $\{1, 2\} \cap \{2, 3\} = \{2\}$                |
| $A \setminus B$ | difference: elements of $A$ that are not in $B$                                                  | $\{1, 2\} \setminus \{2, 3\} = \{1\}$           |
| $\emptyset$     | the empty collection                                                                             | $\{1, 2\} \setminus \{1, 2\} = \emptyset$       |
| $A \subseteq B$ | subset: $A$ is a subset of $B$ or equal to it. Every element of $A$ is also in $B$.              | $\{1\} \subseteq \{1, 2\}$                      |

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
```

In this book, $\cup$, $\cap$, $\setminus$ and $\subseteq$ are always set operations.

## Set-builder notation

The tables so far list the elements of a collection one by one.
Set-builder notation describes a collection by a rule instead.
It's the most important formula in this chapter: later chapters define most relational operators with it.
Those definitions follow the notation of Moerkotte's *Building Query Compilers* [[Moerkotte](bibliography.md#ref-moerkotte)].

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

In Rust, set-builder notation corresponds to an iterator chain.
The right of the bar becomes `iter` and `filter`.
The left of the bar becomes `map`.
Two sources become a nested loop.
The standard library has no cross product, so the snippet builds the pairs with `flat_map`.
The `itertools` crate offers the same thing as `cartesian_product`.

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

## Next: relations

With the notation in place, the next chapter turns to the values that relational algebra works with: relations.

# Integers and iterators

The ideas that make relational algebra useful also appear in two settings you probably already know well: integer arithmetic and Rust's iterators.
Integer arithmetic has laws that hold for every value.
You can chain those laws into long rewrites.
Some of them hold only under a condition.
Relational algebra has laws of the same kinds.
This chapter goes over these ideas with integers first, where you can check each law with a few numbers in your head.
It then finds the same ideas in Rust's iterator adaptors.
The next chapters use them for database queries, whose values are whole tables.

## Values and operations

An algebra starts with two things.
The first is a set of values to work with.
Here that set is the integers: …, −2, −1, 0, 1, 2, ….
The second is a set of operations that take values from that set and produce a value in the same set.
For the integers, those are addition ($a + b$), multiplication ($a \cdot b$) and negation ($-a$).
Subtraction is shorthand: $a - b$ means $a + (-b)$.

Adding or multiplying two integers always gives another integer.
Mathematicians say these operations are *closed* over the integers.
Closure is what lets you nest operations freely: because $a + b$ is an integer, it can be the input of another operation, as in $(a + b) \cdot c$.
Any combination of integers, variables and these operations is again an integer expression, however deeply nested.

Not every familiar operation is closed.
Dividing one integer by another doesn't always give an integer (7 / 2), and dividing by zero gives nothing at all.
The algebra in this chapter leaves division out.

## Laws that relate the operations

The basic laws of integer arithmetic are probably familiar.
Each of them says that two expressions are equal for every possible value of $a$, $b$ and $c$.
Here they are with their names, because the names come back later.

<div class="rules">
<div class="rule">
<h3>Commutativity</h3>
<div class="f">$a + b = b + a$</div>
<div class="f">$a \cdot b = b \cdot a$</div>
<p>Swapping the two operands of $+$ or $\cdot$ gives the same result.</p>
</div>
<div class="rule">
<h3>Associativity</h3>
<div class="f">$(a + b) + c = a + (b + c)$</div>
<div class="f">$(a \cdot b) \cdot c = a \cdot (b \cdot c)$</div>
<p>In a sum or product of three values, combining the first two first gives the same result as combining the last two first.</p>
</div>
<div class="rule">
<h3>Distributivity</h3>
<div class="f">$a \cdot (b + c) = a\cdot b + a\cdot c$</div>
<p>Multiplying a sum gives the same result as multiplying each term and adding the products.</p>
</div>
<div class="rule">
<h3>Neutral elements</h3>
<div class="f">$a + 0 = a$</div>
<div class="f">$a \cdot 1 = a$</div>
<p>Adding 0 or multiplying by 1 gives back the value you started with.</p>
</div>
<div class="rule">
<h3>Inverse element</h3>
<div class="f">$a + (-a) = 0$</div>
<p>Adding a value and its negation gives 0.</p>
</div>
<div class="rule">
<h3>Absorbing element</h3>
<div class="f">$a \cdot 0 = 0$</div>
<p>Multiplying by 0 gives 0, whatever the other factor is.</p>
</div>
</div>

## Chaining laws

Because each law holds for every value, you can apply it to symbols without knowing the numbers they stand for.
Applying one law after another rewrites an expression step by step.
Here's an expression simplified one step at a time:

<div class="ladders one">
<div class="ladder">
<ol>
<li><span class="ex">$(a + b)\cdot c - b\cdot c$</span><span class="why">start</span></li>
<li><span class="ex">$(a\cdot c + b\cdot c) - b\cdot c$</span><span class="why">distributivity</span></li>
<li><span class="ex">$(a\cdot c + b\cdot c) + (-(b\cdot c))$</span><span class="why">definition of subtraction</span></li>
<li><span class="ex">$a\cdot c + (b\cdot c + (-(b\cdot c)))$</span><span class="why">associativity</span></li>
<li><span class="ex">$a\cdot c + 0$</span><span class="why">inverse element</span></li>
<li><span class="ex">$a\cdot c$</span><span class="why">neutral element</span></li>
</ol>
</div>
<div class="ladder-note">
<p>At each step you look at one small part of the expression and ask whether one law applies there.
You don't check the whole expression again.</p>
<p>Every step keeps the expression equal to the one before, so the first line equals the last.
A chain of any length is correct when each of its steps is.</p>
<p>The handful of laws in the cards above applies to expressions of any size.</p>
</div>
</div>

## Laws with a condition

Not every law holds for every value.
In an equation, you can cancel a factor that appears on both sides, but only if that factor isn't 0.
The law uses the arrow $\Rightarrow$, which reads "implies": whenever the equation on its left holds, the equation on its right holds too.

<div class="law"><span class="lf">$x \cdot a = x \cdot b \Rightarrow a = b$</span><span class="cond">if $x \neq 0$</span></div>

The law holds because multiplying by a non-zero $x$ keeps different integers apart.
For a positive $x$, a larger $a$ gives a larger $x \cdot a$.
A negative $x$ reverses the order, but still gives different integers different products.
Multiplying by 0 gives 0 for every integer, by the absorbing element.
That makes 0 the one value of $x$ for which different $a$ and $b$ give the same product.

Ignore the $x \neq 0$ condition and you can "prove" nonsense in two steps:

<div class="ladders one">
<div class="ladder">
<ol class="impl">
<li><span class="ex">$0 \cdot 2 = 0 \cdot 3$</span><span class="why">true: both sides are 0 (absorbing element)</span></li>
<li class="bad"><span class="ex">$2 = 3$</span><span class="why">cancel the common factor 0, which the condition forbids</span></li>
</ol>
</div>
<div class="ladder-note">
<p>In this example the mistake is easy to spot.
In a longer derivation, the zero is often hidden inside a larger expression, such as $a - b$ where $a$ and $b$ turn out to be equal.
Every step then still looks like an ordinary application of a law.</p>
<p>A law with a condition may only be applied after the condition has been checked.
Many of the laws in the rest of the book come with a condition as well.
Checking the condition can be harder than applying the law.</p>
</div>
</div>

## An algebra of iterators

Rust's iterator adaptors form an algebra of the same shape.
Its values are iterators, such as an iterator over `i32` elements.
The operations are adaptors such as `filter` and `map`, which take an iterator and return a new one.
Because `filter` returns an iterator again, its result can be the input of another adaptor, the way $a + b$ can be the input of a multiplication.
Adaptors are *closed* over iterators, in the same sense as addition is closed over the integers.
That's what lets you chain them, as in `.filter(..).filter(..)`.

Unlike the integer operations, `filter` also takes an argument that isn't a value of the algebra: the Rust closure that decides which elements to keep.
A law about `filter` therefore has to hold for every closure as well as for every iterator.
Two filters in a row keep the same elements as one filter on both conditions:

```rust
let xs = [4, 1, 3, 2];
let two_filters: Vec<i32> = xs.into_iter()
    .filter(|&x| x > 1)
    .filter(|&x| x < 4)
    .collect();
let one_filter: Vec<i32> = xs.into_iter()
    .filter(|&x| x > 1 && x < 4)
    .collect();
assert_eq!(two_filters, one_filter); // [3, 2]
```

Both versions keep an element when both conditions hold for it, and neither changes the order of the elements.
The law holds for every iterator and every pair of conditions, the way $a + b = b + a$ holds for every pair of integers.
You can apply it without knowing the elements.

Swapping the two filters is a law with a condition, like cancelling a factor.
A plausible reason to swap them is to put the filter that drops more elements first, so the other closure runs less often.
The same elements come out, because each element still has to pass both conditions.
The closures run on different elements, though, so the swap is only correct when they have no side effects.
Here the first closure counts its calls:

```rust
let mut calls = 0;
let before: Vec<i32> = xs.into_iter()
    .filter(|&x| { calls += 1; x > 1 })
    .filter(|&x| x < 4)
    .collect();
assert_eq!((before, calls), (vec![3, 2], 4));

let mut calls = 0;
let after: Vec<i32> = xs.into_iter()
    .filter(|&x| x < 4)
    .filter(|&x| { calls += 1; x > 1 })
    .collect();
assert_eq!((after, calls), (vec![3, 2], 3));
```

Both versions return 3 and 2.
The counting closure runs four times before the swap and three times after it, because the element 4 no longer reaches it.
Like a zero hidden in $a - b$, a side effect can hide in a closure defined elsewhere, and the swap then looks like an ordinary application of the law.

Laws like these cover a chain of adaptors over one collection.
Adaptors such as `zip` and `flat_map` combine two iterators, but code that matches the elements of one collection against another is often written with nested loops or a hash map.
[Chapter 11](more-joins.md) compares two such versions, once the book has the operators to describe what each one computes.

## Laws as rewrite rules

The rest of the book turns from integers and iterators to queries.
Relational algebra gives queries what this chapter's two algebras give integers and iterators: values, operations on them and laws that say when two expressions are equal.
Some of those laws need a condition.
A query optimizer uses the laws in one direction, as *rewrite rules*.
Each rule replaces an expression with an equivalent one that the optimizer expects to be cheaper to run, once the law's condition has been checked.

Neumann's unnesting technique, which the introduction presented, is built from laws of this kind, applied as rewrite rules.
Many of them come with a condition.

The next chapter introduces the mathematical notation that the rest of the book uses.
The chapter after it starts on relational algebra itself, with its smallest piece: a single table.

# Integer algebra

The ideas that make relational algebra useful are much easier to see in a setting you probably already know well: integer arithmetic.
It has laws that hold for every value, laws that combine into long rewrites, and laws that only hold under a condition.
Relational algebra has all three as well.
Before we dive into relational algebra, we'll start with a quick review of the algebra of integers.
The next chapters apply the same ideas to database queries.

## Values and operations

An algebra starts with two things.
The first is a set of values to work with, called its *domain*.
Here the domain is the integers: …, −2, −1, 0, 1, 2, ….
The second is a set of operations that take values from the domain and produce a value in the same domain.
For the integers, those are addition ($a + b$), multiplication ($a \cdot b$) and negation ($-a$).
Subtraction is shorthand: $a - b$ means $a + (-b)$.

Adding or multiplying two integers always gives another integer.
Mathematicians say these operations are *closed* over the integers.
Closure is what lets you nest operations freely: because $a + b$ is an integer, it can be the input of another operation, as in $(a + b) \cdot c$.
Any combination of integers, variables and these operations is again an integer expression, however deeply nested.

Not every familiar operation is closed.
Dividing one integer by another doesn't always give an integer (7 / 2), and dividing by zero gives nothing at all.
Division comes back later in this chapter, as an example of a law that needs a condition.

## Laws that relate the operations

The basic laws of integer arithmetic are probably familiar.
Here they are with their names, because the names come back later.

<div class="rules">
<div class="rule">
<h3>Commutativity</h3>
<div class="f">$a + b = b + a$</div>
<div class="f">$a \cdot b = b \cdot a$</div>
<p>Operand order doesn't matter.</p>
</div>
<div class="rule">
<h3>Associativity</h3>
<div class="f">$(a + b) + c = a + (b + c)$</div>
<p>Grouping doesn't matter.</p>
</div>
<div class="rule">
<h3>Distributivity</h3>
<div class="f">$a \cdot (b + c) = a\cdot b + a\cdot c$</div>
<p>Multiplication spreads over addition.</p>
</div>
<div class="rule">
<h3>Neutral elements</h3>
<div class="f">$a + 0 = a$</div>
<div class="f">$a \cdot 1 = a$</div>
<p>Adding 0 or multiplying by 1 changes nothing.</p>
</div>
<div class="rule">
<h3>Inverse element</h3>
<div class="f">$a + (-a) = 0$</div>
<p>Every value has an opposite that cancels it.</p>
</div>
<div class="rule">
<h3>Absorbing element</h3>
<div class="f">$a \cdot 0 = 0$</div>
<p>Multiplying by 0 wipes out everything else.</p>
</div>
</div>

What's worth noticing is *what kind of statement* these are.
Each one says that two expressions are equal for every possible value of $a$, $b$ and $c$.
That means you can apply them without knowing the values: they work on symbols, not just on specific numbers.

## Small laws compose

Because each law holds for every value, you can chain the laws to rewrite an expression one step at a time.
Here's an expression simplified with one law per step:

<!-- REVIEW: Style: "one step at a time" here, and "one small checked step at a time" and "one piece at a time" at the end of this chapter, are the formulaic phrasing STYLE.md asks to avoid. -->

<div class="ladders one">
<div class="ladder">
<ol>
<li><span class="ex">$(a + b)\cdot c - b\cdot c$</span><span class="why">start</span></li>
<li><span class="ex">$(a\cdot c + b\cdot c) - b\cdot c$</span><span class="why">distributivity</span></li>
<li><span class="ex">$a\cdot c + (b\cdot c - b\cdot c)$</span><span class="why">associativity</span></li>
<li><span class="ex">$a\cdot c + 0$</span><span class="why">inverse element</span></li>
<li><span class="ex">$a\cdot c$</span><span class="why">neutral element</span></li>
</ol>
</div>
<div class="ladder-note">
<p>At each step you only look at one small part of the expression, and you only ask whether one law applies there.
You never re-check the whole thing.</p>
<p>Because every step keeps the expression equal to the one before, the first line equals the last.
Correctness <em>composes</em>: if each step is correct, the whole chain is correct, however long it gets.</p>
<p>A short list of laws covers expressions of any size, and you can check each step on its own.</p>
</div>
</div>

## Some laws come with conditions

Not every law holds everywhere.
Dividing a number by itself gives 1, but only if the number isn't 0:

<div class="law"><span class="lf">$x / x = 1$</span><span class="cond">if $x \neq 0$</span></div>

The same condition shows up when you cancel a common factor on both sides of an equation.
Cancelling $x$ is dividing both sides by $x$, so it's only allowed when $x$ isn't 0:

<div class="law"><span class="lf">$x \cdot a = x \cdot b \Rightarrow a = b$</span><span class="cond">if $x \neq 0$</span></div>

The arrow $\Rightarrow$ reads "implies": whenever the left side holds, the right side holds too.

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
In a longer derivation, the zero is usually hidden inside a larger expression, such as $a - b$ where $a$ and $b$ turn out to be equal, and every step still looks like an ordinary application of a law.</p>
<p>Conditions matter just as much as the laws themselves, and a rewrite system is only as good as its ability to check them.
Most of the interesting laws in the rest of the book come with a condition, and much of the machinery exists to check those conditions.</p>
</div>
</div>

## Laws in Rust code

As programmers, we usually decide whether two computations are equivalent by reading code.
Rust's iterators already come with laws of the same kind as the integer laws.
Two filters in a row keep the same elements as one filter on both conditions:

```rust
let xs = vec![4, 1, 3, 2];
let two_filters: Vec<i32> = xs.iter().copied()
    .filter(|&x| x > 1)
    .filter(|&x| x < 4)
    .collect();
let one_filter: Vec<i32> = xs.iter().copied()
    .filter(|&x| x > 1 && x < 4)
    .collect();
assert_eq!(two_filters, one_filter); // [3, 2]
```

The law holds for every iterator and every pair of conditions, so you can apply it without knowing the elements.
Swapping the two filters is a law with a condition.
The same elements come out, but the closures are called in a different order, so the swap is only safe when they have no side effects.

Laws like these cover a chain of adaptors over one collection.
Code that combines two collections is usually written with nested loops or a hash map instead, and no short list of laws covers those.
Here are two ways to find the students who took at least one exam, assuming rows are plain Rust structs:

```rust
// Version 1: nested loops, stop at the first match
let mut out = vec![];
for s in &students {
    for e in &exams {
        if e.sid == s.id { out.push(s.clone()); break; }
    }
}

// Version 2: index the students by id, then walk the exams
let by_id: HashMap<_, _> = students.iter().map(|s| (s.id, s)).collect();
let out: Vec<_> = exams.iter()
    .filter_map(|e| by_id.get(&e.sid))
    .map(|s| (*s).clone())
    .collect();
```

Do they compute the same thing?
Version 2 is a plausible optimization.
Version 1 compares every student with every exam, while version 2 builds the map once and then does one lookup per exam, so its work grows with the sum of the two table sizes instead of their product.
But the two versions aren't equivalent.
A student with three exams appears once in version 1, because the `break` leaves the inner loop at the first matching exam.
Version 2 has no such stop: it emits the student once for every exam that matches, so three times.
The order differs too.
Version 1's outer loop runs over the students, so the output follows student order.
Version 2's loop runs over the exams, so the output follows exam order.
Finally, if two students share an id, `collect` into a `HashMap` keeps only the last one inserted for that key.
Version 1 can return both students, while version 2 loses one of them.
To find these differences you have to trace control flow, iteration order and the map's overwrite behaviour by hand.
There's no small law to apply here.
Each rewrite of loops like these needs its own argument about state and control flow, and that argument doesn't carry over to the next rewrite.
Relational algebra extends laws like the iterator law above to computations that combine collections.
Chapter 11 comes back to these two versions and names what each one computes.

<!-- REVIEW: Forward reference: chapter 11 doesn't return to these loops yet. Step 3 of the refocus plan adds it (version 1 is a semi join, version 2 an inner join). -->

## Next: the same ideas for queries

Relational algebra gives queries what integer algebra gives numbers: a few kinds of values, a few operations on them, and a list of laws that say when two expressions are equal.
Some laws hold everywhere and some need a condition.
A query optimizer uses these laws in one direction, as *rewrite rules*.
Each rule replaces an expression with an equivalent one that is cheaper to run, after checking the law's condition.

Thomas Neumann's work on unnesting correlated subqueries, where this book ends up, is a handful of extra laws of exactly this kind, used as rewrite rules.
To get there, we build the algebra up one piece at a time.

Before we dive in, there's some mathematical notation to get out of the way.
The next chapter introduces the symbols that the rest of the book uses.
It packs a lot into a few pages.
Don't worry if not everything sticks on a first read.
The chapter after it starts on relational algebra itself, with the smallest piece: a single table.

# Style guide: Relational algebra for Rust developers

These rules come from reviews of the book. Apply them to every chapter.

## Audience and tone

- The readers are senior Rust developers who work on DataFusion. They know Rust and SQL well and may know query plans. Assume they know no relational algebra, no set-builder notation and no proofs by counting. They are practitioners, not academics.
- The book is a textbook: readers learn the algebra from it, front to back, with only what the earlier pages taught.
- Teaching shows in order and pacing, not in more words. Don't explain Rust or SQL basics. Don't add learning goals, chapter summaries, recap paragraphs or exercises. Don't announce that an idea is new or hard.
- Show empathy. Relational algebra is abstract and has a steep learning curve. Acknowledge that without talking down to the reader. Never call something "obvious", "simple" or "just".
- Don't be pedantic. A review instruction such as "practitioners find this arcane" describes the reader's situation. It should not appear literally in the text.
- Don't assume what the reader knows. "You probably already know X" is fine. "You already know X" and "the SQL you know" are not.
- Keep it short where the reader is on familiar ground. A statement about prior knowledge names the basics, such as reading SQL queries with joins, aggregation and subqueries. It does not list every hard case.
- Address the reader as "you", and write "we" for the authors guiding the reader: "We'll come back to this rewrite in chapter 11." Don't write "let's": it's more conversational than the rest of the book. Say what the text does next instead: "Before we turn to such arguments, the next section shows a rewrite that ..."

## The order of the chapters

The chapters follow one overarching idea: SQL is good for asking a question, and the algebra makes it easier to describe a query precisely and change a query without breaking it.

| Part         | Chapters         | Role                                                                                                     |
|--------------|------------------|----------------------------------------------------------------------------------------------------------|
| Setup        | About page, 1    | The claim, with two questions left open: the `IN`/`DISTINCT` rewrite and the `count(*)` query.           |
| Method       | 2, 3             | Laws with conditions, on integers and iterators. Then the notation, which the reader may skip.           |
| First payoff | 4 to 6           | By the end of projection, laws simplify a nested query and one tempting step fails.                      |
| Building up  | 7 to 11          | More operators, so more queries can be changed safely. Chapter 11 resolves the `IN`/`DISTINCT` rewrite.  |
| Hard test    | 12 to 15         | Correlated subqueries. Chapter 14 resolves the `count(*)` query.                                         |
| Epilogue     | 16               | Top-down unnesting: two correct rewrites can differ in cost.                                             |
| Resolution   | 17               | DataFusion, and the claim repeated.                                                                      |

- The opening of each chapter shows why the reader needs it now, with a concrete case: a query the earlier operators can't express, or a rewrite their laws can't justify. The case does the work: don't announce it with a label or a sentence such as "This chapter matters because". The order is about motivation, not storytelling. It's a technical text.
- Each page has one job. When two pages make the same point, keep it on the page whose job it is, and let the other page refer to it.

## Order and references

- Readers go front to back. Never use a term, symbol, helper, table or technique before it has been introduced. That includes math techniques. If a derivation needs a rule (multiplying both sides, factoring, cancelling), that rule must have been shown first, or the example must be replaced by one that doesn't need it.
- Choose for each idea whether to build up to it or to preview it first. Ask which question the reader would have at that point. If it's "why are we doing this?", because the steps are abstract or long, preview the idea first. If it's "what does that mean?" or "why should I believe that?", build up first. Build up first for a puzzle, too, because stating the answer early takes away the moment the reader finds it. A preview must meet three conditions. It uses only what the reader already knows, and can be rough but must not depend on the build-up. The text marks it as a preview. When the build-up reaches it, the text says so and shows what the reader can now see that they couldn't before. A preview that the build-up only repeats is repetition. A solution that comes before its problem without meeting these conditions is not a preview: move it.
- Introduce one new idea at a time. An idea can be a term, a symbol, a piece of notation, a semantic rule such as three-valued logic, a SQL construct such as `EXCEPT ALL`, or a parameter such as `env`. Give each its own sentence or two: what it means and, where it helps, a small example, before the text relies on it. A paragraph that introduces several new ideas needs splitting or a slower build-up.
- When a page uses an idea from an earlier chapter, recall it in a clause: "$\Pi^{\mathrm{set}}_{A}$, the projection that removes duplicates (chapter 6)".
- A mention of another chapter links to its page: `[chapter 6](projection.md)`. When a sentence uses a term that a section of another chapter explains, link the term itself, such as `a [condition](notation.md#conditions)`: the reader can follow the link, so the sentence doesn't say where the section is. When a sentence refers to a section as a place, such as an example in it, name the section in quotes, link the name, and give the chapter after it: `"[Reading nested formulas and trees](notation.md#reading-nested-formulas-and-trees)" in chapter 3`. Inside an HTML block, where Markdown isn't parsed, write `<a href="projection.html">chapter 6</a>`.
- Add one new difficulty at a time. When an example is harder than the previous one in two ways, put an example between them that is harder in only one. The introduction goes from an `IN` subquery to a correlated `EXISTS`, and only then to a correlated `count(*)`.
- When the text leaves a puzzle open, say openly that it stays unanswered for now, then name the chapter that returns to it. Don't hint at the answer. Use this technique only sparingly.
- Introduce context before details. Before showing code, say what the code is, for example a toy library written for this book. Then say why Rust. Only then say that the code favours readability over speed.
- Don't look ahead too early. Mention query engines, SQL or databases only once the text has reached them. In an integers chapter, stay with integers. When comparing two code snippets, compare the snippets, not SQL.
- Avoid indirect references. Don't start a paragraph with "That's", "This" or "It" when they point to a heading or an earlier paragraph. Name the thing instead. Inside a paragraph, a reference to the previous sentence is fine.
- Avoid "the code" or "the library" before it has been introduced. Use "code" in general, or name the thing.
- When the text sets a case aside, such as errors, volatile functions or the environment of `eval`, say so where it does, and say where the book returns to it. Then return to it there.
- Keep DataFusion detail in the DataFusion chapter and in asides marked as such. An early example doesn't stop to say how DataFusion handles it, because the reader hasn't seen plans yet.

## Explanations

- Give the reason for every claim. Don't let the reader jump to the conclusion. For example, "appears once in version 1, because the `break` leaves the inner loop at the first match". Skip the obvious, but never skip the step that makes a claim true.
- Before showing a rewrite, a law or a construction, say what it's for and what it gains: "eliminates the subquery by turning it into a join", so that "the optimizer can then choose a join algorithm".
- Don't claim more than you can support. Check that a claim is true and complete before polishing its wording. Words such as "common", "routine", "best", "exactly" and "only" are claims too: give the evidence, or use a weaker word.
- State the scope of a claim in the sentence that makes it. A test shows that a rewrite is correct or incorrect "for that data". "Rust code can't look inside a closure without resorting to macros" is true, and "code can't look inside a closure" isn't.
- When comparing the algebra with SQL or Rust code, first say what the alternative does well, then what stays hard and why. Name the mechanism, such as a closure that can't be inspected. A Rust developer will spot an unfair comparison, for example one that forgets that `zip` combines two iterators.
- Repeat a definition in a sentence where an argument depends on it, even if an earlier chapter gave it. The relations chapter does so for multiplicity.
- Examples must show what they claim. If the text says two versions differ, they must actually differ, and the text says how and why.
- Prefer the simplest example that makes the point. A two-step example the reader can verify beats a clever one that needs extra techniques.
- Introduce structure before rules. For an algebra, first say what the values are (the domain) and which operations exist and stay inside the domain (closure). Then give the rules that relate the operations. Chapter 4 mirrors this for relations.
- A rule with a condition states the condition next to the rule, and the text shows what goes wrong when the condition is ignored.
- Next to each law with a condition, show a tempting incorrect rewrite: one that a careful engineer could plausibly make. It looks like an ordinary application of a law and is incorrect only in a detail, such as a duplicate, a NULL or an empty group. A rewrite that is obviously incorrect teaches nothing. Before showing that it fails, call it plausible and say in one sentence what it would gain, such as fewer comparisons or a smaller input to a join; don't call it routine or obvious. Run both sides on the example tables, and name the row that is missing, extra or changed, and why. The incorrect rewrite is a test too: it asserts that the two sides differ.
- When an example's result matters to the argument, say how many rows it has and which named rows they are: "Five rows: Ann has three exams and Bob has two." When two results differ, name the row that differs.
- A row count is a summary, not evidence. A result can have the correct number of rows and still be incorrect. When the text claims two results are equal, it shows the rows or says that a test compares them. Tests compare full bags, never only their sizes.
- Justify laws by counting copies. Write $m_T(t)$ for the number of copies of $t$ in $T$, as the notation chapter introduces it, and show that both sides give every tuple the same count. Two expressions are equivalent when every tuple has the same count in both, for every input. A proof by counting is checked by a test that compares the full bags.
- To explain why a law or a step holds, first follow one named row through both sides, then state the general reason. Follow only the row that shows the point, in a sentence or two. Don't walk every row through every step.
- Every row and column in the example tables has a job that the text names. To show a case the tables don't cover, add a row in that example only, and say which row and why.
- Use the same `students` and `exams` tables throughout the book. Don't switch to a new dataset for a chapter: extend the existing tables locally instead, as the previous rule describes.
- To show how a change affects a result, show a sequence of tested variants in which each differs from the previous in a single line, and say what that line changes.
- Use precise but plain words: "on specific numbers", not "on numbers".
- A *law* is an equation or equivalence that holds for every value, possibly under a condition, and works in both directions: the integer laws, the iterator law, every $\equiv$. A *rewrite rule* is a law applied in one direction by an optimizer or by `cod`, such as DataFusion's optimizer rules and the push-down rules. Don't call a law a rule. "Rule" in its everyday sense (set-builder notation "describes a collection by a rule") is fine.
- Say *attribute* when the text talks about the algebra: expressions, $A(T)$, definitions, laws and `cod`. Say *column* when it talks about SQL, about the columns of a stored table, or about concrete data in an example. An attribute can be qualified, like `e.sid`, or not, like `passed`. When the text needs the part after the qualifier, it says "the name after the qualifier", not "column name". Say *table* only for a stored table, the data a query reads, and for SQL's tables; say *relation* for a value the algebra computes with, the contents of a stored table or the result of an operator; say *expression* for what describes a relation, such as $T$. In prose, say *row* for a tuple of any relation, also in definitions and laws. Say *tuple* only for a variable in a formula ("a tuple $t$"), for an operation on a single tuple ($t.A$, $[a: v]$, $\circ$), for the formal notion itself, and for `cod`'s `Tuple`. `cod` follows the same split: `Scan` is a base table, and `Relation`, `Tuple` and `Attr` are the algebra's names. `relations.md` states this convention for the reader in "Tables and relations".
- Judge a rewrite or a result with "correct" and "incorrect", not "right" and "wrong". A rewrite is correct when it returns the same rows whatever data the tables hold. A rewrite that only holds on the example tables "returns the correct answer on the example data, but is incorrect in general". Everyday phrases that don't judge a specific rewrite, such as "where rewrites go wrong", can stay.

## Presentation

- Each operator chapter shows the operator at work before it defines it formally. The order is: a lede that poses the concrete case the operator is for, such as a query the earlier operators can't express, and says in plain words what the operator does; an h2 that names the example query, such as "Exams with a grade below 3" (or a motivating heading such as "Why rename") with the SQL / algebra / Rust three-way example on the example tables and its output, with the rows named; an h2 "Definition" that states the attributes in a sentence of prose and defines the rows in a law box without a name (see "Markdown and blocks" below) in set-builder notation with `:=`, followed by an explanatory paragraph that links the formula back to the example; an h2 "In Rust" with the struct (fields commented with their symbols) and the `Relation` impl; then laws. Follow the notation of Moerkotte's *Building Query Compilers* (§7.1.2 for bags and the bag constructor, §7.3 for the operators) rather than inventing new notation; cite it as `[[Moerkotte](bibliography.md#ref-moerkotte)]`.
- The notation chapter comes before the relational chapters. It says at the start that the reader may skip it and come back when a formula is hard to read. A later chapter that uses a symbol for the first time links to the section of the notation chapter that explains it. The relational algebra's own notation, such as the operator symbols, $t.A$, $\circ$ and $[a: v]$, is introduced in the first chapter that needs it.
- Every Rust snippet in the book is a test in `cod/tests/book.rs`. Change both together.
- Draw an expression as a tree diagram generated by the `diagram` crate, not as a tree printed in plain text, such as the output of `explain` or `explain_short`. That includes expressions that aren't relational, such as the arithmetic example in the notation chapter. The notation chapter shows how to read a tree. Each label's description, shown when the reader points at it, says what the node does.
- Explain every helper the first time it appears (`exams()`, `run`, `col`, `lit`, `assert_equivalent`, `explain`, and so on).
- Write in full sentences. Avoid fragments, arrow chains and em-dashes in prose.
- Don't split running argument into one- or two-sentence paragraphs under short headings. Keep a claim and its reasons in the same paragraph. Short steps suit a step-by-step derivation, not an argument.
- Give each paragraph one idea, and keep the density even across a page. A paragraph that is much denser than its neighbours needs splitting or a gentler build-up. Splitting alone isn't enough: each paragraph has to lead to the next.
- Every sentence adds something. Cut a sentence that restates the previous one in other words, a pointer to a chapter the text has just referred to, and a definition that explains a term with itself.
- Say which kind of evidence supports a claim: it follows from the definitions, a test checks it on the example tables, it was recorded by running DataFusion at a named revision, or it was read from source code. Never present a test as a proof, or one recorded plan as a rule. Hedge claims that were inferred rather than checked.
- Avoid formulaic, generic phrasing: slogans, labels in front of a claim ("In short:", "The model in one sentence:"), compressed contrasts ("written to be read, not to be fast"), lists of three, "one X at a time", "From A to B". Say concretely what the text does, the way a person would describe their own book.
- A section may open one paragraph with its main claim in bold, if the next sentences give the reason. Use this rarely, at most once per section and not in every section. A bold sentence that would make sense in any book, or that has no reason after it, is a slogan: rewrite it as a plain claim.
- Prefer short sentences. Avoid composite sentences that join two ideas with ", and".
- Say what a thing is before characterising it. For example, say that the algebra writes queries as terse formulas with unusual symbols before saying the notation is hard to read.
- Relational algebra is the theory behind relational queries in general, not only query optimizers. SQL is one encoding of it.
- Don't start sentences with "So" or other loose connectives. Restate the subject instead.
- Chapter titles name the topic. They do not state the chapter's conclusion, and they do not use terms the chapter has yet to introduce.
- Section headings name the topic too, with the concrete nouns the section uses: "Prerequisites", "Rewriting an IN subquery as a join". A heading doesn't summarise or argue its section ("Why SQL makes changes hard", "A step that fails"), and doesn't point elsewhere ("Where this leads", "What the algebra changes"). The first sentence under a heading doesn't refer back to the previous section with "these" or "those": it names the thing.
- Where it suits the narrative, a chapter may end with a case its tools can't handle yet, which the next chapter takes up.
- Cite sources. Any claim drawn from the historic record, a paper or another existing work gets an inline citation that links to its entry in the bibliography: `[[Codd 1970](bibliography.md#ref-codd1970)]`, with the entry in `book/src/bibliography.md` under `<a id="ref-codd1970"></a>`. Cite a paper at the lemma, section or page the claim comes from: `[[Neumann 2025, §2.3](bibliography.md#ref-neumann2025)]`. When the book's term or symbol differs from the paper's, give the paper's as well. Name a work concretely ("Neumann and Kemper's 2015 paper"), never just "the paper". Quote sources exactly, and prefer primary sources. If a claim can't be traced to a source, leave it out or hedge it. Agents propose a new citation together with the passage it rests on, and add it only after the author has confirmed it.

## Math mode for algebra
- Every piece of algebra in running prose goes in math mode (`$…$`, rendered by KaTeX): variables (T, L, R, D, l, p, x), operator symbols (σ, Π, χ, ⋈, Γ, ⟕), and expressions such as A(T), F(t), Γ<sub>∅</sub>, a + b. Never write the same thing in plain text in one sentence and math mode in the next.
- Write operators with the algebra's symbols, not ad hoc names such as `Apply`, `Filter` or `CountBy`. The book argues that the notation itself is the tool, so it keeps the notation and explains it.
- Code identifiers stay in backticks. Headings and chapter titles in `SUMMARY.md` write symbols as plain Unicode, such as "Selection (σ)".
- Definitions use `:=` (thing being defined := definition), written `\coloneqq`. Laws use ≡ (`\equiv`), plain facts use =.
- Algebra captions under three-way examples are math mode too (`<p class="small">$…$</p>`).
- ∪ ∩ ∖ ⊆ are set operations on attribute names. No bag-union symbol until a chapter needs one (then use ⊎ and show the difference in examples).

## Writing formulas in TeX

- Single-letter variables are plain letters, which KaTeX sets in italic: `$A(T)$`. Names of more than one letter, such as tables, attributes and functions, go in `\mathrm`: `$\sigma_{\mathrm{e.grade} < 3}(\mathrm{exams})$`.
- Prose words inside a formula go in `\text` with spaces inside the braces: `$M(l) \text{ if } M(l) \neq \emptyset$`. In a law's condition, keep the words outside math mode instead: `if $p$ reads only $A(R)$`.
- KaTeX ignores spaces, so two names next to each other need an explicit `\ `: `\mathrm{natural}\ D`.
- `book/macros.txt` defines what KaTeX lacks: `\leftouterjoin` (⟕), `\antijoin` (▷) and `\str{CS}` for a quoted string with straight quotes. Write `count(*)` as `\mathrm{count}(\text{*})`, because a bare `*` renders as the operator ∗.
- A long formula in a narrow place, such as a panel caption, may use `\allowbreak` after commas, so KaTeX can wrap it there.

## Markdown and blocks

- Write one sentence per line. Lines inside a paragraph join up when the book is built, and diffs stay small.
- Review notes are HTML comments next to the text they're about: `<!-- REVIEW: … -->`. Delete a note once it's resolved.
- Layouts that Markdown can't express are HTML blocks, styled in `book/theme/custom.css`. Copy an existing example when adding one:
  - a law: `<div class="law"><span class="lname">name</span><span class="lf">$…$</span><span class="cond">if $…$</span></div>`, where the name and the condition are optional, and several laws in a row go in `<div class="laws">`;
  - a three-way example: `<div class="tri">` with three `<figure>`s, as in `relations.md`;
  - tables side by side: `<div class="tables">` with one `<div>` per table and its caption, as in `introduction.md`;
  - an expression tree: `{{#include diagrams/<name>.svg}}` on a line of its own, with a blank line before and after it, as in `notation.md`. The `diagram` crate generates the file from the list in `diagram/src/book.rs`: a `cod` expression with `Tree::of`, any other expression as a `Tree` built by hand;
  - a rewrite ladder (`<div class="ladders one">` or `<div class="ladder long">`), rule cards (`<div class="rules">`) and before/after blocks (`<div class="ba">`, `<div class="two">`), as in `integers-and-iterators.md`, `rewriting-a-query.md`, `simple-unnesting.md` and `general-unnesting.md`.
- Inside an HTML block, Markdown isn't parsed: use `<code>` and `<em>` there, not backticks and asterisks. Math still works. A fenced code block inside an HTML block needs a blank line before and after it.

## Examples from reviews

Each example shows a passage before and after a review, and the reason for the change. Use the reasons for cases the rules don't cover.

- **Aim and gain, without an unsupported claim.**
  - Before: "A common hand rewrite replaces the subquery with a join:"
  - After: "A plausible manual rewrite eliminates the subquery by turning it into a join. The optimizer can then choose a join algorithm and the order in which to join the tables:"
  - Why: nothing supported "common". The new text says what the rewrite is for and what it gains.
- **A claim that is true and complete.**
  - Before: "What the formal version adds is its laws. They state exactly which changes to a query keep its answer the same, and under which condition."
  - After: "What the formal algebra adds is that a query becomes a value you can calculate with, like the integers above. SQL hides the operations in a template with required and optional clauses. Iterator code hides them in closures that can't be inspected and can have side effects."
  - Why: laws aren't all that formality adds, and they don't cover every correct change. The new text names what SQL and iterators each lack.
- **The scope of a claim.**
  - Before: "Running both queries on some example tables can show that a rewrite is incorrect, but never that it's correct for every possible table."
  - After: "Running the original query and the rewritten one on some example tables can show whether a rewrite is correct or incorrect for that data, but never that it's correct for every possible table."
  - Why: "for that data" says what a test shows. "Both queries" left the reader to work out which two.
- **Fairness to the alternative.**
  - Before: "In SQL, each rewrite therefore needs its own argument, made against the whole query. Knowing in advance which rewrites are correct is harder still."
  - After: "With experience, you start to recognise patterns in SQL rewrites, such as turning an `IN` subquery into a join. Describing such a pattern precisely is much harder."
  - Why: SQL has patterns too. The difficulty is in describing them.
- **An open question.**
  - Before: "Keep the question in mind. Chapter 14 answers it, with the law that the rewrite breaks."
  - After: "We'll leave that question unanswered for now. Chapter 14 comes back to it."
  - Why: the old text gave away that the rewrite is incorrect.
- **A circular explanation.**
  - Before: "Laws are the relational counterpart of the integer laws in chapter 2."
  - After: "The word means the same as in chapter 2, where $a + b = b + a$ holds whatever integers $a$ and $b$ stand for."
  - Why: the old sentence explained laws with laws. The new one points to a law the reader has seen.

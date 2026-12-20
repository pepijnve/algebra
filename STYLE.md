# Style guide: Relational algebra for Rust developers

These rules come from the review of the introduction and the integers chapter. Apply them to every chapter.

## Audience and tone

- The readers are senior Rust developers who work on DataFusion. They are practitioners, not academics. Write for capable software engineers, not for someone on their first programming project.
- Show empathy. Relational algebra is abstract and has a steep learning curve. Acknowledge that without talking down to the reader. Never call something "obvious", "simple" or "just".
- Don't be pedantic. A review instruction such as "practitioners find this arcane" describes the reader's situation. It should not appear literally in the text.
- Don't assume what the reader knows. "You probably already know X" is fine. "You already know X" and "the SQL you know" are not.
- Keep it short where the reader is on familiar ground. A statement about prior knowledge names the basics, such as reading SQL queries with joins, aggregation and subqueries. It does not list every hard case.

## Order and references

- Readers go front to back. Never use a term, symbol, helper, table or technique before it has been introduced. That includes math techniques. If a derivation needs a rule (multiplying both sides, factoring, cancelling), that rule must have been shown first, or the example must be replaced by one that doesn't need it.
- Introduce context before details. Before showing code, say what the code is, for example a toy library written for this book. Then say why Rust. Only then say that the code favours readability over speed.
- Don't look ahead too early. Mention query engines, SQL or databases only once the text has reached them. In an integers chapter, stay with integers. When comparing two code snippets, compare the snippets, not SQL.
- Avoid indirect references. Don't start a paragraph with "That's", "This" or "It" when they point to a heading or an earlier paragraph. Name the thing instead. Inside a paragraph, a reference to the previous sentence is fine.
- Avoid "the code" or "the library" before it has been introduced. Use "code" in general, or name the thing.

## Explanations

- Give the reason for every claim. Don't let the reader jump to the conclusion. For example, "appears once in version 1, because the `break` leaves the inner loop at the first match". Skip the obvious, but never skip the step that makes a claim true.
- Examples must show what they claim. If the text says two versions differ, they must actually differ, and the text says how and why.
- Prefer the simplest example that makes the point. A two-step example the reader can verify beats a clever one that needs extra techniques.
- Introduce structure before rules. For an algebra, first say what the values are (the domain) and which operations exist and stay inside the domain (closure). Then give the rules that relate the operations. Chapter 3 mirrors this for relations.
- A rule with a condition states the condition next to the rule, and the text shows what goes wrong when the condition is ignored.
- Use precise but plain words: "on specific numbers", not "on numbers".

## Presentation

- Each operator chapter follows the same order: a short lede; an h2 "Definition" that states the attributes in a sentence of prose and defines the rows in an unlabelled `law(...)` box in set-builder notation with `:=`, followed by an explanatory paragraph; an h2 "In Rust" with the struct (fields commented with their symbols) and the `Relation` impl; an h2 "Example" (or a motivating heading such as "Why rename") with the SQL / algebra / Rust three-way example; then laws. New notation (t.A, ∘, [a: v]) is introduced in the first chapter that needs it. Follow the notation of Moerkotte's *Building Query Compilers* (Figure 2.1) rather than inventing new notation; cite it as `{cite('moerkotte')}`.
- Every Rust snippet in the book is a test in `cod/tests/book.rs`. Change both together.
- Explain every helper the first time it appears (`exams()`, `run`, `col`, `lit`, `assert_equivalent`, `explain`, and so on).
- Write in full sentences. Avoid fragments, arrow chains and em-dashes in prose.
- Hedge claims about DataFusion that were inferred rather than checked, and say what they were checked against.
- Avoid formulaic, generic phrasing: slogans, lists of three, "one X at a time", "From A to B". Say concretely what the text does, the way a person would describe their own book.
- Prefer short sentences. Avoid composite sentences that join two ideas with ", and".
- Say what a thing is before characterising it. For example, say that the algebra writes queries as terse formulas with unusual symbols before saying the notation is hard to read.
- Relational algebra is the theory behind relational queries in general, not only query optimizers. SQL is one encoding of it.
- Don't start sentences with "So" or other loose connectives. Restate the subject instead.
- Chapter titles name the topic. They do not state the chapter's conclusion, and they do not use terms the chapter has yet to introduce.
- Cite sources. Any claim drawn from the historic record, a paper or another existing work gets an inline citation that links to its entry in the bibliography (in gen.py: `{cite('key')}`, with the entry in `BIB`). Name a work concretely ("Neumann and Kemper's 2015 paper"), never just "the paper". Quote sources exactly, and prefer primary sources. If a claim can't be traced to a source, leave it out or hedge it.

## Math mode for algebra
- Every piece of algebra in running prose goes in math mode (`<span class="m">…</span>`, the serif face): variables (T, L, R, D, l, p, x), operator symbols (σ, Π, χ, ⋈, Γ, ⟕), and expressions such as A(T), F(t), Γ<sub>∅</sub>, a + b. Never write the same thing in plain text in one sentence and math mode in the next.
- Code identifiers stay in `<code>`; headings are already serif and need no span.
- Definitions use `:=` (thing being defined := definition). Laws use ≡, plain facts use =.
- Algebra captions under three-way examples are math mode too (`small m`).
- ∪ ∩ ∖ ⊆ are set operations on attribute names. No bag-union symbol until a chapter needs one (then use ⊎ and show the difference in examples).

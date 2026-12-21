# Instructions for agents

## Writing book text

Everything in `book/src` follows `STYLE.md`.
Read `STYLE.md` before you write or edit book text, and include it, or the rules that apply, in the brief of any subagent that writes book text.

Before you commit a change to book text, review it against `STYLE.md`:

- List every heading you added or changed.
  Each one names the topic of its section; none summarises, argues or points elsewhere.
- Read the first sentence under each changed heading and at the start of each changed paragraph.
  None refers back with "this", "that", "these" or "those" to a heading or an earlier section.
- Read every changed sentence for the rules that are easiest to miss:
  - two ideas joined with ", and";
  - the same construction repeated at the start of consecutive paragraphs or sentences, such as "also" twice in a row;
  - sentences that start with "So", "Finally" or another loose connective;
  - the words "obvious", "simple" and "just";
  - em-dashes in prose;
  - slogans and formulaic phrasing;
  - terms, symbols or helpers used before the book introduces them.

Fix what you find before committing, not after.

## Code

Every Rust snippet in the book is a test in `cod/tests/book.rs`.
Change both together, and run `cargo test` in `cod` before committing.

The code in `cod` must stay clean under `cargo fmt` and Clippy.
Before committing, run these in `cod` and fix what they report:

- `cargo fmt --check`
- `cargo clippy --all-targets --all-features -- -D warnings`

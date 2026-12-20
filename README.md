# Relational algebra for Rust developers

A book that introduces relational algebra next to SQL and Rust, and `cod`, the small Rust library its examples use.

- `book/` holds the book, built with [mdBook](https://rust-lang.github.io/mdBook/).
- `cod/` holds the library. Every code example in the book has a matching test in `cod/tests/book.rs`.
- `STYLE.md` is the style guide for the book's text.

## Building the book

The book needs `mdbook` and the `mdbook-katex` preprocessor, which renders the formulas when the book is built:

```sh
cargo install mdbook
cargo install --locked mdbook-katex
```

Then, from this directory:

```sh
mdbook serve book --open   # live preview while editing
mdbook build book          # writes the HTML to book/book
```

## Running the tests

```sh
cd cod
cargo test
```

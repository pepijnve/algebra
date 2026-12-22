//! Writes the book's diagrams to `book/src/diagrams`.
//!
//! With `--outlines <dir>`, it writes them to `<dir>` instead, with the
//! glyphs as outlines, as standalone files to share.

use diagram::{book, tree_svg, Glyphs};
use std::fs;
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (dir, glyphs) = match args.as_slice() {
        [] => (book::dir(), Glyphs::Text),
        [flag, dir] if flag == "--outlines" => (PathBuf::from(dir), Glyphs::Outlines),
        _ => {
            eprintln!("usage: diagram [--outlines <dir>]");
            std::process::exit(2);
        }
    };
    fs::create_dir_all(&dir)
        .unwrap_or_else(|e| panic!("could not create the directory {}: {e}", dir.display()));
    for (name, tree) in book::diagrams() {
        let path = dir.join(format!("{name}.svg"));
        fs::write(&path, tree_svg(&tree, glyphs))
            .unwrap_or_else(|e| panic!("could not write {}: {e}", path.display()));
        println!("{}", path.display());
    }
}

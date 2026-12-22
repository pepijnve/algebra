//! Writes the explainer's diagrams to `../src/diagrams`.

use magic_and_apply::{diagrams, dir, render};
use std::fs;

fn main() {
    let dir = dir();
    fs::create_dir_all(&dir)
        .unwrap_or_else(|e| panic!("could not create the directory {}: {e}", dir.display()));
    for (name, rel) in diagrams() {
        let path = dir.join(format!("{name}.svg"));
        fs::write(&path, render(&rel))
            .unwrap_or_else(|e| panic!("could not write {}: {e}", path.display()));
        println!("{}", path.display());
    }
}

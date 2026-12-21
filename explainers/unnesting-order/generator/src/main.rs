//! Writes the explainer's diagrams to `../src/diagrams`, and prints the row
//! counts the page quotes.

use std::fs;
use unnesting_order::{cost, dir, final_plans_of, largest, render, Plans, SCALES};

fn main() {
    let plans = Plans::new();
    let dir = dir();
    fs::create_dir_all(&dir)
        .unwrap_or_else(|e| panic!("could not create the directory {}: {e}", dir.display()));
    for (name, rel) in plans.diagrams() {
        let path = dir.join(format!("{name}.svg"));
        fs::write(&path, render(rel))
            .unwrap_or_else(|e| panic!("could not write {}: {e}", path.display()));
        println!("{}", path.display());
    }
    for (name, rel) in [
        ("bottom-up, late", &plans.bottom_up_late_3),
        ("bottom-up, early", &plans.bottom_up_early_2),
        ("top-down", &plans.top_down_2),
        (
            "bottom-up, late, substituted",
            &plans.bottom_up_late_substituted,
        ),
        (
            "bottom-up, early, substituted",
            &plans.bottom_up_early_substituted,
        ),
        ("top-down, substituted", &plans.top_down_substituted),
    ] {
        println!("{name}: {} rows, largest node {}", cost(rel), largest(rel));
    }
    for n in SCALES {
        let work = final_plans_of(n).map(|rel| cost(&rel));
        println!(
            "{n} students: late {}, early {}, top-down {}",
            work[0], work[1], work[2]
        );
    }
}

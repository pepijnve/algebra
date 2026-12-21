//! Draws a cod expression as a tree diagram in SVG, the way Neumann's papers
//! draw plans: each operator's label centred above its inputs, inputs from
//! left to right, and a line from every operator to each of its inputs.
//!
//! The labels are the LaTeX of [`cod::Relation::latex`], laid out by RaTeX, a
//! Rust implementation of KaTeX. RaTeX gives the exact size of every label,
//! so the tree is laid out from real sizes and no two labels overlap.
//!
//! ```
//! use cod::*;
//! use diagram::{svg, Glyphs};
//!
//! let s = scan("s", &["id"], vec![]);
//! let e = scan("e", &["sid"], vec![]);
//! let q = join(s, e, col("s.id").eq(col("e.sid")));
//! assert!(svg(&q, Glyphs::Outlines).starts_with("<svg"));
//! ```

pub mod book;

use cod::{downcast, Domain, Materialised, Rel};
use ratex_layout::{layout, to_display_list, LayoutOptions};
use ratex_svg::{render_to_svg, SvgOptions};
use ratex_types::math_style::MathStyle;
use std::fmt::Write;
use std::rc::Rc;

/// How the SVG draws the glyphs of the labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyphs {
    /// Glyphs as `<text>` in the KaTeX fonts, for an SVG inside a page that
    /// loads KaTeX's stylesheet, such as a page of the book. The page
    /// provides the fonts. The SVG is sized in `em`, so it scales with the
    /// page's text.
    Text,
    /// Glyphs as outlines, for a standalone file to share. It looks the
    /// same in every SVG viewer and needs no fonts.
    Outlines,
}

/// User units per em. The labels and the gaps are measured in these units.
const EM: f64 = 20.0;
/// The horizontal gap between two subtrees.
const COLUMN_GAP: f64 = 1.2 * EM;
/// The vertical gap between the lowest point of one row and the highest
/// point of the next.
const ROW_GAP: f64 = 1.2 * EM;
/// The space between a label and the end of an edge.
const EDGE_PAD: f64 = 0.15 * EM;
/// The margin around the whole tree.
const MARGIN: f64 = 0.2 * EM;

/// The book's KaTeX macros, which the labels use, such as `\leftouterjoin`.
const MACROS: &str = include_str!("../../book/macros.txt");

/// `rel` as a tree diagram: one SVG document, with the glyphs drawn as
/// `glyphs` says.
///
/// Domains and materialised nodes are numbered in the order they first
/// appear, as in [`cod::explain`]. A domain is drawn with its subtree
/// wherever it appears, because it is computed wherever it appears. A
/// materialised node is drawn with its subtree where it first appears, and
/// as a reference, `→ materialised₁`, wherever it appears again.
///
/// Panics if RaTeX can't parse a label, which is a bug in
/// [`cod::Relation::latex`].
pub fn svg(rel: &Rel, glyphs: Glyphs) -> String {
    // Build the tree of labels.
    let preamble = newcommands(MACROS);
    let mut numbering = Numbering::default();
    let mut root = numbering.node(rel, 0, &|latex| Label::new(&preamble, latex, glyphs));

    // Lay it out: subtree widths, then positions. Each row is as tall as its
    // tallest label, and the labels in a row share a baseline.
    let mut rows = Vec::new();
    root.measure(&mut rows);
    root.place(0.0);
    let mut baselines = Vec::new();
    let mut y = 0.0;
    for row in &rows {
        baselines.push(y + row.height);
        y += row.height + row.depth + ROW_GAP;
    }
    let height = y - ROW_GAP;

    // Draw it.
    let mut body = String::new();
    root.draw(&baselines, &mut body);
    let (w, h) = (root.span + 2.0 * MARGIN, height + 2.0 * MARGIN);
    let size = match glyphs {
        Glyphs::Text => format!(r#"width="{:.3}em" height="{:.3}em""#, w / EM, h / EM),
        Glyphs::Outlines => format!(r#"width="{w:.2}" height="{h:.2}""#),
    };
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" class=\"plan-diagram\" viewBox=\"{:.2} {:.2} {w:.2} {h:.2}\" {size}>\n{body}</svg>\n",
        -MARGIN, -MARGIN
    )
}

/// `\newcommand` definitions for macros in the format of mdbook-katex's
/// macros file: one `\name:{body}` per line, with `#1`, `#2`, … for the
/// arguments.
fn newcommands(macros: &str) -> String {
    let mut out = String::new();
    for line in macros.lines().filter(|l| !l.trim().is_empty()) {
        let (name, body) = line
            .split_once(':')
            .unwrap_or_else(|| panic!("a macro is written as \\name:{{body}}, got {line}"));
        let args = (1..=9)
            .filter(|i| body.contains(&format!("#{i}")))
            .max()
            .unwrap_or(0);
        if args == 0 {
            write!(out, "\\newcommand{{{name}}}{body}").unwrap();
        } else {
            write!(out, "\\newcommand{{{name}}}[{args}]{body}").unwrap();
        }
    }
    out
}

/// A label laid out by RaTeX. All sizes are in user units.
struct Label {
    /// The SVG elements, drawn with the left end of the baseline at
    /// `(0, height)`.
    body: String,
    width: f64,
    /// Above the baseline.
    height: f64,
    /// Below the baseline.
    depth: f64,
}

impl Label {
    fn new(preamble: &str, latex: &str, glyphs: Glyphs) -> Label {
        let source = format!("{preamble}{latex}");
        let nodes = ratex_parser::parse(&source)
            .unwrap_or_else(|e| panic!("RaTeX could not parse the label {latex}: {e:?}"));
        let options = LayoutOptions {
            style: MathStyle::Text,
            ..LayoutOptions::default()
        };
        let list = to_display_list(&layout(&nodes, &options));
        let svg = render_to_svg(
            &list,
            &SvgOptions {
                font_size: EM,
                padding: 0.0,
                embed_glyphs: glyphs == Glyphs::Outlines,
                ..SvgOptions::default()
            },
        );
        // RaTeX writes a whole document. Keep what is inside its root
        // element, because we place the label ourselves.
        let start = svg.find('>').expect("RaTeX writes an <svg> element") + 1;
        let end = svg.rfind("</svg>").expect("RaTeX closes the <svg> element");
        Label {
            body: svg[start..end].to_string(),
            width: list.width * EM,
            height: list.height * EM,
            depth: list.depth * EM,
        }
    }
}

/// Numbers domains and materialised nodes while it builds the tree of
/// labels, as [`cod::explain`] does.
#[derive(Default)]
struct Numbering {
    domains: Vec<Rel>,
    materialised: Vec<Rel>,
}

impl Numbering {
    fn node(&mut self, rel: &Rel, row: usize, label: &dyn Fn(&str) -> Label) -> Node {
        let mut latex = rel.latex();
        let mut inputs = rel.inputs();
        if downcast::<Domain>(rel).is_some() {
            let n = number(&mut self.domains, rel).0;
            latex = format!("{latex}_{{{n}}}");
        } else if downcast::<Materialised>(rel).is_some() {
            let (n, first) = number(&mut self.materialised, rel);
            if first {
                latex = format!("{latex}_{{{n}}}");
            } else {
                latex = format!("\\to {latex}_{{{n}}}");
                inputs.clear();
            }
        }
        let inputs = inputs
            .iter()
            .map(|input| self.node(input, row + 1, label))
            .collect();
        Node {
            label: label(&latex),
            row,
            inputs,
            span: 0.0,
            inputs_width: 0.0,
            x: 0.0,
        }
    }
}

/// The number of `rel` in `seen`, counting from 1, and whether this is its
/// first appearance. Adds it if it is.
fn number(seen: &mut Vec<Rel>, rel: &Rel) -> (usize, bool) {
    match seen.iter().position(|r| Rc::ptr_eq(r, rel)) {
        Some(i) => (i + 1, false),
        None => {
            seen.push(rel.clone());
            (seen.len(), true)
        }
    }
}

/// The largest height and depth of the labels in one row of the tree.
#[derive(Default)]
struct Row {
    height: f64,
    depth: f64,
}

/// One node of the tree, with its layout.
struct Node {
    label: Label,
    /// The row of the tree, 0 for the root.
    row: usize,
    inputs: Vec<Node>,
    /// The width of the subtree: the wider of the label and the inputs.
    span: f64,
    /// The width of the inputs side by side, with the gaps between them.
    inputs_width: f64,
    /// The horizontal centre of the label.
    x: f64,
}

impl Node {
    /// Sets the widths of this subtree, and grows `rows` to fit its labels.
    fn measure(&mut self, rows: &mut Vec<Row>) {
        if rows.len() <= self.row {
            rows.push(Row::default());
        }
        let row = &mut rows[self.row];
        row.height = row.height.max(self.label.height);
        row.depth = row.depth.max(self.label.depth);
        let mut width = 0.0;
        for input in &mut self.inputs {
            input.measure(rows);
            width += input.span;
        }
        width += COLUMN_GAP * self.inputs.len().saturating_sub(1) as f64;
        self.inputs_width = width;
        self.span = self.label.width.max(width);
    }

    /// Places this subtree with its left edge at `left`: the label centred
    /// above the inputs, which are centred below it.
    fn place(&mut self, left: f64) {
        self.x = left + self.span / 2.0;
        let mut x = left + (self.span - self.inputs_width) / 2.0;
        for input in &mut self.inputs {
            input.place(x);
            x += input.span + COLUMN_GAP;
        }
    }

    /// Draws this subtree: its label, and a line from the bottom of the
    /// label to the top of each input's label.
    fn draw(&self, baselines: &[f64], out: &mut String) {
        let baseline = baselines[self.row];
        let left = self.x - self.label.width / 2.0;
        let top = baseline - self.label.height;
        writeln!(
            out,
            r#"<g transform="translate({left:.2} {top:.2})">{}</g>"#,
            self.label.body
        )
        .unwrap();
        for input in &self.inputs {
            let input_top = baselines[input.row] - input.label.height;
            writeln!(
                out,
                r#"<line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}" stroke="currentColor" stroke-width="0.8"/>"#,
                self.x,
                baseline + self.label.depth + EDGE_PAD,
                input.x,
                input_top - EDGE_PAD,
            )
            .unwrap();
            input.draw(baselines, out);
        }
    }
}

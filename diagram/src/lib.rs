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
//!
//! [`tree_svg`] draws any [`Tree`] of LaTeX labels the same way, for an
//! expression that isn't a cod expression, such as `(a + b) · c`.

pub mod book;

use cod::{downcast, Domain, Materialised, Rel};
use ratex_layout::{layout, to_display_list, LayoutOptions};
use ratex_svg::{render_to_svg, SvgOptions};
use ratex_types::display_item::{DisplayItem, DisplayList};
use ratex_types::math_style::MathStyle;
use std::collections::HashMap;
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
    /// same in every SVG viewer and needs no fonts. Each glyph's outline is
    /// defined once and placed with `<use>` wherever it appears. The ids of
    /// the definitions start with a hash of the diagram, so several diagrams
    /// can be put in one HTML page.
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

/// How [`svg_with`] draws a diagram: the glyphs, and what the caller adds
/// to the labels and descriptions that cod gives each node.
///
/// The rewrites in cod build the domains, so a caller usually tells them
/// apart by their attributes, and other nodes by the `Rc` it holds:
///
/// ```
/// use cod::*;
/// use diagram::{svg_with, Glyphs, Options};
/// use std::rc::Rc;
///
/// let s = scan("s", &["id"], vec![]);
/// let e = scan("e", &["sid"], vec![]);
/// let q = dep_join(s, select(e, col("e.sid").eq(col("s.id"))), Expr::always());
/// let plan = decorrelate(&q);
/// let options = Options::new(Glyphs::Outlines)
///     .domain_names(|d| d.attrs().contains("s.id").then(|| "D_s".to_string()))
///     .notes(|rel| Rc::ptr_eq(rel, &plan).then(|| "Each student with their exams.".to_string()));
/// assert!(svg_with(&plan, &options).starts_with("<svg"));
/// ```
pub struct Options<'a> {
    glyphs: Glyphs,
    domain_name: Annotation<'a, Domain>,
    note: Annotation<'a, Rel>,
}

/// The caller's text for some nodes, and `None` for the others.
type Annotation<'a, T> = Box<dyn Fn(&T) -> Option<String> + 'a>;

impl<'a> Options<'a> {
    /// Draws the glyphs as `glyphs` says, numbers the domains, and adds no
    /// notes.
    pub fn new(glyphs: Glyphs) -> Options<'a> {
        Options {
            glyphs,
            domain_name: Box::new(|_| None),
            note: Box::new(|_| None),
        }
    }

    /// Gives a domain a name of its own, in LaTeX, such as `D'`, where
    /// `name` returns one. A named domain is labelled with its name instead
    /// of `D` and a number, and a materialised node over it with
    /// `materialised` followed by the name, at the size of the label: a name
    /// such as `D_{s.id}` has a subscript of its own, which would be too
    /// small inside another one. Domains for which `name` returns `None`,
    /// and materialised nodes over them, are numbered.
    pub fn domain_names(mut self, name: impl Fn(&Domain) -> Option<String> + 'a) -> Options<'a> {
        self.domain_name = Box::new(name);
        self
    }

    /// Adds a note to a node's description where `note` returns one, in
    /// plain text. A note says what the node means in this query, such as
    /// "the students who took an exam", which cod can't tell. It follows
    /// the description of [`cod::Relation::describe`], which says what the
    /// operator does.
    pub fn notes(mut self, note: impl Fn(&Rel) -> Option<String> + 'a) -> Options<'a> {
        self.note = Box::new(note);
        self
    }
}

/// `rel` as a tree diagram, with the glyphs drawn as `glyphs` says. The
/// same as [`svg_with`] with [`Options::new`].
pub fn svg(rel: &Rel, glyphs: Glyphs) -> String {
    svg_with(rel, &Options::new(glyphs))
}

/// `rel` as a tree diagram: one SVG document.
///
/// Domains and materialised nodes are numbered in the order they first
/// appear, as in [`cod::explain`], unless [`Options::domain_names`] names
/// them. Both can be read by several places, which hold the same node.
/// Such a node is drawn with its subtree where it first appears, and as a
/// reference, `→ D₁` or `→ materialised₁`, wherever it appears again, so
/// that the diagram shows which places share it. Unlike [`cod::explain`],
/// which prints a domain's subtree each time, this holds for domains too. A
/// domain is still evaluated at every place that reads it; only a node
/// labelled `materialised` is computed once.
///
/// Each label has a `<title>`: the node's [`cod::Relation::describe`],
/// followed by the caller's note. A browser shows it when the reader points
/// at the label, and a screen reader reads it.
///
/// Panics if RaTeX can't parse a label, which is a bug in
/// [`cod::Relation::latex`].
pub fn svg_with(rel: &Rel, options: &Options) -> String {
    tree_svg(&Tree::with(rel, options), options.glyphs)
}

/// A tree of labels to draw with [`tree_svg`]: a label, and the trees of its
/// inputs, from left to right.
///
/// ```
/// use diagram::{tree_svg, Glyphs, Tree};
///
/// let a = Tree::leaf("a", "The variable a.");
/// let b = Tree::leaf("b", "The variable b.");
/// let sum = Tree::new("+", "Adds its inputs.", vec![a, b]);
/// assert!(tree_svg(&sum, Glyphs::Text).starts_with("<svg"));
/// ```
#[derive(Clone, Debug)]
pub struct Tree {
    /// The label, in LaTeX. It may use the book's macros.
    pub latex: String,
    /// What the node does, in plain text, shown when the reader points at
    /// the label.
    pub title: String,
    pub inputs: Vec<Tree>,
}

impl Tree {
    pub fn new(latex: &str, title: &str, inputs: Vec<Tree>) -> Tree {
        Tree {
            latex: latex.to_string(),
            title: title.to_string(),
            inputs,
        }
    }

    /// A node without inputs.
    pub fn leaf(latex: &str, title: &str) -> Tree {
        Tree::new(latex, title, Vec::new())
    }

    /// The tree of `rel`, which [`tree_svg`] draws as [`svg`] draws `rel`.
    pub fn of(rel: &Rel) -> Tree {
        Tree::with(rel, &Options::new(Glyphs::Text))
    }

    /// The tree of `rel`, with the domain names and notes of `options`. It
    /// doesn't depend on `options`' glyphs.
    pub fn with(rel: &Rel, options: &Options) -> Tree {
        let mut numbering = Numbering {
            name: &*options.domain_name,
            note: &*options.note,
            domains: Vec::new(),
            named_domains: Vec::new(),
            materialised: Vec::new(),
            named_materialised: Vec::new(),
        };
        numbering.tree(rel)
    }
}

/// `tree` as a tree diagram: one SVG document, drawn like [`svg_with`]
/// draws a cod expression.
///
/// Panics if RaTeX can't parse a label.
pub fn tree_svg(tree: &Tree, glyphs: Glyphs) -> String {
    // Lay out the labels.
    let preamble = newcommands(MACROS);
    let mut outlines = Outlines::default();
    let mut root = Node::new(tree, 0, &mut |latex| {
        Label::new(&preamble, latex, glyphs, &mut outlines)
    });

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
    let defs = if outlines.defs.is_empty() {
        String::new()
    } else {
        format!("<defs>\n{}</defs>\n", outlines.defs)
    };
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" class=\"plan-diagram\" viewBox=\"{:.2} {:.2} {w:.2} {h:.2}\" {size}>\n{defs}{body}</svg>\n",
        -MARGIN, -MARGIN
    );

    // Prefix the glyph ids with a hash of the diagram, so that ids from two
    // diagrams in one page don't collide. RaTeX writes no ids or `#`
    // references itself.
    let prefix = format!("d{:016x}-", fnv1a(svg.as_bytes()));
    svg.replace(r##"id="g"##, &format!(r#"id="{prefix}g"#))
        .replace(r##"href="#g"##, &format!(r##"href="#{prefix}g"##))
}

/// `\newcommand` definitions for macros in the format of mdbook-katex's
/// macros file: one `\name:body` per line, with `#1`, `#2`, … for the
/// arguments. KaTeX expands the body as written, so the file has no braces
/// around a body: they would turn a `\mathbin` into an ordinary symbol and
/// drop its spacing. The braces of `\newcommand` are added here.
fn newcommands(macros: &str) -> String {
    let mut out = String::new();
    for line in macros.lines().filter(|l| !l.trim().is_empty()) {
        let (name, body) = line
            .split_once(':')
            .unwrap_or_else(|| panic!("a macro is written as \\name:body, got {line}"));
        let args = (1..=9)
            .filter(|i| body.contains(&format!("#{i}")))
            .max()
            .unwrap_or(0);
        if args == 0 {
            write!(out, "\\newcommand{{{name}}}{{{body}}}").unwrap();
        } else {
            write!(out, "\\newcommand{{{name}}}[{args}]{{{body}}}").unwrap();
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
    fn new(preamble: &str, latex: &str, glyphs: Glyphs, outlines: &mut Outlines) -> Label {
        let source = format!("{preamble}{latex}");
        let nodes = ratex_parser::parse(&source)
            .unwrap_or_else(|e| panic!("RaTeX could not parse the label {latex}: {e:?}"));
        let options = LayoutOptions {
            style: MathStyle::Text,
            ..LayoutOptions::default()
        };
        let list = to_display_list(&layout(&nodes, &options));
        let body = match glyphs {
            Glyphs::Text => render_body(&list, glyphs),
            // Draw the glyphs as references to their outlines, and the rest,
            // such as the strokes of \rule, as RaTeX draws it.
            Glyphs::Outlines => {
                let (glyph_items, other): (Vec<DisplayItem>, Vec<DisplayItem>) = list
                    .items
                    .iter()
                    .cloned()
                    .partition(|item| matches!(item, DisplayItem::GlyphPath { .. }));
                let mut body = render_body(
                    &DisplayList {
                        items: other,
                        ..list
                    },
                    glyphs,
                );
                for item in glyph_items {
                    if let DisplayItem::GlyphPath { x, y, scale, .. } = &item {
                        let id = outlines.id(&item);
                        write!(
                            body,
                            r##"<use href="#g{id}" transform="translate({} {}) scale({})"/>"##,
                            num(x * EM),
                            num(y * EM),
                            num(*scale)
                        )
                        .unwrap();
                    }
                }
                body
            }
        };
        Label {
            body,
            width: list.width * EM,
            height: list.height * EM,
            depth: list.depth * EM,
        }
    }
}

/// The SVG elements RaTeX draws for `list`, with the left end of the
/// baseline at `(0, list.height)`. RaTeX writes a whole document; this keeps
/// what is inside its root element, because we place the label ourselves.
fn render_body(list: &DisplayList, glyphs: Glyphs) -> String {
    let svg = render_to_svg(
        list,
        &SvgOptions {
            font_size: EM,
            padding: 0.0,
            embed_glyphs: glyphs == Glyphs::Outlines,
            ..SvgOptions::default()
        },
    );
    let start = svg.find('>').expect("RaTeX writes an <svg> element") + 1;
    let end = svg.rfind("</svg>").expect("RaTeX closes the <svg> element");
    svg[start..end].to_string()
}

/// The glyph outlines of one diagram: each glyph, by font and character,
/// drawn once at the origin and at scale 1, as an element of `<defs>` with
/// the id `g<n>`.
#[derive(Default)]
struct Outlines {
    ids: HashMap<(String, u32), usize>,
    defs: String,
}

impl Outlines {
    /// The number of the outline of the glyph that `item` draws. Draws the
    /// outline the first time the glyph appears.
    fn id(&mut self, item: &DisplayItem) -> usize {
        let DisplayItem::GlyphPath {
            font,
            char_code,
            color,
            ..
        } = item
        else {
            unreachable!("only glyphs have outlines");
        };
        let key = (font.clone(), *char_code);
        if let Some(&id) = self.ids.get(&key) {
            return id;
        }
        let id = self.ids.len();
        let at_origin = DisplayItem::GlyphPath {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            font: font.clone(),
            char_code: *char_code,
            color: *color,
        };
        let list = DisplayList {
            items: vec![at_origin],
            width: 0.0,
            height: 0.0,
            depth: 0.0,
        };
        // A colour on the definition would fix the colour of every place it is
        // used: CSS can't reach the copies that <use> places, and the fill
        // they inherit doesn't override one set on the definition. Without
        // it, each copy inherits its fill, which is black unless a page sets
        // another.
        writeln!(
            self.defs,
            r#"<g id="g{id}">{}</g>"#,
            without_fill(&render_body(&list, Glyphs::Outlines))
        )
        .unwrap();
        self.ids.insert(key, id);
        id
    }
}

/// `svg` without its `fill` and `fill-opacity` attributes.
fn without_fill(svg: &str) -> String {
    let mut out = svg.to_string();
    for attr in [" fill=\"", " fill-opacity=\""] {
        while let Some(start) = out.find(attr) {
            let value = start + attr.len();
            let end = value + out[value..].find('"').expect("a closed attribute value") + 1;
            out.replace_range(start..end, "");
        }
    }
    out
}

/// `text` with the characters that XML gives a meaning escaped.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The 64-bit FNV-1a hash of `bytes`. Unlike `std`'s hasher, it is the same
/// in every Rust version, so a diagram's ids only change when the diagram
/// does.
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// `x` with at most three decimals, without trailing zeros.
fn num(x: f64) -> String {
    let s = format!("{x:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".to_string()
    } else {
        s.to_string()
    }
}

/// Names or numbers domains and materialised nodes while it builds the
/// [`Tree`] of a cod expression. Unnamed ones are numbered as [`cod::explain`] does, in
/// the order they first appear.
struct Numbering<'a> {
    /// The caller's name for a domain, if it has one.
    name: &'a dyn Fn(&Domain) -> Option<String>,
    /// The caller's note on a node, if it has one.
    note: &'a dyn Fn(&Rel) -> Option<String>,
    /// The unnamed domains, in the order they first appear.
    domains: Vec<Rel>,
    /// The named domains, to tell their first appearance from the others.
    named_domains: Vec<Rel>,
    /// The materialised nodes over something other than a named domain.
    materialised: Vec<Rel>,
    /// The materialised nodes over a named domain, to tell their first
    /// appearance from the others.
    named_materialised: Vec<Rel>,
}

impl Numbering<'_> {
    fn tree(&mut self, rel: &Rel) -> Tree {
        let mut latex = rel.latex();
        let mut inputs = rel.inputs();
        let mut title = rel.describe();
        if let Some(note) = (self.note)(rel) {
            title = format!("{title}\n{note}");
        }
        if let Some(d) = downcast::<Domain>(rel) {
            let (label, first) = match (self.name)(d) {
                Some(name) => (name, number(&mut self.named_domains, rel).1),
                None => {
                    let (n, first) = number(&mut self.domains, rel);
                    (format!("{latex}_{{{n}}}"), first)
                }
            };
            if first {
                latex = label;
            } else {
                latex = format!("\\to {label}");
                inputs.clear();
                title = reference(&title);
            }
        } else if let Some(m) = downcast::<Materialised>(rel) {
            let name = downcast::<Domain>(&m.input).and_then(|d| (self.name)(d));
            // A number goes in the subscript, a name after the word.
            let (which, first) = match name {
                Some(name) => (
                    format!("\\ {name}"),
                    number(&mut self.named_materialised, rel).1,
                ),
                None => {
                    let (n, first) = number(&mut self.materialised, rel);
                    (format!("_{{{n}}}"), first)
                }
            };
            if first {
                latex = format!("{latex}{which}");
            } else {
                latex = format!("\\to {latex}{which}");
                inputs.clear();
                title = reference(&title);
            }
        }
        let inputs = inputs.iter().map(|input| self.tree(input)).collect();
        Tree {
            latex,
            title,
            inputs,
        }
    }
}

/// The title of a reference to a node drawn elsewhere, whose own title is
/// `title`.
fn reference(title: &str) -> String {
    format!(
        "{title}\nThe same node as the one drawn in full where it first appears in the diagram."
    )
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
    /// What the node does, as plain text, shown when the reader points at
    /// the label.
    title: String,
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
    /// The node for `tree` in row `row`, with its labels laid out by `label`.
    fn new(tree: &Tree, row: usize, label: &mut dyn FnMut(&str) -> Label) -> Node {
        let inputs = tree
            .inputs
            .iter()
            .map(|input| Node::new(input, row + 1, label))
            .collect();
        Node {
            label: label(&tree.latex),
            title: tree.title.clone(),
            row,
            inputs,
            span: 0.0,
            inputs_width: 0.0,
            x: 0.0,
        }
    }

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
        // The rectangle makes the whole label respond to the pointer, not
        // only the glyphs. It isn't drawn, whatever fill a page gives
        // rectangles.
        writeln!(
            out,
            r#"<g transform="translate({left:.2} {top:.2})"><title>{}</title><rect width="{:.2}" height="{:.2}" visibility="hidden" pointer-events="all"/>{}</g>"#,
            escape(&self.title),
            self.label.width,
            self.label.height + self.label.depth,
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

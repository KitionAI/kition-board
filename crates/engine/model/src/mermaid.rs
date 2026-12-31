//! The Mermaid flowchart subset `diagram.import` reads (format `mermaid`). Written here by hand (no parser library, no code from Mermaid).
//!
//! **Understood.**
//!
//! - The first line that is not blank or a `%%` comment: `flowchart` or `graph`, then optionally a
//!   direction: `TD` or `TB` (down, the default), `BT` (up), `LR` (right), `RL` (left).
//! - Statements, one per line or separated by `;`. Lines starting with `%%` are comments (and so
//!   are `%%{…}%%` directives, which are ignored).
//! - Nodes: an id (letters, digits, `_`, and `-` between them) with an optional shape and text:
//!   `A[text]` rectangle, `A(text)` rounded rectangle, `A{text}` diamond, `A((text))` ellipse,
//!   `A([text])` pill, `A[[text]]` predefined process, `A[(text)]` cylinder, `A{{text}}` hexagon,
//!   `A[/text/]` parallelogram, `A[/text\]` trapezoid. The text may be quoted (`A["a [b]"]`);
//!   `<br>` is a line break; `#quot;`, `#amp;`, `#lt;`, `#gt;` and `#35;`-style codes are their
//!   characters. A bare id is a rectangle showing the id. A node given a shape again takes the
//!   last one.
//! - Edges: `-->` arrow, `---` line, `-.->` dotted arrow, `-.-` dotted line, `==>` heavy arrow,
//!   `===` heavy line, each also longer (`--->`, `-..->`, `====>`; the length does not change the
//!   layout) and with an arrow at both ends (`<-->`, `<-.->`, `<==>`). A label as
//!   `A -->|text| B` or `A -- text --> B` (`-. text .->`, `== text ==>`). Chains
//!   (`A --> B --> C`) and `&` lists (`A & B --> C`: an edge from each to each).
//! - `subgraph id`, `subgraph id [title]`, `subgraph "title"`, `subgraph some title` … `end`,
//!   nested at most [`MAX_GROUP_DEPTH`] deep; `direction TB` (and the others) inside a subgraph
//!   lays that subgraph out its own way, and at the top level it is the chart's direction. A node
//!   belongs to the innermost subgraph it is first named in (a node named at the top level first
//!   and in a subgraph later belongs to the subgraph).
//!
//! **Ignored**: styling, which a model often writes
//! into a chart. A `style`, `classDef`, `class` or `linkStyle` statement is skipped, and so is a
//! `:::name` class after a node (`A:::warm`, `A[text]:::warm`); [`Flow::ignored`] counts the lines
//! that had any, and the import's receipt and preview report it.
//!
//! **Refused**, with the line and what was not understood: any other diagram type
//! (`sequenceDiagram`, `classDiagram`, …), `click`, `@{…}` shapes, the shapes the board does not
//! draw (`>text]`, `[\text\]`, `[\text/]`, `(((text)))`), circle and cross ends (`--o`, `--x`),
//! invisible links (`~~~`), an edge to a subgraph, a node and a subgraph with one id, `end` outside
//! a subgraph, a subgraph without `end`, and anything else. Never a guess: what is not on this list
//! is an error.

use std::collections::BTreeMap;

use crate::diagram::{EdgeLook, EdgeSpec, MAX_EDGES, MAX_KEY, MAX_NODES, MAX_TEXT, NodeSpec, Spec};
use crate::layered::Direction;
use crate::markdown::snippet;
use crate::params::{Result, invalid};

/// The deepest subgraphs nest, and the most one chart has.
pub const MAX_GROUP_DEPTH: usize = 8;
pub const MAX_GROUPS: usize = 200;
/// The corner radius of a rounded rectangle, `A(text)`.
pub const ROUNDED: f64 = 16.0;

/// A subgraph: its id, its title, the subgraph it is in, its own direction and the line it opens.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub key: String,
    pub title: String,
    pub parent: Option<usize>,
    pub direction: Option<Direction>,
    pub line: usize,
}

/// A parsed flowchart: the diagram, its subgraphs, for each node its subgraph (`None`: the top
/// level) and the line it is first named on, and how many lines had styling that was ignored.
#[derive(Clone, Debug, PartialEq)]
pub struct Flow {
    pub spec: Spec,
    pub groups: Vec<Group>,
    pub member: Vec<Option<usize>>,
    pub node_lines: Vec<usize>,
    pub ignored: usize,
}

/// The diagram types Mermaid has besides the flowchart, named in the refusal.
const OTHER_TYPES: &[&str] = &[
    "sequenceDiagram",
    "classDiagram",
    "classDiagram-v2",
    "stateDiagram",
    "stateDiagram-v2",
    "erDiagram",
    "journey",
    "gantt",
    "pie",
    "quadrantChart",
    "requirementDiagram",
    "gitGraph",
    "mindmap",
    "timeline",
    "sankey-beta",
    "xychart-beta",
    "block-beta",
    "packet-beta",
    "kanban",
    "architecture-beta",
    "C4Context",
    "C4Container",
    "C4Component",
    "C4Dynamic",
    "C4Deployment",
    "zenuml",
];

/// Statements skipped by their first word: styling.
const IGNORED_WORDS: &[&str] = &["style", "classDef", "class", "linkStyle"];

/// Statements refused by their first word, with what they are.
const REFUSED_WORDS: &[(&str, &str)] = &[
    ("click", "a click handler"),
    ("callback", "a click handler"),
    ("accTitle", "an accessibility title"),
    ("accDescr", "an accessibility description"),
    ("title", "a title"),
];

fn direction(word: &str) -> Option<Direction> {
    match word {
        "TD" | "TB" => Some(Direction::Down),
        "BT" => Some(Direction::Up),
        "LR" => Some(Direction::Right),
        "RL" => Some(Direction::Left),
        _ => None,
    }
}

/// `text` with `<br>` as a line break and Mermaid's `#…;` codes as their characters, trimmed.
fn label(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['<', '#']) {
        out.push_str(rest.get(..at).unwrap_or_default());
        let tail = rest.get(at..).unwrap_or_default();
        let lower: String = tail.chars().take(6).collect::<String>().to_ascii_lowercase();
        let (taken, put) = if let Some(len) = ["<br/>", "<br />", "<br>"].iter().find(|tag| lower.starts_with(**tag)).map(|tag| tag.len()) {
            (len, Some('\n'))
        } else if tail.starts_with('#') {
            match tail.get(1..).and_then(|after| after.find(';').filter(|end| *end <= 8).map(|end| (end, after.get(..end).unwrap_or_default()))) {
                Some((end, "quot")) => (end + 2, Some('"')),
                Some((end, "amp")) => (end + 2, Some('&')),
                Some((end, "lt")) => (end + 2, Some('<')),
                Some((end, "gt")) => (end + 2, Some('>')),
                Some((end, code)) if !code.is_empty() && code.chars().all(|ch| ch.is_ascii_digit()) => {
                    (end + 2, code.parse::<u32>().ok().and_then(char::from_u32).filter(|ch| !ch.is_control() || *ch == '\n'))
                }
                _ => (1, Some('#')),
            }
        } else {
            (1, Some('<'))
        };
        if let Some(ch) = put {
            out.push(ch);
        }
        rest = tail.get(taken..).unwrap_or_default();
    }
    out.push_str(rest);
    out.lines().map(str::trim).collect::<Vec<_>>().join("\n").trim().to_owned()
}

/// Splits a line into statements at `;` outside quotes, brackets and `|…|` labels.
fn statements(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut quoted, mut piped, mut depth, mut start) = (false, false, 0usize, 0usize);
    for (at, ch) in line.char_indices() {
        match ch {
            '"' => quoted = !quoted,
            _ if quoted => {}
            '|' if depth == 0 => piped = !piped,
            '[' | '(' | '{' => depth = depth.saturating_add(1),
            ']' | ')' | '}' => depth = depth.saturating_sub(1),
            ';' if depth == 0 && !piped => {
                out.push(line.get(start..at).unwrap_or_default());
                start = at + 1;
            }
            _ => {}
        }
    }
    out.push(line.get(start..).unwrap_or_default());
    out
}

fn id_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// A cursor over one statement.
struct Cursor<'a> {
    chars: Vec<char>,
    at: usize,
    line: usize,
    statement: &'a str,
}

impl Cursor<'_> {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.at.saturating_add(ahead)).copied()
    }

    fn rest(&self) -> String {
        self.chars.get(self.at..).unwrap_or_default().iter().collect()
    }

    fn starts(&self, text: &str) -> bool {
        text.chars().enumerate().all(|(n, ch)| self.peek(n) == Some(ch))
    }

    fn skip_spaces(&mut self) {
        while self.peek(0).is_some_and(char::is_whitespace) {
            self.at += 1;
        }
    }

    fn done(&self) -> bool {
        self.at >= self.chars.len()
    }

    /// `what` here is not understood.
    fn not_understood<T>(&self, why: &str) -> Result<T> {
        let rest = self.rest();
        let shown = if rest.trim().is_empty() { snippet(self.statement) } else { snippet(&rest) };
        Err(invalid(format!("line {}: {shown} is not understood: {why}", self.line)))
    }

    /// A node id: letters, digits and `_`, with `-` between two of them.
    fn id(&mut self) -> Option<String> {
        let start = self.at;
        while let Some(ch) = self.peek(0) {
            if id_char(ch) || (ch == '-' && self.at > start && self.peek(1).is_some_and(id_char)) {
                self.at += 1;
            } else {
                break;
            }
        }
        (self.at > start).then(|| self.chars.get(start..self.at).unwrap_or_default().iter().collect())
    }

    /// Text up to `close` (quoted or not), consuming `close`.
    fn text_until(&mut self, close: &str, open: &str) -> Result<String> {
        self.skip_spaces();
        if self.peek(0) == Some('"') {
            self.at += 1;
            let start = self.at;
            while self.peek(0).is_some_and(|ch| ch != '"') {
                self.at += 1;
            }
            if self.done() {
                return Err(invalid(format!("line {}: a quote in {} is not closed", self.line, snippet(self.statement))));
            }
            let text: String = self.chars.get(start..self.at).unwrap_or_default().iter().collect();
            self.at += 1;
            self.skip_spaces();
            if !self.starts(close) {
                return self.not_understood(&format!("the quoted text after `{open}` must be followed by `{close}`"));
            }
            self.at += close.chars().count();
            return Ok(label(&text));
        }
        let start = self.at;
        while !self.done() && !self.starts(close) {
            self.at += 1;
        }
        if self.done() {
            return Err(invalid(format!("line {}: `{open}` in {} is not closed by `{close}`", self.line, snippet(self.statement))));
        }
        let text: String = self.chars.get(start..self.at).unwrap_or_default().iter().collect();
        self.at += close.chars().count();
        Ok(label(&text))
    }

    /// The shape after a node id, if any: `(text, shapeKind, roundness)`.
    fn shape(&mut self) -> Result<Option<(String, &'static str, Option<f64>)>> {
        const REFUSED: &[(&str, &str)] = &[
            ("(((", "a double circle `(((…)))` is not a shape the board draws"),
            ("[\\", "the shapes `[\\…\\]` and `[\\…/]` are not shapes the board draws"),
            (">", "the flag shape `>…]` is not a shape the board draws"),
            ("@{", "`@{ … }` shapes are not understood; use the bracket shapes"),
        ];
        for (prefix, why) in REFUSED {
            if self.starts(prefix) {
                return self.not_understood(why);
            }
        }
        // (open, close, shape, roundness), longest open first.
        const SHAPES: &[(&str, &str, &str, bool)] = &[
            ("((", "))", "ellipse", false),
            ("([", "])", "pill", false),
            ("[[", "]]", "predefinedProcess", false),
            ("[(", ")]", "cylinder", false),
            ("{{", "}}", "hexagon", false),
            ("(", ")", "rectangle", true),
            ("{", "}", "diamond", false),
        ];
        for (open, close, shape, rounded) in SHAPES {
            if self.starts(open) {
                self.at += open.chars().count();
                let text = self.text_until(close, open)?;
                return Ok(Some((text, shape, rounded.then_some(ROUNDED))));
            }
        }
        if self.starts("[/") {
            self.at += 2;
            // Up to `/]` (a parallelogram) or `\]` (a trapezoid), whichever comes first.
            let start = self.at;
            let quoted = {
                self.skip_spaces();
                self.peek(0) == Some('"')
            };
            if quoted {
                self.at += 1;
                while self.peek(0).is_some_and(|ch| ch != '"') {
                    self.at += 1;
                }
                if self.done() {
                    return Err(invalid(format!("line {}: a quote in {} is not closed", self.line, snippet(self.statement))));
                }
                self.at += 1;
            }
            while !self.done() && !self.starts("/]") && !self.starts("\\]") {
                self.at += 1;
            }
            if self.done() {
                return Err(invalid(format!("line {}: `[/` in {} is not closed by `/]` or `\\]`", self.line, snippet(self.statement))));
            }
            let shape = if self.starts("/]") { "parallelogram" } else { "trapezoid" };
            let raw: String = self.chars.get(start..self.at).unwrap_or_default().iter().collect();
            self.at += 2;
            let raw = raw.trim();
            let text = raw.strip_prefix('"').and_then(|inner| inner.strip_suffix('"')).unwrap_or(raw);
            return Ok(Some((label(text), shape, None)));
        }
        if self.starts("[") {
            self.at += 1;
            let text = self.text_until("]", "[")?;
            return Ok(Some((text, "rectangle", None)));
        }
        Ok(None)
    }

    /// A `:::name` class after a node, if one is here (skipped: styling); answers whether there was one.
    fn class_suffix(&mut self) -> Result<bool> {
        if !self.starts(":::") {
            return Ok(false);
        }
        self.at += 3;
        let start = self.at;
        while self.peek(0).is_some_and(|ch| id_char(ch) || ch == '-') {
            // Keep hyphens in class names, but leave an adjacent link for link() to read.
            if self.starts("-.") || (self.starts("--") && self.peek(2).is_some_and(|ch| matches!(ch, '-' | '>') || ch.is_whitespace())) {
                break;
            }
            self.at += 1;
        }
        if self.at == start {
            return self.not_understood("`:::` is followed by a class name");
        }
        Ok(true)
    }

    /// A link (`-->` and the others) with its label, if one starts here.
    fn link(&mut self) -> Result<Option<(EdgeLook, String)>> {
        if self.starts("~~~") {
            return self.not_understood("invisible links (`~~~`) are not understood");
        }
        let both = self.peek(0) == Some('<') && matches!(self.peek(1), Some('-' | '='));
        if both {
            self.at += 1;
        }
        let head = |ends_with_arrow: bool| if ends_with_arrow { Some("arrow") } else { None };
        let mut look = EdgeLook::default();
        let mut text = String::new();
        match self.peek(0) {
            Some('-') if self.peek(1) == Some('.') => {
                // Dotted: `-.->`, `-..-`, or a label `-. text .->`.
                look.dash = Some("dotted");
                self.at += 1;
                let dots = self.chars.get(self.at..).unwrap_or_default().iter().take_while(|ch| **ch == '.').count();
                if self.peek(dots) == Some('-') {
                    self.at += dots + 1;
                } else {
                    if !self.peek(1).is_some_and(char::is_whitespace) {
                        return self.not_understood("a dotted link is `-.->` or `-.-`; a label inside one is `-. text .->`");
                    }
                    self.at += 1;
                    let start = self.at;
                    while !self.done()
                        && !(self.starts(".-") && self.chars.get(self.at.saturating_sub(1)).is_some_and(|ch| ch.is_whitespace() || *ch == '.'))
                    {
                        self.at += 1;
                    }
                    if self.done() {
                        return Err(invalid(format!(
                            "line {}: the label opened with `-.` in {} is not closed by `.->` or `.-`",
                            self.line,
                            snippet(self.statement)
                        )));
                    }
                    text = label(&self.chars.get(start..self.at).unwrap_or_default().iter().collect::<String>());
                    self.at += 2;
                }
                let arrow = self.peek(0) == Some('>');
                if arrow {
                    self.at += 1;
                }
                look.end = head(arrow);
            }
            Some(stroke @ ('-' | '=')) => {
                let run = self.chars.get(self.at..).unwrap_or_default().iter().take_while(|ch| **ch == stroke).count();
                if run < 2 {
                    return Ok(None);
                }
                look.heavy = stroke == '=';
                self.at += run;
                let arrow = self.peek(0) == Some('>');
                if arrow {
                    self.at += 1;
                } else if run == 2 {
                    // `-- text -->` / `== text ==>`: a label between two parts of the link.
                    match self.peek(0) {
                        Some('o' | 'x') => return self.not_understood("circle and cross ends (`--o`, `--x`) are not understood"),
                        Some(ch) if !ch.is_whitespace() => {
                            return self.not_understood(&format!("a link is `{stroke}{stroke}>` or `{stroke}{stroke}{stroke}`; a label inside one is `{stroke}{stroke} text {stroke}{stroke}>`"));
                        }
                        _ => {}
                    }
                    let start = self.at;
                    let pair: String = [stroke, stroke].iter().collect();
                    while !self.done() && !(self.starts(&pair) && self.chars.get(self.at.saturating_sub(1)).is_some_and(|ch| ch.is_whitespace())) {
                        self.at += 1;
                    }
                    if self.done() {
                        return Err(invalid(format!(
                            "line {}: the label opened with `{pair}` in {} is not closed by `{pair}>` or `{pair}{stroke}`",
                            self.line,
                            snippet(self.statement)
                        )));
                    }
                    text = label(&self.chars.get(start..self.at).unwrap_or_default().iter().collect::<String>());
                    let close = self.chars.get(self.at..).unwrap_or_default().iter().take_while(|ch| **ch == stroke).count();
                    self.at += close;
                    let arrow = self.peek(0) == Some('>');
                    if arrow {
                        self.at += 1;
                    } else if close < 3 {
                        return self.not_understood(&format!("the label must be closed by `{pair}>` or `{pair}{stroke}`"));
                    }
                    look.end = head(arrow);
                    return self.finish_link(look, text, both);
                }
                look.end = head(arrow);
            }
            _ => {
                if both {
                    self.at -= 1;
                }
                return Ok(None);
            }
        }
        self.finish_link(look, text, both)
    }

    /// The rest of a link: the start arrow, a `|label|`.
    fn finish_link(&mut self, mut look: EdgeLook, mut text: String, both: bool) -> Result<Option<(EdgeLook, String)>> {
        if both {
            if look.end.is_none() {
                return self.not_understood("a link that starts with `<` must end with `>`");
            }
            look.start = Some("arrow");
        }
        if look.end.is_none() && matches!(self.peek(0), Some('o' | 'x')) && !self.peek(1).is_some_and(id_char) {
            return self.not_understood("circle and cross ends (`--o`, `--x`) are not understood");
        }
        self.skip_spaces();
        if self.peek(0) == Some('|') {
            if !text.is_empty() {
                return self.not_understood("a link has one label, not two");
            }
            self.at += 1;
            text = self.text_until("|", "|")?;
        }
        Ok(Some((look, text)))
    }
}

/// The parser's state across lines.
#[derive(Default)]
struct Parser {
    nodes: Vec<NodeSpec>,
    keys: BTreeMap<String, usize>,
    member: Vec<Option<usize>>,
    node_lines: Vec<usize>,
    edges: Vec<EdgeSpec>,
    groups: Vec<Group>,
    group_keys: BTreeMap<String, usize>,
    open: Vec<usize>,
    direction: Option<Direction>,
    /// The lines with styling that was skipped.
    ignored: std::collections::BTreeSet<usize>,
}

impl Parser {
    /// The node `key` (made when new), with `shape` when given; in the open subgraph when it has none.
    fn node(&mut self, key: &str, shape: Option<(String, &'static str, Option<f64>)>, line: usize) -> Result<usize> {
        if key.chars().count() > MAX_KEY {
            return Err(invalid(format!("line {line}: the node id {} is longer than {MAX_KEY} characters", snippet(key))));
        }
        if self.group_keys.contains_key(key) {
            return Err(invalid(format!("line {line}: `{key}` is a subgraph's id; an edge joins nodes, and a node needs an id of its own")));
        }
        if let Some((text, _, _)) = &shape
            && text.chars().count() > MAX_TEXT
        {
            return Err(invalid(format!("line {line}: the text of `{key}` is longer than {MAX_TEXT} characters")));
        }
        let index = match self.keys.get(key) {
            Some(index) => *index,
            None => {
                if self.nodes.len() >= MAX_NODES {
                    return Err(invalid(format!("line {line}: board.too-many-objects: the chart has more than {MAX_NODES} nodes")));
                }
                self.keys.insert(key.to_owned(), self.nodes.len());
                self.nodes.push(NodeSpec { key: key.to_owned(), text: key.to_owned(), shape: "rectangle".to_owned(), roundness: None });
                self.member.push(None);
                self.node_lines.push(line);
                self.nodes.len() - 1
            }
        };
        if let (Some((text, shape, roundness)), Some(node)) = (shape, self.nodes.get_mut(index)) {
            node.text = text;
            node.shape = shape.to_owned();
            node.roundness = roundness;
        }
        if let (Some(group), Some(slot)) = (self.open.last(), self.member.get_mut(index))
            && slot.is_none()
        {
            *slot = Some(*group);
        }
        Ok(index)
    }

    /// One `&` list of nodes.
    fn nodes_of(&mut self, cursor: &mut Cursor<'_>) -> Result<Vec<usize>> {
        let mut out = Vec::new();
        loop {
            cursor.skip_spaces();
            let Some(key) = cursor.id() else {
                return cursor.not_understood("a node id (letters, digits, `_`) is expected here");
            };
            if key == "end" {
                return cursor.not_understood("`end` closes a subgraph and cannot be a node id");
            }
            let shape = cursor.shape()?;
            if cursor.class_suffix()? {
                self.ignored.insert(cursor.line);
            }
            out.push(self.node(&key, shape, cursor.line)?);
            cursor.skip_spaces();
            if cursor.peek(0) == Some('&') {
                cursor.at += 1;
                continue;
            }
            return Ok(out);
        }
    }

    fn statement(&mut self, statement: &str, line: usize) -> Result<()> {
        let first = statement.split_whitespace().next().unwrap_or_default();
        if IGNORED_WORDS.contains(&first) {
            self.ignored.insert(line);
            return Ok(());
        }
        if let Some((_, what)) = REFUSED_WORDS.iter().find(|(word, _)| *word == first || first.starts_with(&format!("{word}:"))) {
            return Err(invalid(format!(
                "line {line}: `{first}` ({what}) is not understood; diagram.import reads the chart's nodes, edges and subgraphs only"
            )));
        }
        if first == "subgraph" {
            return self.subgraph(statement.get("subgraph".len()..).unwrap_or_default().trim(), line);
        }
        if statement == "end" {
            return match self.open.pop() {
                Some(_) => Ok(()),
                None => Err(invalid(format!("line {line}: `end` closes no subgraph"))),
            };
        }
        if first == "direction" {
            let words: Vec<&str> = statement.split_whitespace().collect();
            let Some(chosen) = words.get(1).and_then(|word| direction(word)).filter(|_| words.len() == 2) else {
                return Err(invalid(format!("line {line}: {} is not understood: `direction` takes TB, TD, BT, LR or RL", snippet(statement))));
            };
            match self.open.last().and_then(|group| self.groups.get_mut(*group)) {
                Some(group) => group.direction = Some(chosen),
                None => self.direction = Some(chosen),
            }
            return Ok(());
        }
        let mut cursor = Cursor { chars: statement.chars().collect(), at: 0, line, statement };
        let mut from = self.nodes_of(&mut cursor)?;
        loop {
            cursor.skip_spaces();
            if cursor.done() {
                return Ok(());
            }
            let Some((look, text)) = cursor.link()? else {
                return cursor.not_understood("an edge (`-->`, `---`, `-.->`, `==>`) or the end of the statement is expected here");
            };
            if text.chars().count() > MAX_TEXT {
                return Err(invalid(format!("line {line}: an edge label is longer than {MAX_TEXT} characters")));
            }
            cursor.skip_spaces();
            if cursor.done() {
                return Err(invalid(format!("line {line}: an edge points to no node")));
            }
            let to = self.nodes_of(&mut cursor)?;
            for a in &from {
                for b in &to {
                    if self.edges.len() >= MAX_EDGES {
                        return Err(invalid(format!("line {line}: board.too-many-objects: the chart has more than {MAX_EDGES} edges")));
                    }
                    self.edges.push(EdgeSpec { from: *a, to: *b, text: text.clone(), look });
                }
            }
            from = to;
        }
    }

    fn subgraph(&mut self, rest: &str, line: usize) -> Result<()> {
        if self.open.len() >= MAX_GROUP_DEPTH {
            return Err(invalid(format!("line {line}: subgraphs nest deeper than {MAX_GROUP_DEPTH} levels")));
        }
        if self.groups.len() >= MAX_GROUPS {
            return Err(invalid(format!("line {line}: the chart has more than {MAX_GROUPS} subgraphs")));
        }
        if rest.is_empty() {
            return Err(invalid(format!("line {line}: `subgraph` needs an id or a title")));
        }
        let (key, title) = if let Some(quoted) = rest.strip_prefix('"') {
            let title = quoted.strip_suffix('"').filter(|inner| !inner.contains('"')).ok_or_else(|| {
                invalid(format!("line {line}: {} is not understood: a quoted subgraph title is the whole rest of the line", snippet(rest)))
            })?;
            (title.to_owned(), label(title))
        } else {
            let mut cursor = Cursor { chars: rest.chars().collect(), at: 0, line, statement: rest };
            let id = cursor.id();
            cursor.skip_spaces();
            match (id, cursor.peek(0)) {
                (Some(id), None) => (id.clone(), id),
                (Some(id), Some('[')) => {
                    cursor.at += 1;
                    let title = cursor.text_until("]", "[")?;
                    cursor.skip_spaces();
                    if !cursor.done() {
                        return cursor.not_understood("nothing may follow a subgraph's `[title]`");
                    }
                    (id, title)
                }
                _ => (rest.to_owned(), label(rest)),
            }
        };
        if key.chars().count() > MAX_KEY || title.chars().count() > MAX_TEXT {
            return Err(invalid(format!("line {line}: the subgraph's id or title is too long")));
        }
        if self.group_keys.contains_key(&key) {
            return Err(invalid(format!("line {line}: a subgraph `{key}` is already defined")));
        }
        if self.keys.contains_key(&key) {
            return Err(invalid(format!("line {line}: `{key}` is a node's id; a subgraph needs an id of its own")));
        }
        self.group_keys.insert(key.clone(), self.groups.len());
        self.groups.push(Group { key, title, parent: self.open.last().copied(), direction: None, line });
        self.open.push(self.groups.len() - 1);
        Ok(())
    }
}

/// Reads a Mermaid flowchart (see the module's notes). Typed errors name the line.
pub fn parse(text: &str) -> Result<Flow> {
    let mut parser = Parser::default();
    let mut header = false;
    for (index, raw) in text.split('\n').enumerate() {
        let line = index.saturating_add(1);
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with("%%") {
            continue;
        }
        let mut parts = statements(trimmed).into_iter();
        if !header {
            let first = parts.next().unwrap_or_default().trim();
            let words: Vec<&str> = first.split_whitespace().collect();
            let kind = words.first().copied().unwrap_or_default();
            if kind != "flowchart" && kind != "graph" {
                let what =
                    if OTHER_TYPES.contains(&kind) { format!("`{kind}` is not understood") } else { format!("{} is not understood", snippet(first)) };
                return Err(invalid(format!(
                    "line {line}: {what}: diagram.import reads Mermaid flowcharts only, which start with `flowchart` or `graph`"
                )));
            }
            match words.as_slice() {
                [_] => {}
                [_, chosen] => {
                    parser.direction =
                        Some(direction(chosen).ok_or_else(|| {
                            invalid(format!("line {line}: the direction `{chosen}` is not understood: it is TB, TD, BT, LR or RL"))
                        })?);
                }
                _ => return Err(invalid(format!("line {line}: {} is not understood: `{kind}` is followed by a direction only", snippet(first)))),
            }
            header = true;
        }
        for statement in parts {
            let statement = statement.trim();
            if !statement.is_empty() {
                parser.statement(statement, line)?;
            }
        }
    }
    if !header {
        return Err(invalid("the text holds no flowchart: a Mermaid flowchart starts with `flowchart` or `graph`"));
    }
    if let Some(group) = parser.open.last().and_then(|group| parser.groups.get(*group)) {
        return Err(invalid(format!("line {}: `subgraph {}` has no `end`", group.line, group.key)));
    }
    if parser.nodes.is_empty() {
        return Err(invalid("the flowchart has no node"));
    }
    Ok(Flow {
        spec: Spec { nodes: parser.nodes, edges: parser.edges, direction: parser.direction.unwrap_or(Direction::Down) },
        groups: parser.groups,
        member: parser.member,
        node_lines: parser.node_lines,
        ignored: parser.ignored.len(),
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;

    fn edges(flow: &Flow) -> Vec<(String, String, String)> {
        let key = |index: usize| flow.spec.nodes[index].key.clone();
        flow.spec.edges.iter().map(|edge| (key(edge.from), key(edge.to), edge.text.clone())).collect()
    }

    #[test]
    fn shapes_edges_labels_and_chains() {
        let flow = parse(
            "%% a comment\nflowchart LR\n  A[Start] --> B(Rounded) -->|yes| C{Ok?}\n  C -- no --> D((Circle)); D -.-> E([Pill])\n  E ==> F[[Sub]] --- G[(Data)]\n  G -. maybe .-> H{{Hex}} <--> I[/Lean/] === J[/Trap\\]\n  K & L --> M\n  N[\"a [quoted] text\"]\n",
        )
        .unwrap();
        assert_eq!(flow.spec.direction, Direction::Right);
        let shapes: Vec<(&str, &str)> = flow.spec.nodes.iter().map(|node| (node.key.as_str(), node.shape.as_str())).collect();
        assert_eq!(
            &shapes[..10],
            &[
                ("A", "rectangle"),
                ("B", "rectangle"),
                ("C", "diamond"),
                ("D", "ellipse"),
                ("E", "pill"),
                ("F", "predefinedProcess"),
                ("G", "cylinder"),
                ("H", "hexagon"),
                ("I", "parallelogram"),
                ("J", "trapezoid"),
            ]
        );
        assert_eq!(flow.spec.nodes[1].roundness, Some(ROUNDED));
        assert_eq!(flow.spec.nodes[13].text, "a [quoted] text");
        let found = edges(&flow);
        let pair = |a: &str, b: &str, t: &str| (a.to_owned(), b.to_owned(), t.to_owned());
        assert_eq!(
            found,
            vec![
                pair("A", "B", ""),
                pair("B", "C", "yes"),
                pair("C", "D", "no"),
                pair("D", "E", ""),
                pair("E", "F", ""),
                pair("F", "G", ""),
                pair("G", "H", "maybe"),
                pair("H", "I", ""),
                pair("I", "J", ""),
                pair("K", "M", ""),
                pair("L", "M", ""),
            ]
        );
        let looks: Vec<EdgeLook> = flow.spec.edges.iter().map(|edge| edge.look).collect();
        assert_eq!(looks[3].dash, Some("dotted"));
        assert!(looks[4].heavy && looks[4].end == Some("arrow"));
        assert_eq!(looks[5].end, None);
        assert_eq!((looks[7].start, looks[7].end), (Some("arrow"), Some("arrow")));
        assert!(looks[8].heavy && looks[8].end.is_none());
    }

    #[test]
    fn subgraphs() {
        let flow = parse("graph TD\nA --> B\nsubgraph one [First part]\n  direction LR\n  B --> C\n  subgraph inner\n    D\n  end\nend\nsubgraph \"Two words\"\n  E\nend\nC --> E").unwrap();
        assert_eq!(flow.groups.len(), 3);
        assert_eq!(
            (flow.groups[0].key.as_str(), flow.groups[0].title.as_str(), flow.groups[0].direction),
            ("one", "First part", Some(Direction::Right))
        );
        assert_eq!(flow.groups[1].parent, Some(0));
        assert_eq!(flow.groups[2].title, "Two words");
        // A at the top; B named at the top first, then in `one`: in `one`.
        assert_eq!(flow.member, vec![None, Some(0), Some(0), Some(1), Some(2)]);
    }

    #[test]
    fn text_codes() {
        assert_eq!(label(" a<br/>b #quot;c#quot; #35; #amp; <x "), "a\nb \"c\" # & <x");
    }

    #[test]
    fn refusals_name_the_line_and_what() {
        let cases = [
            ("sequenceDiagram\nA->>B: hi", "line 1", "sequenceDiagram"),
            ("graph\nclick A callback", "line 2", "click"),
            ("graph\nA::: --> B", "line 2", "class name"),
            ("graph\nA>flag] --> B", "line 2", "flag"),
            ("graph\nA --o B", "line 2", "circle"),
            ("graph\nA ~~~ B", "line 2", "invisible"),
            ("graph\nA[open --> B", "line 2", "not closed"),
            ("graph\nend", "line 2", "closes no subgraph"),
            ("graph\nsubgraph S\nA", "line 2", "has no `end`"),
            ("graph\nsubgraph S\nA\nend\nB --> S", "line 5", "subgraph"),
            ("graph XY", "line 1", "direction"),
            ("graph\nA --> ", "line 2", "no node"),
            ("graph\nA ->> B", "line 2", "not understood"),
            ("graph\nA@{ shape: rect }", "line 2", "@{"),
            ("", "", "no flowchart"),
            ("graph TD", "", "no node"),
        ];
        for (text, line, what) in cases {
            let error = parse(text).unwrap_err().to_string();
            assert!(error.starts_with("invalid-params: ") && error.contains(line) && error.contains(what), "{text:?}: {error}");
        }
    }

    #[test]
    fn styling_is_ignored_and_counted() {
        let flow = parse(
            "flowchart TD\n  A[Start]:::warm --> B:::cold\n  classDef warm fill:#f96\n  style A fill:#f9f,stroke:#333\n  linkStyle 0 stroke:red\n  class A,B cold\n  B --> C; style C color:blue\n",
        )
        .unwrap();
        let keys: Vec<(&str, &str)> = flow.spec.nodes.iter().map(|node| (node.key.as_str(), node.text.as_str())).collect();
        assert_eq!(keys, vec![("A", "Start"), ("B", "B"), ("C", "C")]);
        assert_eq!(edges(&flow).len(), 2);
        // Lines 2 (two suffixes), 3, 4, 5, 6 and 7 (a statement after another on the line).
        assert_eq!(flow.ignored, 6);
        assert_eq!(parse("graph\nA --> B").unwrap().ignored, 0);
    }

    #[test]
    fn limits() {
        let many: String = std::iter::once("graph\n".to_owned()).chain((0..501).map(|n| format!("n{n}\n"))).collect();
        assert!(parse(&many).unwrap_err().to_string().contains("too-many-objects"));
        let left: Vec<String> = (0..40).map(|n| format!("a{n}")).collect();
        let right: Vec<String> = (0..40).map(|n| format!("b{n}")).collect();
        let product = format!("graph\n{} --> {}", left.join(" & "), right.join(" & "));
        assert!(parse(&product).unwrap_err().to_string().contains("too-many-objects"));
        let deep: String = std::iter::once("graph\n".to_owned()).chain((0..10).map(|n| format!("subgraph s{n}\n"))).collect();
        assert!(parse(&deep).unwrap_err().to_string().contains("deeper"));
    }
}

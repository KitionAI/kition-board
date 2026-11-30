//! The Markdown outline `diagram.import` reads (format `outline`): headings and nested list items become one mind map.
//!
//! **What it understands.** Each line that is not blank is one of:
//!
//! - a heading: one to six `#`, a space, the text (closing `#`s are dropped);
//! - a list item: any indentation (spaces; a tab counts to the next multiple of 4 columns), a
//!   marker (`-`, `*`, `+`, or a number of at most 9 digits followed by `.` or `)`), a space, the
//!   text.
//!
//! Anything else (a paragraph, a quote, a code fence, a table, a rule) is refused with its line
//! number: the outline never guesses where such a line would go. A heading or item without text is
//! refused too. The text is kept as written (inline Markdown such as `**` stays in it).
//!
//! **The tree.** A heading goes under the nearest heading before it of a smaller level; a list item
//! goes under the nearest item before it that is indented less, else under the heading it follows.
//! The first heading is the root; when there is no heading, the first top-level item is the root.
//! Any other top-level entry (a second `#` heading, items before the first heading, further
//! top-level items) goes under the root, in the order written. Several top-level items and no
//! heading get a root of their own, [`OUTLINE_ROOT`] ("Outline").

use crate::diagram::{MAX_NODES, MAX_TEXT};
use crate::params::{Result, invalid};

/// The text of the root the outline gets when it has several top-level items and no heading.
pub const OUTLINE_ROOT: &str = "Outline";
/// The deepest an outline may nest.
pub const MAX_DEPTH: usize = 64;

/// One node of the outline: its text, its parent (an index into [`Tree::items`], always before it;
/// `None` for the root, the first) and the line it came from (0 for [`OUTLINE_ROOT`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub text: String,
    pub parent: Option<usize>,
    pub line: usize,
}

/// An outline as a tree: the root first, then every other node in the order written.
#[derive(Clone, Debug, PartialEq)]
pub struct Tree {
    pub items: Vec<Item>,
}

/// Where an entry sits: a heading by its level, a list item by its indentation. An entry goes under
/// the nearest entry before it whose place is smaller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    Heading(usize),
    Item(usize),
}

/// A line shortened for an error message.
pub(crate) fn snippet(text: &str) -> String {
    let short: String = text.chars().filter(|ch| !ch.is_control()).take(40).collect();
    if text.chars().count() > 40 { format!("`{short}…`") } else { format!("`{short}`") }
}

/// The columns of `line`'s indentation and the rest of it.
fn indentation(line: &str) -> (usize, &str) {
    let mut columns = 0usize;
    for (at, ch) in line.char_indices() {
        match ch {
            ' ' => columns = columns.saturating_add(1),
            '\t' => columns = columns.saturating_add(4 - columns % 4),
            _ => return (columns, line.get(at..).unwrap_or_default()),
        }
    }
    (columns, "")
}

/// Whether `rest` is empty or starts with a space or a tab (what follows a marker).
fn spaced(rest: &str) -> bool {
    rest.is_empty() || rest.starts_with(' ') || rest.starts_with('\t')
}

/// A heading's level and text, when `rest` is a heading.
fn heading(rest: &str) -> Option<(usize, &str)> {
    let level = rest.chars().take_while(|ch| *ch == '#').count();
    let after = rest.get(level..)?;
    if !(1..=6).contains(&level) || !spaced(after) {
        return None;
    }
    let text = after.trim();
    // A closing sequence of `#` (after a space, or all of it) is not part of the text.
    let stripped = text.trim_end_matches('#');
    let text = if stripped.is_empty() || stripped.ends_with(' ') || stripped.ends_with('\t') { stripped.trim_end() } else { text };
    Some((level, text))
}

/// A list item's text, when `rest` is a list item.
fn item(rest: &str) -> Option<&str> {
    if let Some(after) = rest.strip_prefix(['-', '*', '+']) {
        return spaced(after).then(|| after.trim());
    }
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    if !(1..=9).contains(&digits) {
        return None;
    }
    let after = rest.get(digits..)?.strip_prefix(['.', ')'])?;
    spaced(after).then(|| after.trim())
}

/// Reads an outline (see the module's notes). Typed errors name the line.
pub fn parse(text: &str) -> Result<Tree> {
    let mut entries: Vec<(Place, String, usize)> = Vec::new();
    for (index, raw) in text.split('\n').enumerate() {
        let line = index.saturating_add(1);
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        if raw.trim().is_empty() {
            continue;
        }
        let (columns, rest) = indentation(raw);
        let (place, words, what) = if let Some((level, words)) = heading(rest) {
            (Place::Heading(level), words, "heading")
        } else if let Some(words) = item(rest) {
            (Place::Item(columns), words, "list item")
        } else {
            return Err(invalid(format!(
                "line {line}: {} is neither a heading (`#` and a space) nor a list item (`-`, `*`, `+` or `1.`, and a space); an outline holds only those",
                snippet(rest)
            )));
        };
        if words.is_empty() {
            return Err(invalid(format!("line {line}: the {what} has no text")));
        }
        if words.chars().count() > MAX_TEXT {
            return Err(invalid(format!("line {line}: the {what} is longer than {MAX_TEXT} characters")));
        }
        if entries.len() >= MAX_NODES {
            return Err(invalid(format!("line {line}: board.too-many-objects: the outline has more than {MAX_NODES} headings and items")));
        }
        entries.push((place, words.to_owned(), line));
    }
    if entries.is_empty() {
        return Err(invalid("the outline has no heading or list item"));
    }
    // Each entry's parent, by the places before it.
    let mut parents: Vec<Option<usize>> = Vec::with_capacity(entries.len());
    let mut open: Vec<(Place, usize)> = Vec::new();
    for (at, (place, _, line)) in entries.iter().enumerate() {
        while open.last().is_some_and(|(above, _)| above >= place) {
            open.pop();
        }
        parents.push(open.last().map(|(_, index)| *index));
        open.push((*place, at));
        if open.len() > MAX_DEPTH {
            return Err(invalid(format!("line {line}: the outline nests deeper than {MAX_DEPTH} levels")));
        }
    }
    let tops: Vec<usize> = parents.iter().enumerate().filter(|(_, parent)| parent.is_none()).map(|(at, _)| at).collect();
    let first_heading = entries.iter().position(|(place, _, _)| matches!(place, Place::Heading(_)));
    // The root: the only top-level entry, else the first heading, else one of the outline's own.
    let root = match (tops.as_slice(), first_heading) {
        ([only], _) => Some(*only),
        (_, Some(heading)) => Some(heading),
        _ => None,
    };
    let mut items = Vec::with_capacity(entries.len().saturating_add(1));
    // An entry's index in `items`: the root first, then the others in the order written.
    let mut slot: Vec<usize> = vec![0; entries.len()];
    match root {
        Some(root) => {
            let Some((_, words, line)) = entries.get(root) else { return Err(invalid("the outline has no root")) };
            items.push(Item { text: words.clone(), parent: None, line: *line });
            if let Some(place) = slot.get_mut(root) {
                *place = 0;
            }
        }
        None => items.push(Item { text: OUTLINE_ROOT.to_owned(), parent: None, line: 0 }),
    }
    for (at, (_, words, line)) in entries.iter().enumerate() {
        if Some(at) == root {
            continue;
        }
        let parent = match parents.get(at).copied().flatten() {
            Some(parent) => slot.get(parent).copied().unwrap_or(0),
            None => 0,
        };
        if let Some(place) = slot.get_mut(at) {
            *place = items.len();
        }
        items.push(Item { text: words.clone(), parent: Some(parent), line: *line });
    }
    if items.len() > MAX_NODES {
        return Err(invalid(format!("board.too-many-objects: the outline makes more than {MAX_NODES} nodes with the root it is given")));
    }
    Ok(Tree { items })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;

    fn shape(tree: &Tree) -> Vec<(String, Option<usize>)> {
        tree.items.iter().map(|item| (item.text.clone(), item.parent)).collect()
    }

    #[test]
    fn headings_and_nested_items() {
        let tree = parse("# Trip\n## Before\n- Passport\n  - Renew\n* Tickets\n## During\n1. Museum\n2) Food\n\t+ Noodles\n").unwrap();
        assert_eq!(
            shape(&tree),
            vec![
                ("Trip".into(), None),
                ("Before".into(), Some(0)),
                ("Passport".into(), Some(1)),
                ("Renew".into(), Some(2)),
                ("Tickets".into(), Some(1)),
                ("During".into(), Some(0)),
                ("Museum".into(), Some(5)),
                ("Food".into(), Some(5)),
                ("Noodles".into(), Some(7)),
            ]
        );
    }

    #[test]
    fn roots() {
        // Several top-level items and no heading: a root of its own.
        let tree = parse("- a\n- b\n  - c").unwrap();
        assert_eq!(shape(&tree), vec![(OUTLINE_ROOT.into(), None), ("a".into(), Some(0)), ("b".into(), Some(0)), ("c".into(), Some(2))]);
        // The first heading is the root; what is not under it goes under it.
        let tree = parse("- before\n# Root ##\n- x\n# Second").unwrap();
        assert_eq!(shape(&tree), vec![("Root".into(), None), ("before".into(), Some(0)), ("x".into(), Some(0)), ("Second".into(), Some(0))]);
        // One top-level item is the root.
        let tree = parse("- only\n  - child").unwrap();
        assert_eq!(shape(&tree), vec![("only".into(), None), ("child".into(), Some(0))]);
    }

    #[test]
    fn refusals_name_the_line() {
        for (text, line) in
            [("# A\nplain words", "line 2"), ("# A\n-no space", "line 2"), ("#NoSpace", "line 1"), ("# A\n- ", "line 2"), ("\n\n```", "line 3")]
        {
            let error = parse(text).unwrap_err().to_string();
            assert!(error.starts_with("invalid-params: ") && error.contains(line), "{text:?}: {error}");
        }
        assert!(parse("").is_err());
        assert!(parse("   \n\t\n").is_err());
        let deep: String = (0..80).map(|level| format!("{}- x\n", "  ".repeat(level))).collect();
        assert!(parse(&deep).unwrap_err().to_string().contains("deeper"));
        let many: String = (0..501).map(|n| format!("- {n}\n")).collect();
        assert!(parse(&many).unwrap_err().to_string().contains("too-many-objects"));
    }
}

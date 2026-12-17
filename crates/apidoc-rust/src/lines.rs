//! Where doc comment lines are in the source: [`Item::docs_lines`].

use std::collections::HashMap;
use std::path::Path;

use lsdocs_apidoc::Item;

/// Sets `docs_lines` on `items` and their members, reading their files
/// (relative to `root`) once each.
pub(crate) fn set(items: &mut [Item], root: &Path) {
    let mut files: HashMap<String, Option<String>> = HashMap::new();
    for item in items {
        visit(item, root, &mut files);
    }
}

fn visit(item: &mut Item, root: &Path, files: &mut HashMap<String, Option<String>>) {
    if let (Some(docs), Some(location)) = (&item.docs, &item.location)
        && let Some(line) = location.line
    {
        let source = files
            .entry(location.file.clone())
            .or_insert_with(|| std::fs::read_to_string(root.join(&location.file)).ok());
        if let Some(source) = source {
            item.docs_lines = docs_lines(source, line, docs);
        }
    }
    for member in &mut item.members {
        visit(member, root, files);
    }
}

/// Where each line of `docs` starts in `source`, for docs rustdoc took
/// from the `///` comment right above line `line` (from 1; or starting
/// on it), or the `//!` comment starting on it (a module's). Every line
/// of `docs` must be the comment line with the common indentation
/// removed; empty otherwise (`#[doc]` attributes, rewritten links).
pub(crate) fn docs_lines(source: &str, line: u32, docs: &str) -> Vec<u32> {
    let lines: Vec<(usize, &str)> = source
        .split('\n')
        .scan(0, |at, l| {
            let start = *at;
            *at += l.len() + 1;
            Some((start, l.strip_suffix('\r').unwrap_or(l)))
        })
        .collect();
    let Some(first) = usize::try_from(line).ok().and_then(|l| l.checked_sub(1)) else {
        return Vec::new();
    };
    let block = comment(&lines, first, "///")
        .or_else(|| above(&lines, first))
        .or_else(|| comment(&lines, first, "//!"));
    let Some(block) = block else {
        return Vec::new();
    };
    // The text after each marker, and where it starts.
    let rests: Vec<(usize, &str)> = block
        .iter()
        .filter_map(|&(start, text, marker)| {
            let at = text.find(marker)? + marker.len();
            Some((start + at, &text[at..]))
        })
        .collect();
    let indent = rests
        .iter()
        .filter(|(_, r)| !r.trim().is_empty())
        .map(|(_, r)| r.len() - r.trim_start().len())
        .min()
        .unwrap_or(0);
    let wanted: Vec<&str> = docs.lines().collect();
    if wanted.len() != rests.len() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for ((start, rest), want) in rests.iter().zip(wanted) {
        let skip = indent.min(rest.len());
        if rest.get(skip..) != Some(want) {
            return Vec::new();
        }
        let Ok(offset) = u32::try_from(start + skip) else {
            return Vec::new();
        };
        out.push(offset);
    }
    out
}

/// The comment lines with `marker` from line index `first` down.
fn comment<'a>(
    lines: &[(usize, &'a str)],
    first: usize,
    marker: &'static str,
) -> Option<Vec<(usize, &'a str, &'static str)>> {
    let block: Vec<_> = lines
        .get(first..)?
        .iter()
        .take_while(|(_, l)| is_marked(l, marker))
        .map(|&(s, l)| (s, l, marker))
        .collect();
    (!block.is_empty()).then_some(block)
}

/// The `///` lines above line index `first`, past single-line attributes.
fn above<'a>(
    lines: &[(usize, &'a str)],
    first: usize,
) -> Option<Vec<(usize, &'a str, &'static str)>> {
    // A line past the end (the file changed after rustdoc ran).
    if first > lines.len() {
        return None;
    }
    let mut i = first;
    while i > 0 && lines[i - 1].1.trim_start().starts_with("#[") {
        i -= 1;
    }
    let end = i;
    while i > 0 && is_marked(lines[i - 1].1, "///") {
        i -= 1;
    }
    (i < end).then(|| lines[i..end].iter().map(|&(s, l)| (s, l, "///")).collect())
}

fn is_marked(line: &str, marker: &str) -> bool {
    let line = line.trim_start();
    // `////` is a plain comment.
    line.starts_with(marker) && !line[marker.len()..].starts_with('/')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(source: &str, line: u32, docs: &str) -> Vec<u32> {
        let found = docs_lines(source, line, docs);
        for (text, &at) in docs.lines().zip(&found) {
            let at = at as usize;
            assert_eq!(&source[at..at + text.len()], text);
        }
        found
    }

    #[test]
    fn docs_lines_point_at_docs_text() {
        let source = "//! The crate.\n//!\n//! More.\n\n/// Adds.\n///\n///     code\n#[inline]\npub fn add() {}\n\n    /// Indented.\r\n    pub x: u8,\n";
        assert_eq!(check(source, 1, "The crate.\n\nMore.").len(), 3);
        assert_eq!(check(source, 9, "Adds.\n\n    code"), [34, 43, 48]);
        assert_eq!(check(source, 12, "Indented.").len(), 1);
    }

    #[test]
    fn line_past_the_end_has_no_lines() {
        // The file changed after rustdoc ran.
        assert!(docs_lines("/// Hi.\nfn f() {}\n", 40, "Hi.").is_empty());
    }

    #[test]
    fn rewritten_docs_have_no_lines() {
        let source = "/// See [`Foo`].\npub fn f() {}\n";
        assert!(docs_lines(source, 2, "See [`Foo`](foo.md).").is_empty());
        assert!(docs_lines(source, 2, "Other.\n\nMore.").is_empty());
        assert!(docs_lines("#[doc = \"Hi.\"]\npub fn f() {}\n", 2, "Hi.").is_empty());
        assert!(docs_lines("//// Not docs.\npub fn f() {}\n", 2, "/ Not docs.").is_empty());
    }
}

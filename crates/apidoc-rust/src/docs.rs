//! rustdoc's Markdown, with its own constructs made nodes: intra-doc
//! links become role nodes (or link nodes for another crate's pages), and
//! fenced code blocks code blocks, without their hidden lines and Rust by
//! default. Each is a placeholder in the text ([`lsdocs_apidoc::placeholder`])
//! and a [`RecordedNode`] on the item; the rest of the Markdown is kept as
//! written.

use std::collections::HashMap;

use lsdocs_apidoc::docstring::{closes, fence};
use lsdocs_apidoc::{DocNode, DocSpan, RecordedNode, placeholder};

/// What an intra-doc link's destination stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Target {
    /// An item documented here (in any of the crates): a reference to it,
    /// by its path.
    Item(Vec<String>),
    /// A page elsewhere (another crate's rustdoc pages).
    Url(String),
    /// Known, but nowhere to link to (a private item): its text only.
    Text,
}

/// A run of the cleaned text and where it comes from in the original.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Segment {
    /// Bytes in the cleaned text.
    pub out: (usize, usize),
    /// Bytes in the original text.
    pub input: (usize, usize),
    /// Whether the run is copied (the same bytes), else it stands for the
    /// original run as a whole (a placeholder, rewritten text).
    pub same: bool,
}

/// A doc comment cleaned.
#[derive(Debug, Clone, Default)]
pub(crate) struct Cleaned {
    /// The text, with placeholders.
    pub text: String,
    /// Where its runs come from in the original; text added (blank lines
    /// around a block) is in none.
    pub segments: Vec<Segment>,
}

/// Cleans a doc comment, recording the nodes its placeholders stand for in
/// `nodes` (after those already there). `resolve` maps a link destination,
/// as written (a key of rustdoc's `links`), to what it stands for; `None`
/// if rustdoc did not resolve it (a URL, say), which leaves the link as
/// written.
pub(crate) fn clean(
    text: &str,
    nodes: &mut Vec<RecordedNode>,
    resolve: &dyn Fn(&str) -> Option<Target>,
) -> Cleaned {
    let lines: Vec<(usize, &str)> = text
        .split('\n')
        .scan(0, |at, line| {
            let start = *at;
            *at += line.len() + 1;
            Some((start, line))
        })
        .collect();
    // Link reference definitions whose destination rustdoc resolved go;
    // their labels map to the destinations.
    let mut definitions: HashMap<String, String> = HashMap::new();
    let mut dropped = vec![false; lines.len()];
    let mut open: Option<(char, usize)> = None;
    for (i, (_, line)) in lines.iter().enumerate() {
        match open {
            Some(o) => {
                if closes(o, line) {
                    open = None;
                }
            }
            None => {
                if let Some(f) = fence(line) {
                    open = Some(f);
                } else if let Some((label, dest)) = definition(line)
                    && resolve(dest).is_some()
                {
                    definitions.insert(label.to_lowercase(), dest.to_owned());
                    dropped[i] = true;
                }
            }
        }
    }
    let mut b = Builder {
        out: String::new(),
        segments: Vec::new(),
        nodes,
        last_blank: true,
        after_block: false,
    };
    let end_of = |i: usize| lines[i].0 + lines[i].1.len();
    let mut i = 0;
    while i < lines.len() {
        if dropped[i] {
            i += 1;
            continue;
        }
        if let Some(f) = fence(lines[i].1) {
            // The block, up to its closing fence (or the end).
            let (indent, info) = {
                let line = lines[i].1;
                let indent = &line[..line.len() - line.trim_start().len()];
                (indent, line.trim_start()[f.1..].trim())
            };
            let rust = is_rust(info);
            let mut j = i + 1;
            let mut code: Vec<String> = Vec::new();
            while j < lines.len() && !closes(f, lines[j].1) {
                let line = lines[j].1;
                let kept = if rust {
                    shown_line(line)
                } else {
                    Some(line.to_owned())
                };
                if let Some(kept) = kept {
                    let strip = line.len() - line.trim_start_matches(' ').len();
                    let strip = strip.min(indent.len());
                    code.push(kept[strip.min(kept.len())..].to_owned());
                }
                j += 1;
            }
            let last = j.min(lines.len() - 1);
            let input = (lines[i].0, end_of(last));
            let language = if rust {
                Some("rust".to_owned())
            } else {
                info.split([',', ' ', '\t'])
                    .find(|t| !t.is_empty())
                    .map(str::to_owned)
            };
            b.block(
                indent,
                DocNode::CodeBlock {
                    language,
                    code: code.join("\n"),
                },
                &text[input.0..input.1],
                input,
            );
            i = j + 1;
            continue;
        }
        // A run of prose: up to a fence or a dropped line.
        let mut j = i;
        while j < lines.len() && !dropped[j] && fence(lines[j].1).is_none() {
            j += 1;
        }
        let start = lines[i].0;
        b.begin(lines[i].1.trim().is_empty());
        links(
            &text[start..end_of(j - 1)],
            start,
            &definitions,
            resolve,
            &mut b,
        );
        b.last_blank = lines[j - 1].1.trim().is_empty();
        i = j;
    }
    // Dropped definitions can leave blank lines at the end.
    let kept = b.out.trim_end().len();
    b.out.truncate(kept);
    b.segments.retain_mut(|s| {
        if s.out.0 >= kept {
            return false;
        }
        if s.out.1 > kept {
            if !s.same {
                return false;
            }
            s.input.1 -= s.out.1 - kept;
            s.out.1 = kept;
        }
        true
    });
    Cleaned {
        text: b.out,
        segments: b.segments,
    }
}

/// The cleaned text and its segments, as it is built.
pub(crate) struct Builder<'n> {
    out: String,
    segments: Vec<Segment>,
    nodes: &'n mut Vec<RecordedNode>,
    /// Whether the last line written is blank (or there is none).
    last_blank: bool,
    /// Whether the last thing written is a block's placeholder.
    after_block: bool,
}

impl Builder<'_> {
    /// Starts a new line (the next of the output), a blank one after a
    /// block's placeholder if `blank` is not.
    fn begin(&mut self, blank: bool) {
        if self.out.is_empty() {
            return;
        }
        self.out.push('\n');
        if self.after_block && !blank {
            self.out.push('\n');
            self.last_blank = true;
        }
        self.after_block = false;
    }

    /// Copies `text`, which starts at `at` in the original.
    fn copy(&mut self, text: &str, at: usize) {
        if text.is_empty() {
            return;
        }
        let start = self.out.len();
        self.out.push_str(text);
        self.segments.push(Segment {
            out: (start, self.out.len()),
            input: (at, at + text.len()),
            same: true,
        });
    }

    /// Writes `text` in place of the original run `input`.
    fn replace(&mut self, text: &str, input: (usize, usize)) {
        let start = self.out.len();
        self.out.push_str(text);
        self.segments.push(Segment {
            out: (start, self.out.len()),
            input,
            same: false,
        });
    }

    /// Records `node` and writes its placeholder in place of the original
    /// run `input`, which reads `original`.
    fn node(&mut self, node: DocNode, original: &str, input: (usize, usize)) {
        let token = placeholder(self.nodes.len());
        self.nodes.push(RecordedNode {
            node,
            original: original.to_owned(),
        });
        self.replace(&token, input);
    }

    /// A block node on lines of its own.
    fn block(&mut self, indent: &str, node: DocNode, original: &str, input: (usize, usize)) {
        self.begin(false);
        if !self.last_blank && !self.out.is_empty() {
            self.out.push('\n');
        }
        self.out.push_str(indent);
        self.node(node, original, input);
        self.last_blank = false;
        self.after_block = true;
    }
}

/// Records the block `node` for a note added to a doc comment (written
/// by the plugin, as the re-export note is), and returns its placeholder.
pub(crate) fn note(nodes: &mut Vec<RecordedNode>, node: DocNode, original: &str) -> String {
    let token = placeholder(nodes.len());
    nodes.push(RecordedNode {
        node,
        original: original.to_owned(),
    });
    token
}

/// The docs map of a cleaned text: the `input` map (pairs of a run of the
/// original and the bytes of the source it was taken from, a line each)
/// carried over the segments. A run copied keeps the pairs it overlaps; a
/// run standing for another is one pair, from where the original run starts
/// to where it ends in the source (none if either is unmapped).
pub(crate) fn through(segments: &[Segment], input: &[DocSpan]) -> Vec<DocSpan> {
    let mut out = Vec::new();
    for segment in segments {
        let (from, to) = (to_u32(segment.input.0), to_u32(segment.input.1));
        let (start, end) = (to_u32(segment.out.0), to_u32(segment.out.1));
        if segment.same {
            for pair in input {
                let (a, b) = (from.max(pair.text[0]), to.min(pair.text[1]));
                if a < b {
                    out.push(DocSpan {
                        text: [start + (a - from), start + (b - from)],
                        source: [
                            pair.source[0] + (a - pair.text[0]),
                            pair.source[0] + (b - pair.text[0]),
                        ],
                    });
                }
            }
        } else {
            let first = input.iter().find(|p| p.text[0] <= from && from < p.text[1]);
            let last = input.iter().find(|p| p.text[0] < to && to <= p.text[1]);
            if let (Some(first), Some(last)) = (first, last) {
                out.push(DocSpan {
                    text: [start, end],
                    source: [
                        first.source[0] + (from - first.text[0]),
                        last.source[0] + (to - last.text[0]),
                    ],
                });
            }
        }
    }
    out
}

fn to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}
/// Whether a code block's info string makes it Rust, as rustdoc reads
/// it: no language, `rust`, or only rustdoc's attributes.
fn is_rust(info: &str) -> bool {
    info.split([',', ' ', '\t'])
        .filter(|t| !t.is_empty())
        .all(|t| {
            matches!(
                t,
                "rust"
                    | "ignore"
                    | "no_run"
                    | "should_panic"
                    | "compile_fail"
                    | "test_harness"
                    | "standalone_crate"
            ) || t.starts_with("edition")
                || t.starts_with("ignore-")
                || t.starts_with('{')
                || t.starts_with('E') && t.len() == 5 && t[1..].chars().all(|c| c.is_ascii_digit())
        })
}

/// A Rust code block's line as shown: rustdoc hides `# ` lines and `#`
/// alone, and shows `##` as `#`.
fn shown_line(line: &str) -> Option<String> {
    let trimmed = line.trim_start();
    let indent = &line[..line.len() - trimmed.len()];
    if trimmed == "#" || trimmed.starts_with("# ") || trimmed.starts_with("#\t") {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix("##") {
        return Some(format!("{indent}#{rest}"));
    }
    Some(line.to_owned())
}

/// `[label]: destination`, a link reference definition.
fn definition(line: &str) -> Option<(&str, &str)> {
    if line.len() - line.trim_start().len() > 3 {
        return None;
    }
    let rest = line.trim_start().strip_prefix('[')?;
    let (label, rest) = rest.split_once("]:")?;
    let dest = rest.split_whitespace().next()?;
    let dest = dest
        .strip_prefix('<')
        .and_then(|d| d.strip_suffix('>'))
        .unwrap_or(dest);
    (!label.is_empty()).then_some((label, dest))
}

/// Writes the links in a run of Markdown prose (which starts at `base` in
/// the original), the intra-doc ones as nodes.
fn links(
    text: &str,
    base: usize,
    definitions: &HashMap<String, String>,
    resolve: &dyn Fn(&str) -> Option<Target>,
    b: &mut Builder<'_>,
) {
    let bytes = text.as_bytes();
    // The start of what is copied as it is.
    let mut copied = 0;
    let mut i = 0;
    while i < text.len() {
        match bytes[i] {
            b'\\' => {
                let next = text[i + 1..].chars().next().map_or(0, char::len_utf8);
                i += 1 + next;
            }
            b'`' => i = code_span(text, i),
            b'[' if i == 0 || bytes[i - 1] != b'!' => match link(text, i, definitions, resolve) {
                Some((target, shown, end)) => {
                    b.copy(&text[copied..i], base + copied);
                    let input = (base + i, base + end);
                    let original = &text[i..end];
                    let plain = shown
                        .replace('`', "")
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ");
                    match target {
                        Target::Item(path) => b.node(
                            DocNode::Role {
                                domain: "rs".to_owned(),
                                role: "obj".to_owned(),
                                target: path.join("::"),
                                title: Some(plain),
                            },
                            original,
                            input,
                        ),
                        Target::Url(url) => b.node(
                            DocNode::Link {
                                url,
                                title: Some(plain),
                            },
                            original,
                            input,
                        ),
                        Target::Text => b.replace(shown.trim(), input),
                    }
                    copied = end;
                    i = end;
                }
                None => i += 1,
            },
            _ => i += text[i..].chars().next().map_or(1, char::len_utf8),
        }
    }
    b.copy(&text[copied..], base + copied);
}

/// The end of the code span starting at `start` (a backtick run), or of
/// the run itself if nothing closes it.
fn code_span(text: &str, start: usize) -> usize {
    let run = text[start..].bytes().take_while(|&b| b == b'`').count();
    let mut i = start + run;
    while let Some(found) = text[i..].find('`') {
        let at = i + found;
        let len = text[at..].bytes().take_while(|&b| b == b'`').count();
        if len == run {
            return at + len;
        }
        i = at + len;
    }
    start + run
}

/// The end of a bracketed (or parenthesized) run starting at `start`,
/// after its closing character; code spans inside are skipped.
fn matching(text: &str, start: usize, open: u8, close: u8) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut i = start;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 1,
            b'`' if open == b'[' => {
                i = code_span(text, i);
                continue;
            }
            b if b == open => depth += 1,
            b if b == close => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// The link at `start` (a `[`): what it stands for, the text it shows and
/// where it ends; `None` if it is not an intra-doc link.
fn link(
    text: &str,
    start: usize,
    definitions: &HashMap<String, String>,
    resolve: &dyn Fn(&str) -> Option<Target>,
) -> Option<(Target, String, usize)> {
    let close = matching(text, start, b'[', b']')?;
    let inner = &text[start + 1..close - 1];
    let rest = &text[close..];
    let (dest, end) = if rest.starts_with('(') {
        let end = matching(text, close, b'(', b')')?;
        let dest = text[close + 1..end - 1].trim();
        let dest = dest
            .strip_prefix('<')
            .and_then(|d| d.strip_suffix('>'))
            .unwrap_or(dest);
        (dest.to_owned(), end)
    } else if rest.starts_with('[') {
        let end = matching(text, close, b'[', b']')?;
        let label = &text[close + 1..end - 1];
        let label = if label.is_empty() { inner } else { label };
        (
            definitions
                .get(&label.to_lowercase())
                .cloned()
                .unwrap_or_else(|| label.to_owned()),
            end,
        )
    } else {
        (
            definitions
                .get(&inner.to_lowercase())
                .cloned()
                .unwrap_or_else(|| inner.to_owned()),
            close,
        )
    };
    let target = resolve(&dest)?;
    Some((target, inner.trim().to_owned(), end))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use lsdocs_apidoc::{DocSpan, placeholder};

    use super::*;

    fn resolve(dest: &str) -> Option<Target> {
        match dest.trim_matches('`') {
            "P" | "crate::P" => Some(Target::Item(vec!["k".into(), "P".into()])),
            "Vec" => Some(Target::Url("https://doc.test/Vec.html".into())),
            "Hidden" => Some(Target::Text),
            _ => None,
        }
    }

    fn role(target: &str, title: &str) -> DocNode {
        DocNode::Role {
            domain: "rs".into(),
            role: "obj".into(),
            target: target.into(),
            title: Some(title.into()),
        }
    }

    fn cleaned(text: &str) -> (Cleaned, Vec<RecordedNode>) {
        let mut nodes = Vec::new();
        let out = clean(text, &mut nodes, &resolve);
        (out, nodes)
    }

    #[test]
    fn links_become_role_and_link_nodes() {
        let text = "See [`P`], [the\npoint][P], [`P::x`](crate::P), [`Vec`], [`Hidden`],\n[q], `[P]`, ![P](P.png), [site](https://x.test) and [r].\n\n[q]: crate::P\n[r]: https://y.test";
        let (out, nodes) = cleaned(text);
        let t = placeholder;
        assert_eq!(
            out.text,
            format!(
                "See {}, {}, {}, {}, `Hidden`,\n{}, `[P]`, ![P](P.png), [site](https://x.test) and [r].\n\n[r]: https://y.test",
                t(0),
                t(1),
                t(2),
                t(3),
                t(4)
            )
        );
        let found: Vec<(DocNode, &str)> = nodes
            .iter()
            .map(|n| (n.node.clone(), n.original.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                (role("k::P", "P"), "[`P`]"),
                (role("k::P", "the point"), "[the\npoint][P]"),
                (role("k::P", "P::x"), "[`P::x`](crate::P)"),
                (
                    DocNode::Link {
                        url: "https://doc.test/Vec.html".into(),
                        title: Some("Vec".into())
                    },
                    "[`Vec`]"
                ),
                (role("k::P", "q"), "[q]"),
            ]
        );
    }

    #[test]
    fn rust_code_blocks_become_code_blocks() {
        let text = "Use it:\n\n```\n# use k::P;\nlet p = P::new();\n## not hidden\n#\n```\n\n```text\n# shown\n```\n\n~~~no_run,edition2021\n# hidden\n[P]\n~~~";
        let (out, nodes) = cleaned(text);
        let t = placeholder;
        assert_eq!(
            out.text,
            format!("Use it:\n\n{}\n\n{}\n\n{}", t(0), t(1), t(2))
        );
        let code = |language: &str, code: &str| DocNode::CodeBlock {
            language: Some(language.into()),
            code: code.into(),
        };
        assert_eq!(
            nodes[0].node,
            code("rust", "let p = P::new();\n# not hidden")
        );
        assert_eq!(nodes[1].node, code("text", "# shown"));
        assert_eq!(nodes[2].node, code("rust", "[P]"));
        assert!(nodes[0].original.starts_with("```\n# use k::P;"));
        assert!(nodes[0].original.ends_with("\n```"));
    }

    #[test]
    fn a_block_gets_blank_lines_around_its_token() {
        let (out, nodes) = cleaned("Text\n```\ncode\n```\nMore");
        assert_eq!(out.text, format!("Text\n\n{}\n\nMore", placeholder(0)));
        assert_eq!(nodes.len(), 1);
        // An unclosed fence runs to the end.
        let (out, nodes) = cleaned("```\nrun on");
        assert_eq!(out.text, placeholder(0));
        assert_eq!(
            nodes[0].node,
            DocNode::CodeBlock {
                language: Some("rust".into()),
                code: "run on".into()
            }
        );
    }

    #[test]
    fn spans_map_through_the_docs_map() {
        // "A [`P`] b.\nC", its lines at 100 and 200 in the file.
        let docs = "A [`P`] b.\nC";
        let (out, _) = cleaned(docs);
        let input = lsdocs_apidoc::docs_map_of_lines(docs, &[100, 200]);
        let token = placeholder(0).len() as u32;
        assert_eq!(
            through(&out.segments, &input),
            [
                DocSpan {
                    text: [0, 2],
                    source: [100, 102]
                },
                DocSpan {
                    text: [2, 2 + token],
                    source: [102, 107]
                },
                DocSpan {
                    text: [2 + token, 5 + token],
                    source: [107, 110]
                },
                DocSpan {
                    text: [6 + token, 7 + token],
                    source: [200, 201]
                },
            ]
        );
    }

    #[test]
    fn trailing_blank_lines_are_dropped_with_their_spans() {
        let (out, _) = cleaned("Hi.\n\n\n");
        assert_eq!(out.text, "Hi.");
        assert!(out.segments.iter().all(|s| s.out.1 <= 3));
    }
}

//! rustdoc's Markdown, with the one construct no Markdown parser knows
//! made nodes: intra-doc links become role nodes (or link nodes for
//! another crate's pages). Each is a placeholder in the text
//! ([`lsdocs_apidoc::placeholder`]) and a [`RecordedNode`] on the item; the
//! rest of the Markdown is kept as written, for its parser. The code
//! blocks the parser makes are Rust by default ([`code_block`]).

use std::collections::HashMap;

use lsdocs_apidoc::docstring::{closes, fence, leaves_item, list_content};
use lsdocs_apidoc::{DocNode, DocSpan, RecordedNode, placeholder};
use lsdocs_plugin_sdk::doctree::CodeBlock;

/// What an intra-doc link's destination stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Target {
    /// An item documented here (in any of the crates): a reference to it,
    /// by its path and the role for its kind.
    Item(Vec<String>, &'static str),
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
    /// Where its runs come from in the original.
    pub segments: Vec<Segment>,
}

/// Cleans a doc comment, recording the nodes its placeholders stand for in
/// `nodes` (after those already there). `resolve` maps a link destination,
/// as written (a key of rustdoc's `links`), to what it stands for; `None`
/// if rustdoc did not resolve it (a URL, say), which leaves the link as
/// written. Code blocks are copied; a fence holding a directive
/// (```` ```{seealso} ````) is not one, and its content is prose.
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
    let kinds = line_kinds(&lines);
    // Link reference definitions whose destination rustdoc resolved go;
    // their labels map to the destinations.
    let mut definitions: HashMap<String, String> = HashMap::new();
    let mut dropped = vec![false; lines.len()];
    for (i, (_, line)) in lines.iter().enumerate() {
        if kinds[i] == Line::Prose
            && let Some((label, dest)) = definition(line)
            && resolve(dest).is_some()
        {
            definitions.insert(label.to_lowercase(), dest.to_owned());
            dropped[i] = true;
        }
    }
    let mut b = Builder {
        out: String::new(),
        segments: Vec::new(),
        nodes,
    };
    let mut first = true;
    let mut i = 0;
    while i < lines.len() {
        if dropped[i] {
            i += 1;
            continue;
        }
        if !first {
            b.out.push('\n');
        }
        first = false;
        // A run of prose is read whole: a link may span lines.
        let mut j = i + 1;
        if kinds[i] == Line::Prose {
            while j < lines.len() && !dropped[j] && kinds[j] == Line::Prose {
                j += 1;
            }
        }
        let (start, last) = (lines[i].0, lines[j - 1]);
        let run = &text[start..last.0 + last.1.len()];
        // What is copied before the prose: all of a code block's line, and
        // the fence of a directive.
        let prose = match kinds[i] {
            Line::Prose => 0,
            Line::Code => run.len(),
            Line::Directive => {
                let fence = run[list_content(run)..].trim_start();
                run.len() - fence.trim_start_matches(['`', '~']).len()
            }
        };
        b.copy(&run[..prose], start);
        links(&run[prose..], start + prose, &definitions, resolve, &mut b);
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

/// What a line of Markdown is to [`clean`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    Prose,
    /// The opening fence of a directive.
    Directive,
    /// In a fenced code block, its fences included, or a directive's
    /// closing fence.
    Code,
}

/// The directives whose content is code.
const CODE_DIRECTIVES: [&str; 5] = [
    "code-block",
    "code",
    "code-cell",
    "sourcecode",
    "literalinclude",
];

/// A fence that opened a block: its character and length, and where on its
/// line the content of the list item starting there begins (0 if none
/// does).
type Opened = ((char, usize), usize);

/// Whether `line` closes the block `open` opened. In a list item, the
/// closing fence is indented as the item's content is.
fn closes_block((fence, content): Opened, line: &str) -> bool {
    let indent = line.len() - line.trim_start_matches(' ').len();
    closes(fence, &line[indent.min(content)..])
}

fn line_kinds(lines: &[(usize, &str)]) -> Vec<Line> {
    // The directives open around the line, and the code block it is in.
    let mut directives: Vec<Opened> = Vec::new();
    let mut code: Option<Opened> = None;
    lines
        .iter()
        .map(|&(_, line)| {
            // The end of a list item ends the blocks that started it, and
            // what is in them.
            if let Some(at) = directives.iter().position(|o| leaves_item(o.1, line)) {
                directives.truncate(at);
                code = None;
            }
            if code.is_some_and(|open| leaves_item(open.1, line)) {
                code = None;
            }
            if let Some(open) = code {
                if closes_block(open, line) {
                    code = None;
                }
                return Line::Code;
            }
            if let Some(at) = directives
                .iter()
                .rposition(|&open| closes_block(open, line))
            {
                directives.truncate(at);
                return Line::Code;
            }
            let content = list_content(line);
            let Some(open) = fence(&line[content..]) else {
                return Line::Prose;
            };
            let info = line[content..].trim_start()[open.1..].trim_start();
            let open = (open, content);
            let directive = info
                .strip_prefix('{')
                .and_then(|rest| rest.split('}').next())
                .is_some_and(|name| !CODE_DIRECTIVES.contains(&name.trim()));
            if directive {
                directives.push(open);
                return Line::Directive;
            }
            code = Some(open);
            Line::Code
        })
        .collect()
}

/// The cleaned text and its segments, as it is built.
pub(crate) struct Builder<'n> {
    out: String,
    segments: Vec<Segment>,
    nodes: &'n mut Vec<RecordedNode>,
}

impl Builder<'_> {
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

/// Makes a code block Rust, without its hidden lines, if it is what
/// rustdoc takes for Rust.
pub(crate) fn code_block(block: &mut CodeBlock) {
    let info = [block.language.as_deref(), block.info.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    if !is_rust(&without_comments(&info)) {
        return;
    }
    block.language = Some("rust".to_owned());
    block.info = None;
    block.value = block
        .value
        .split('\n')
        .filter_map(shown_line)
        .collect::<Vec<_>>()
        .join("\n");
}

/// A code block's info string without its comments, which rustdoc allows in
/// parentheses: `ignore (needs a network)`.
fn without_comments(info: &str) -> String {
    let mut out = String::new();
    let mut rest = info;
    while let Some((before, comment)) = rest.split_once('(') {
        out.push_str(before);
        out.push(' ');
        let Some((_, after)) = comment.split_once(')') else {
            return out;
        };
        rest = after;
    }
    out + rest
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
                        Target::Item(path, role) => b.node(
                            DocNode::Role {
                                domain: "rs".to_owned(),
                                role: role.to_owned(),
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
    use super::*;

    fn resolve(dest: &str) -> Option<Target> {
        match dest.trim_matches('`') {
            "P" | "crate::P" => Some(Target::Item(vec!["k".into(), "P".into()], "struct")),
            "Vec" => Some(Target::Url("https://doc.test/Vec.html".into())),
            "Hidden" => Some(Target::Text),
            _ => None,
        }
    }

    fn role(target: &str, title: &str) -> DocNode {
        DocNode::Role {
            domain: "rs".into(),
            role: "struct".into(),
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
    fn fences_and_headings_are_kept_as_written() {
        let text = "Use it:\n\n# Examples\n```no_run\n# use k::P;\nlet p = [P];\n```\n~~~text\n[P]: P\n~~~\n```{rs:auto-function} f\n:no-members:\n```\nMore\n\n    [`x`]";
        let (out, nodes) = cleaned(text);
        assert_eq!(out.text, text);
        assert!(nodes.is_empty(), "{nodes:?}");
        // An unclosed fence runs to the end.
        let text = "```\n[P]\n\n[P]";
        assert_eq!(cleaned(text).0.text, text);
    }

    #[test]
    fn links_in_directive_fences() {
        let text = "~~~~{note} On [`P`]\nSee [`P`].\n\n```\n[`P`]\n```\n\nAnd [q].\n\n[q]: crate::P\n~~~~\n[`P`]\n```\n[`P`]\n```";
        let (out, nodes) = cleaned(text);
        let t = placeholder;
        assert_eq!(
            out.text,
            format!(
                "~~~~{{note}} On {}\nSee {}.\n\n```\n[`P`]\n```\n\nAnd {}.\n\n~~~~\n{}\n```\n[`P`]\n```",
                t(0),
                t(1),
                t(2),
                t(3)
            )
        );
        assert_eq!(nodes.len(), 4);
        // A directive holding code is code.
        for name in ["code-block", "code", "literalinclude"] {
            let text = format!("```{{{name}}} rust\n[`P`]\n[q]: crate::P\n```");
            assert_eq!(cleaned(&text).0.text, text);
        }
        // Without a closing fence for the inner block, the outer's is not
        // taken for it.
        let (_, nodes) = cleaned("```{note}\n~~~{tip}\n[P]\n~~~\n[P]\n```\n[P]");
        assert_eq!(nodes.len(), 3);
    }

    #[test]
    fn links_around_a_list_items_fences() {
        let t = placeholder;
        let text = "- ```text\n  [`P`]\n  ```\n\n[`P`]\n\n1. ~~~{note} On [`P`]\n   See [`P`].\n   ~~~\n\n- a\n\n  - ~~~\n    [`P`]\n    ~~~\n\n[`P`]";
        let (out, nodes) = cleaned(text);
        assert_eq!(nodes.len(), 4, "{}", out.text);
        assert_eq!(
            out.text,
            format!(
                "- ```text\n  [`P`]\n  ```\n\n{}\n\n1. ~~~{{note}} On {}\n   See {}.\n   ~~~\n\n- a\n\n  - ~~~\n    [`P`]\n    ~~~\n\n{}",
                t(0),
                t(1),
                t(2),
                t(3)
            )
        );
    }

    #[test]
    fn unclosed_blocks_end_with_their_list_item() {
        for block in ["- ```text\n  [`P`]", "- ```{note}\n  ~~~\n  [`P`]"] {
            let (out, nodes) = cleaned(&format!("{block}\n\n[`P`]\n\n```\n[`P`]\n```\n[`P`]"));
            assert_eq!(nodes.len(), 2, "{}", out.text);
        }
    }

    #[test]
    fn code_blocks_are_rust_without_hidden_lines() {
        let block = |language: Option<&str>, info: Option<&str>| {
            let mut block = CodeBlock {
                language: language.map(str::to_owned),
                info: info.map(str::to_owned),
                value: "# use k::P;\nlet p = P::new();\n## y\n#\n#[test]".to_owned(),
                ..CodeBlock::default()
            };
            code_block(&mut block);
            (block.language, block.info, block.value)
        };
        let rust = (
            Some("rust".to_owned()),
            None,
            "let p = P::new();\n# y\n#[test]".to_owned(),
        );
        assert_eq!(block(None, None), rust);
        assert_eq!(block(Some("no_run"), None), rust);
        assert_eq!(block(Some("rust,should_panic"), None), rust);
        assert_eq!(block(Some("rust"), Some("ignore edition2021")), rust);
        // Text in parentheses is a comment.
        assert_eq!(block(Some("ignore"), Some("(needs a network)")), rust);
        assert_eq!(block(Some("no_run,(needs"), Some("sh)")), rust);
        assert_eq!(
            block(Some("sh"), Some("(needs a network)")).0.unwrap(),
            "sh"
        );
        for other in ["text", "toml", "sh"] {
            let (language, _, value) = block(Some(other), None);
            assert_eq!(language.as_deref(), Some(other));
            assert!(value.starts_with("# use") && value.contains("## y"));
        }
        assert_eq!(
            block(Some("rust"), Some("title=\"x\"")).1.as_deref(),
            Some("title=\"x\"")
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

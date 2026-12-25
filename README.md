# lsdocs-apidoc-rust

Part of [lsdocs](https://github.com/lsdocs), a documentation processor
built on an LSP-style protocol, whose parsers, transformers and renderers
are plugins.

`crates/apidoc-rust` (`lsdocs-apidoc-rust`, builtin `apidoc-rust`):
documents Rust crates from rustdoc's JSON output, in the `rs` domain. It
runs `cargo rustdoc` with a nightly toolchain, since the JSON format is
unstable: the plugin names the one that writes the format it reads
(`NIGHTLY` in `src/lib.rs`, and `rustdoc-types` pinned to match). Install
it with `rustup toolchain install nightly-2026-11-14 --profile minimal`
(`nur test` runs this). Its tests run rustdoc on `tests/fixture`.

The plugin's settings and output are described in the lsdocs
documentation (https://lsdocs.github.io, "apidoc-rust").

## Groups

A line of its own in a doc comment tags the item with a group:

```rust
/// Converts to pixels.
///
/// :group: helpers
pub fn to_px(mm: f64) -> f64
```

`rs:auto-group` places the items of a group on a page. In a module's own
doc comment it places those among the module's members, so the comment can
lay them out under its headings; members it places are not listed again.
The setting `groups` gives items without a tag their groups, by pattern:

```toml
groups = { helpers = ["shapes::to_*"] }
```

## Options of the auto directives

```markdown
:::{rs:auto-struct} shapes::Square
:with-summary:
:dialect-preset: google
:::
```

- `:with-summary:` puts tables of the members, or of a group's items, before
  them: each name with a link and the first paragraph of its doc comment.
  With `:no-members:`, only the tables are shown.
- `:dialect-preset:` says how the doc comments shown are read, whatever the
  settings say: `plain`, `google`, `numpy`, `sphinx`, `doxygen` or `jsdoc`.
  `sphinx` is written in reStructuredText, `doxygen` and `jsdoc` in
  Markdown, and the others in the markup set.

The setting `auto_directive_defaults` gives them another default:

```toml
[auto_directive_defaults]
with-summary = true
dialect-preset = "google"
```

`:no-summary:` and `:with-members:` deviate from it on one directive.

## Generated pages

With the setting `pages`, the plugin makes the pages of the API:

```toml
crates = ["crates/geo"]

[pages]
root = "api"             # required: the directory of the pages
split = "class"          # a page per module (default), class or item
markup = "md"            # of the built-in templates, or "rst"
# templates = "templates"  # a directory of your own Jinja templates
exclude = ["geo::internal"]
```

The module `geo::shapes` is on `api/geo/shapes/index`, and with `split =
"class"` the struct `geo::shapes::Circle` on `api/geo/shapes/Circle`.

A template places items with the auto directives, `{{ auto(item) }}`; yours
are files named for what a page is about, such as `module.md.jinja`,
`class.md.jinja` or `item.md.jinja`. A pattern in `exclude` that fits a
module leaves out the pages below it too.

A page you write at the path of a generated one takes its place, and links
to an item go to the written page that places it.

## The executable

lsdocs has the plugin built in. The `lsdocs-apidoc-rust` executable is
the same plugin on its own, for a version other than the one built into
lsdocs: install it with `cargo binstall lsdocs-apidoc-rust`,
`pip install lsdocs-apidoc-rust` or
`npm install -g @lsdocs/apidoc-rust`, then use it in place of the
built-in with

```toml
[[plugins]]
name = "apidoc-rust"
command = ["lsdocs-apidoc-rust", "run-plugin"]
```

It has no commands; `--version` prints the plugin's version and protocol
version. At run time it needs what the built-in needs, and the release
builds do not bundle it: `cargo` and `rustup` on the PATH and the
nightly toolchain the plugin names (`rustup toolchain install
nightly-2026-11-14 --profile minimal`), or the `toolchain` setting's.

## Known limitations

- Problems lsdocs finds in doc comments point into the source file only
  for `///` and `//!` comments: docs from `#[doc = ...]` attributes, and
  of crates named by a `Cargo.toml` or a JSON file (whose items take their
  entry's path for the doc comment syntax), are reported without a place.
- A crate entry naming a `package` shares its path with the other entries
  of its workspace: the longest entry path holding a file sets its doc
  comment syntax, the first listed on a tie.
- rustdoc reads a directive fenced with backticks (```` ```{seealso} ````)
  as code: it warns of the `{seealso}`, and an intra-doc link inside is a
  reference only if the same link is also written outside. Write it with
  colons (`:::{seealso}`), which rustdoc reads as text. A role
  (`` {rs:struct}`Point` ``) works in both.
- So it reads a reStructuredText heading's `~~~` underline, and all after
  it: with `doc_format = "rst"`, underline with another character, or
  write roles.
- A re-export's note names what it re-exports as text, without a link to
  it.
- Progress counts the crates documented; cargo reports no total for the
  units it builds, so there is no percentage within a crate.
- The types and traits a signature names are links to where these crates
  document them. Those of other crates, the standard library's too, are
  links only if an inventory ext-ref reads has them, by the path of their
  definition (`core::option::Option`); others stay text.
- Links to unpublished crates go to docs.rs pages that do not exist
  yet.

//! First-party plugin documenting Rust crates, from rustdoc's JSON output.
//!
//! For each crate it runs `cargo +<toolchain> rustdoc --lib -- -Z
//! unstable-options --output-format json` (a nightly toolchain: the JSON
//! output is unstable) and reads what rustdoc wrote, with
//! [`rustdoc_types`] at its format version ([`rustdoc_types::FORMAT_VERSION`]).
//! Types, paths and re-exports are rustdoc's, so they are exact; building
//! the crate's documentation runs its build scripts and procedural macros,
//! as `cargo doc` does. Documents the crates with the API framework
//! (`lsdocs-apidoc-plugin`): it extracts and indexes the items, and serves
//! them to the `rs` domain's directives and roles. No page is generated:
//! pages place items with the auto directives.
//!
//! ```toml
//! [[plugins]]
//! name = "rust"
//! builtin = "apidoc-rust"
//! ```
//!
//! with its settings in `.config/lsdocs/rust/settings.toml`:
//!
//! ```toml
//! crates = ["../crates/my-crate", { path = "..", package = "other", features = ["x"] }]
//! ```
//!
//! - **Crates** (relative to the project directory): a crate's directory
//!   or `Cargo.toml`, or a JSON file rustdoc wrote; `{ path, package,
//!   features, all_features, no_default_features }` picks a package of a
//!   workspace and its features. An entry naming a package is a crate,
//!   even inside another crate's directory.
//! - **Doc comment syntax:** an entry may set `doc_format` and
//!   `doc_style` for the doc comments in the files under its path. An
//!   entry with only a `path` (and these), in a directory with no
//!   `Cargo.toml` inside a crate's directory, documents nothing: it only
//!   sets them for the files under it. Doc comments in files no entry
//!   path holds (a JSON file's, or code included from `OUT_DIR`) take
//!   their crate entry's values.
//! - **What is documented:** what rustdoc documents: the public items of
//!   public modules, and items re-exported from private ones (where they
//!   are re-exported, under that name). Re-exports of items documented
//!   elsewhere link to them. Structs, enums and unions list their fields
//!   or variants and their inherent methods, and the traits they
//!   implement; traits their items and implementors.
//! - **Doc comments** are Markdown by default (any `doc_format` works),
//!   parsed as any page is: a heading is a section where it is written,
//!   and a fenced directive a directive. An intra-doc link to an item
//!   documented by the plugin (in any of its crates) is a reference to it
//!   (an `rs:obj` role); one to another crate's item, a link to its
//!   rustdoc pages (the standard library's, or docs.rs). Fenced code
//!   blocks are Rust unless they say otherwise, without their hidden
//!   (`# `) lines, those written as `code-block` directives too. A
//!   re-export's note is a paragraph.
//! - **Groups:** `:group: name` on a line of its own in a doc comment puts
//!   the item in a group, which `rs:auto-group` places.
//! - **The `rs` domain:** a describe directive (`rs:struct`) and an
//!   auto directive (`rs:auto-struct`) for each of `module`, `struct`,
//!   `enum`, `variant`, `union`, `trait`, `function`, `method`, `field`,
//!   `constant`, `static`, `type-alias` and `macro`; `rs:module` with
//!   content is the scope of that content, without it the current module
//!   until the next. `rs:current-module` (alias `rs:currentmodule`) sets
//!   the current module without describing it. The roles are rustdoc's
//!   intra-doc link prefixes, taking what rustdoc's do: `rs:fn` and
//!   `rs:method` (functions and methods), `rs:mod`, `rs:struct`,
//!   `rs:enum`, `rs:union`, `rs:trait`, `rs:macro`, `rs:field`,
//!   `rs:variant`, `rs:static`, `rs:type` (type aliases, structs, enums,
//!   unions and traits), `rs:const` (constants), and `rs:obj` (anything).
//!   Every item is one of the constructs: derive and attribute macros are
//!   macros, trait aliases traits, extern types type aliases, and a
//!   re-export of an item documented elsewhere is what it re-exports
//!   (none for a primitive type).
//!
//! Settings: `crates` (required), `toolchain` (default [`NIGHTLY`], one
//! that writes the format this plugin reads; `""` runs cargo as found),
//! `target_dir` (cargo's own by default), and those of the framework
//! (`private`, `doc_format`, `doc_style`, `primary`, `groups`). The extraction is
//! cached in the plugin's stash, keyed on the nightly's version.

mod cargo;
mod docs;
mod extract;
mod lines;
#[cfg(test)]
mod tests;
mod types;

use std::path::Path;

use lsdocs_apidoc::{Item, ItemKind};
use lsdocs_apidoc_plugin::{
    Alias, Construct, DocFormats, Extracted, Language, RoleDecl, Run, ScopeKind, Vocabulary,
};
use lsdocs_plugin_sdk::Plugin;
use lsdocs_plugin_sdk::doctree::CodeBlock;
use lsdocs_plugin_sdk::protocol::{Diagnostic, Severity};
use serde_json::Value;

/// The nightly toolchain run by default: one whose rustdoc writes the
/// JSON format this plugin reads.
pub const NIGHTLY: &str = "nightly-2026-11-14";

/// The plugin, as registered with the host.
pub fn plugin() -> Plugin {
    lsdocs_apidoc_plugin::plugin(Rust, env!("CARGO_PKG_VERSION"))
}

/// Rust.
#[derive(Debug, Clone, Copy, Default)]
pub struct Rust;

impl Language for Rust {
    fn domain(&self) -> &str {
        "rs"
    }

    fn name(&self) -> &str {
        "Rust"
    }

    fn code_language(&self) -> &str {
        "rust"
    }

    fn separator(&self) -> &str {
        "::"
    }

    fn settings(&self) -> &[(&str, lsdocs_plugin_sdk::config::Kind)] {
        use lsdocs_plugin_sdk::config::Kind;
        &[
            ("crates", Kind::Array),
            ("toolchain", Kind::String),
            ("target_dir", Kind::String),
        ]
    }

    fn doc_format(&self) -> &str {
        "md"
    }

    fn code_block(&self, block: &mut CodeBlock) {
        docs::code_block(block);
    }

    fn entries_option(&self) -> &str {
        "crates"
    }

    fn cache_key(&self) -> String {
        // The toolchain the default setting runs: its rustc names the
        // nightly's exact build.
        let version = std::process::Command::new("rustc")
            .arg(format!("+{NIGHTLY}"))
            .arg("--version")
            .env_remove("RUSTUP_TOOLCHAIN")
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
            .unwrap_or_default();
        format!("{NIGHTLY} {version}")
    }

    fn extract(&self, options: &Value, root: &Path, run: &Run) -> Result<Extracted, String> {
        let entries: Vec<cargo::Entry> = match options.get("crates") {
            Some(crates) => serde_json::from_value(crates.clone()).map_err(|e| {
                format!(
                    "`crates` must be a list of paths or {{ path, package, features }} tables: {e}"
                )
            })?,
            None => return Err("the `crates` option is missing".into()),
        };
        let settings = cargo::Settings {
            toolchain: match options.get("toolchain") {
                Some(Value::String(t)) => t.clone(),
                Some(_) => return Err("`toolchain` must be a string".into()),
                None => NIGHTLY.to_owned(),
            },
            target_dir: match options.get("target_dir") {
                Some(Value::String(dir)) => Some(root.join(dir)),
                Some(_) => return Err("`target_dir` must be a string".into()),
                None => None,
            },
            private: options.get("private").and_then(Value::as_bool) == Some(true),
        };
        let mut files: Vec<String> = Vec::new();
        let mut diagnostics = Vec::new();
        let mut crates = Vec::new();
        // The entries' paths, as the framework reads them to resolve the
        // syntax of a file's doc comments.
        let held: Vec<String> = entries
            .iter()
            .map(|e| cargo::normalize(&e.crate_entry().path))
            .collect();
        let documenting = cargo::crates(&entries, root);
        let mut entry_paths = Vec::new();
        for (n, entry) in documenting.iter().enumerate() {
            if run.cancelled() {
                return Err(cargo::CANCELLED.to_owned());
            }
            run.progress(
                &format!("Documenting the Rust crate at {}", entry.path),
                u8::try_from(n * 100 / documenting.len()).ok(),
            );
            let documented = match cargo::document(
                entry,
                root,
                &settings,
                &|message, percentage| run.progress(message, percentage),
                &|| run.cancelled(),
            ) {
                Ok(d) => d,
                Err(message) if run.cancelled() => return Err(message),
                Err(message) => {
                    diagnostics.push(problem(message));
                    continue;
                }
            };
            files.extend(documented.files);
            let Some(mut extracted) = extract::extract(&documented.krate) else {
                diagnostics.push(problem(format!(
                    "{}: rustdoc's JSON has no root module",
                    entry.path
                )));
                continue;
            };
            if let Some(base) = &documented.base {
                // File names from the site directory.
                for file in &extracted.files {
                    files.push(cargo::normalize(&cargo::join(base, file)));
                }
                relocate(&mut extracted.root, base);
            }
            crates.push((documented.krate, extracted));
            entry_paths.push(cargo::normalize(&entry.path));
        }
        files.sort();
        files.dedup();
        let formats = DocFormats::read(options, self);
        // As `hold` ties the items to the entries.
        let fences = |n: usize, file: &str| {
            let is_held = held.iter().any(|path| cargo::inside(path, file));
            formats.of(if is_held { file } else { &entry_paths[n] }) != "rst"
        };
        let mut items = extract::finish(crates, root, &fences);
        for (item, entry) in items.iter_mut().zip(&entry_paths) {
            hold(item, &held, entry);
        }
        Ok(Extracted {
            items,
            files,
            diagnostics,
        })
    }

    fn vocabulary(&self) -> Vocabulary {
        use ItemKind::*;
        // Object types are the construct names (Sphinx has no Rust
        // domain), but for `type`, after the keyword.
        Vocabulary {
            constructs: vec![
                Construct::new("module", Module, "module").scope(ScopeKind::Names),
                Construct::new("struct", Struct, "struct"),
                Construct::new("enum", Enum, "enum"),
                Construct::new("variant", Variant, "variant"),
                Construct::new("union", Union, "union"),
                Construct::new("trait", Trait, "trait"),
                Construct::new("function", Function, "function"),
                Construct::new("method", Method, "method"),
                Construct::new("field", Field, "field"),
                Construct::new("constant", Constant, "constant"),
                Construct::new("static", Variable, "static"),
                Construct::new("type-alias", TypeAlias, "type"),
                Construct::new("macro", Macro, "macro"),
            ],
            scope_directive: Some("current-module".into()),
            // rustdoc's intra-doc link prefixes.
            roles: vec![
                RoleDecl::new("fn", &["function", "method"]),
                // `method@` is `fn@`: associated functions without `self`
                // are functions.
                RoleDecl::new("method", &["function", "method"]),
                RoleDecl::new("mod", &["module"]),
                RoleDecl::new("struct", &["struct"]),
                RoleDecl::new("enum", &["enum"]),
                RoleDecl::new("union", &["union"]),
                RoleDecl::new("trait", &["trait"]),
                RoleDecl::new("macro", &["macro"]),
                RoleDecl::new("field", &["field"]),
                RoleDecl::new("variant", &["variant"]),
                RoleDecl::new("static", &["static"]),
                // `type@`: anything in the type namespace.
                RoleDecl::new("type", &["type", "struct", "enum", "union", "trait"]),
                RoleDecl::new("const", &["constant"]),
                RoleDecl::new("obj", &[]),
            ],
            aliases: vec![Alias::directive("currentmodule", "current-module")],
            ..Vocabulary::default()
        }
    }
}

fn problem(message: String) -> Diagnostic {
    Diagnostic {
        severity: Severity::Error,
        message,
        code: Some("apidoc-rust".into()),
        ..Diagnostic::default()
    }
}

/// Gives the items whose file no entry path holds (a rustdoc JSON entry,
/// `include!` from `OUT_DIR`, a crate named by its `Cargo.toml`) the path of
/// their crate's entry, so they take its doc comment syntax. What it says
/// of where their docs are goes.
fn hold(item: &mut Item, held: &[String], entry: &str) {
    if let Some(location) = &mut item.location
        && !held.iter().any(|path| cargo::inside(path, &location.file))
    {
        location.file = entry.to_owned();
        location.line = None;
        item.docs_map.clear();
    }
    for member in &mut item.members {
        hold(member, held, entry);
    }
}

/// Makes items' file names relative to the site directory.
fn relocate(item: &mut Item, base: &str) {
    if let Some(location) = &mut item.location {
        location.file = cargo::normalize(&cargo::join(base, &location.file));
    }
    for member in &mut item.members {
        relocate(member, base);
    }
}

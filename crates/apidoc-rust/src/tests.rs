#![allow(clippy::unwrap_used, clippy::panic)]

//! These run rustdoc on `tests/fixture`, with the plugin's nightly
//! toolchain ([`crate::NIGHTLY`]), which must be installed.

use std::path::PathBuf;

use lsdocs_apidoc::{Item, ItemKind};
use lsdocs_apidoc_plugin::{Extracted, Language};
use lsdocs_plugin_sdk::doctree::{Node, plain_text};
use lsdocs_plugin_sdk::protocol::{InitializeParams, ProjectInfo};
use lsdocs_plugin_sdk::testing::{context_with_parsers, run};
use serde_json::{Value, json};

use super::{Rust, plugin};

/// The site directory of the tests: the plugin's directory, so the
/// fixture crate is `tests/fixture`.
fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A target directory for the fixture (kept between runs).
fn target_dir() -> String {
    std::env::temp_dir()
        .join("lsdocs-apidoc-rust-fixture")
        .to_string_lossy()
        .into_owned()
}

fn with_target(mut options: Value) -> Value {
    options["target_dir"] = json!(target_dir());
    options
}

fn extract(options: Value) -> Extracted {
    Rust.extract(&with_target(options), &root()).unwrap()
}

fn find<'a>(items: &'a [Item], path: &str) -> &'a Item {
    items
        .iter()
        .flat_map(Item::walk)
        .find(|i| i.qualified("::") == path)
        .unwrap_or_else(|| panic!("no {path}"))
}

fn sig(items: &[Item], path: &str) -> String {
    Rust.signature(find(items, path))
}

fn docs<'a>(items: &'a [Item], path: &str) -> &'a str {
    find(items, path).docs.as_deref().unwrap_or_default()
}

#[test]
fn extracts_a_crate() {
    let found = extract(json!({"crates": ["tests/fixture"]}));
    assert!(found.diagnostics.is_empty(), "{:?}", found.diagnostics);
    assert_eq!(
        found.files,
        [
            "tests/fixture/Cargo.toml",
            "tests/fixture/src/lib.rs",
            "tests/fixture/src/shapes.rs"
        ]
    );
    let items = &found.items;
    let root = &items[0];
    assert_eq!(root.qualified("::"), "geo");
    let names: Vec<&str> = root.members.iter().map(Item::name).collect();
    assert_eq!(
        names,
        [
            "Opaque",
            "shapes",
            "Revealed",
            "Circle",
            "HashMap",
            "Point",
            "Area",
            "Direction",
            "Bits",
            "Pair",
            "ANSWER",
            "COUNT",
            "total",
            "raw",
            "later",
            "old",
            "CopyArea",
            "point",
            "Secret",
            "globbed"
        ]
    );
    // Intra-doc links: to items here, and to the standard library.
    assert_eq!(
        docs(items, "geo"),
        "Geometry, for testing.\n\nSee {rs:obj}`Point <geo::Point>`, {rs:obj}`the shapes <geo::shapes>` and [`Vec`](https://doc.rust-lang.org/stable/alloc/vec/struct.Vec.html)."
    );
    // Items of private modules are documented where re-exported, under
    // that name; re-exports of items documented elsewhere link to them.
    assert_eq!(sig(items, "geo::Revealed"), "pub struct Revealed(pub u8);");
    assert_eq!(sig(items, "geo::globbed"), "pub fn globbed()");
    let circle = find(items, "geo::Circle");
    assert_eq!(circle.kind, ItemKind::Other("re-export".into()));
    assert_eq!(
        circle.reexport_of.as_deref(),
        Some(&["geo".to_owned(), "shapes".to_owned(), "Circle".to_owned()][..])
    );
    assert_eq!(
        docs(items, "geo::Circle"),
        "Re-export of {rs:obj}`shapes::Circle <geo::shapes::Circle>`."
    );
    assert_eq!(
        sig(items, "geo::HashMap"),
        "pub use std::collections::HashMap;"
    );
    // Structs: fields, inherent items, the traits implemented.
    let point = find(items, "geo::Point");
    let members: Vec<String> = point.members.iter().map(|m| Rust.signature(m)).collect();
    assert_eq!(
        members,
        [
            "pub x: f64",
            "pub y: f64",
            "pub const ORIGIN: Point;",
            "pub const fn new(x: f64, y: f64) -> Self",
            "pub fn norm(&self) -> f64",
            "pub fn shift(&mut self, by: impl Into<Point>)",
        ]
    );
    assert_eq!(find(items, "geo::Point::new").kind, ItemKind::Function);
    assert_eq!(find(items, "geo::Point::norm").kind, ItemKind::Method);
    assert_eq!(
        point.bases,
        [
            "Debug",
            "Clone",
            "Copy",
            "StructuralPartialEq",
            "PartialEq",
            "Display"
        ]
    );
    // Hidden doctest lines go; code blocks say they are Rust.
    assert!(
        docs(items, "geo::Point").starts_with(
            "A point.\n\n# Examples\n\n```rust\nlet p = Point::new(1.0, 2.0);\nassert_eq!(p.x, 1.0);\n```\n\n# Trait implementations\n\n- [`Debug`](https://doc.rust-lang.org/stable/core/fmt/trait.Debug.html)\n"
        ),
        "{}",
        docs(items, "geo::Point")
    );
    assert_eq!(
        docs(items, "geo::Point::norm"),
        "How far from {rs:obj}`Point::ORIGIN <geo::Point::ORIGIN>`."
    );
    // Traits: their items, required or provided, and implementors.
    assert_eq!(sig(items, "geo::Area"), "pub trait Area: Debug");
    let area: Vec<String> = find(items, "geo::Area")
        .members
        .iter()
        .map(|m| Rust.signature(m))
        .collect();
    assert_eq!(
        area,
        [
            "type Unit;",
            "const SIDES: usize = 0;",
            "fn area(&self) -> f64;",
            "fn double(&self) -> f64 { ... }"
        ]
    );
    assert!(docs(items, "geo::Area").ends_with(
        "# Implementors\n\n- {rs:obj}`Circle <geo::shapes::Circle>`\n- {rs:obj}`Square <geo::shapes::Square>`"
    ));
    assert_eq!(
        sig(items, "geo::shapes::Square"),
        "pub struct Square(pub f64);"
    );
    // Enums and unions.
    let variants: Vec<String> = find(items, "geo::Direction")
        .members
        .iter()
        .map(|m| Rust.signature(m))
        .collect();
    assert_eq!(variants, ["North = 1", "East(u32)", "South { far: u32 }"]);
    assert_eq!(sig(items, "geo::Direction::South::far"), "far: u32");
    assert_eq!(sig(items, "geo::Bits"), "pub union Bits");
    // The rest.
    assert_eq!(sig(items, "geo::Pair"), "pub type Pair<T> = (T, T);");
    assert_eq!(sig(items, "geo::ANSWER"), "pub const ANSWER: u32 = 42;");
    assert_eq!(sig(items, "geo::COUNT"), "pub static mut COUNT: usize = 0;");
    assert_eq!(
        sig(items, "geo::total"),
        "pub fn total<'a, I, A>(items: I, scale: Option<&'a [f64]>) -> Result<f64, String>\nwhere\n    I: IntoIterator<Item = &'a A>,\n    A: Area + 'a,"
    );
    assert_eq!(
        sig(items, "geo::raw"),
        "pub unsafe extern \"C\" fn raw(ptr: *const u8, len: usize) -> i32"
    );
    assert_eq!(sig(items, "geo::later"), "pub async fn later()");
    assert_eq!(
        sig(items, "geo::point"),
        "macro_rules! point {\n    ($x:expr, $y:expr) => { ... };\n}"
    );
    assert_eq!(
        docs(items, "geo::old"),
        "Old.\n\n# Deprecated\n\nSince 0.2.0: use `total`"
    );
    let location = find(items, "geo::shapes::Circle").location.clone().unwrap();
    assert_eq!(location.file, "tests/fixture/src/shapes.rs");
    assert_eq!(location.line, Some(7));
}

#[test]
fn reads_json_files_and_checks_their_format() {
    // The JSON the other tests had rustdoc write (written here if this
    // test runs first).
    let json = PathBuf::from(target_dir()).join("doc/geo.json");
    if !json.exists() {
        extract(json!({"crates": ["tests/fixture"]}));
    }
    let found = extract(json!({"crates": [json.to_string_lossy()]}));
    assert!(found.diagnostics.is_empty(), "{:?}", found.diagnostics);
    assert_eq!(found.files, [json.to_string_lossy().into_owned()]);
    assert_eq!(found.items[0].qualified("::"), "geo");

    let old = std::env::temp_dir().join(format!("lsdocs-rustdoc-old-{}.json", std::process::id()));
    std::fs::write(&old, r#"{"format_version": 1}"#).unwrap();
    let found = extract(json!({"crates": [old.to_string_lossy()]}));
    let _ = std::fs::remove_file(&old);
    assert_eq!(found.diagnostics.len(), 1);
    assert!(
        found.diagnostics[0]
            .message
            .contains("is in rustdoc's JSON format 1; this plugin reads format"),
        "{:?}",
        found.diagnostics
    );

    // A workspace without a package named, and missing options.
    let found = extract(json!({"crates": [{"path": "tests/fixture", "package": "nope"}]}));
    assert!(
        found.diagnostics[0]
            .message
            .starts_with("no package `nope`")
    );
    assert!(Rust.extract(&json!({}), &root()).is_err());
}

#[tokio::test]
async fn documents_a_crate_with_references() {
    let page = "```{rs:current-module} geo\n```\n\nSee {rs:struct}`Point`, {rs:fn}`~geo::Point::norm` and {rs:trait}`shapes::Circle`.\n\n```{rs:auto-function} total\n```\n";
    let out = run_page(page).await;
    let sources: Vec<&str> = out.iter().map(|(d, _)| d.source.as_str()).collect();
    assert_eq!(
        sources,
        [
            "guide.md",
            "api/rs/index.md",
            "api/rs/geo.md",
            "api/rs/geo.shapes.md"
        ]
    );
    let (guide, _) = &out[0];
    // `rs:trait` does not take a struct: shown, not linked.
    assert_eq!(
        links(&guide.children),
        [
            "Point -> api/rs/geo.md#rs.geo.Point",
            "norm() -> api/rs/geo.md#rs.geo.Point.norm"
        ]
    );
    assert!(guide.descendants().any(|n| matches!(
        n,
        Node::CodeBlock(c) if c.value.starts_with("pub fn total<'a, I, A>")
    )));
    let (geo, _) = &out[2];
    let all = links(&geo.children);
    for expected in [
        "Point -> #rs.geo.Point",
        "the shapes -> geo.shapes.md#rs.geo.shapes",
        "Vec -> https://doc.rust-lang.org/stable/alloc/vec/struct.Vec.html",
        "Point::ORIGIN -> #rs.geo.Point.ORIGIN",
        "Circle -> geo.shapes.md#rs.geo.shapes.Circle",
    ] {
        assert!(all.contains(&expected.to_owned()), "no {expected}: {all:?}");
    }
    // rustdoc's sections are parts of the item, not sections of the page.
    let sections: Vec<String> = geo
        .descendants()
        .filter_map(|n| match n {
            Node::Section(s) => s.id.clone(),
            _ => None,
        })
        .collect();
    assert!(
        !sections.iter().any(|s| !s.starts_with("rs.")),
        "{sections:?}"
    );
    let text = plain_text(&geo.children);
    for expected in [
        "Example",
        "Panics",
        "Never.",
        "Safety",
        "Trait implementations",
    ] {
        assert!(text.contains(expected), "no {expected:?} in {text}");
    }
    assert!(geo.descendants().any(|n| matches!(
        n,
        Node::CodeBlock(c) if c.language.as_deref() == Some("rust")
            && c.value.trim() == "let p = Point::new(1.0, 2.0);\nassert_eq!(p.x, 1.0);"
    )));
    assert!(
        geo.descendants()
            .any(|n| matches!(n, Node::Admonition(a) if a.kind == "deprecated"))
    );
    // Parameters from `# Arguments`.
    let new = find_section(geo, "rs.geo.Point.new");
    assert!(plain_text(std::slice::from_ref(new)).contains("Parameters"));
}

fn find_section<'a>(doc: &'a lsdocs_plugin_sdk::doctree::Document, id: &str) -> &'a Node {
    doc.descendants()
        .find(|n| matches!(n, Node::Section(s) if s.id.as_deref() == Some(id)))
        .unwrap_or_else(|| panic!("no section {id}"))
}

#[test]
fn the_nightly_is_named_the_same_everywhere() {
    // README.md is the one copy of the name (nur installs the nightly from
    // NIGHTLY itself).
    let text = std::fs::read_to_string(root().join("../../README.md")).unwrap();
    assert!(
        text.contains(crate::NIGHTLY),
        "README.md should name {}",
        crate::NIGHTLY
    );
}

/// The directives and roles `plugin` defines for `init`, as the parsers
/// take them.
fn declared_syntax(
    plugin: &lsdocs_plugin_sdk::Plugin,
    init: &lsdocs_plugin_sdk::Setup,
) -> lsdocs_plugin_sdk::protocol::Syntax {
    let defines = serde_json::to_value(plugin.capabilities_for(init).defines).unwrap();
    serde_json::from_value(json!({
        "directives": defines["directives"],
        "roles": defines["roles"],
    }))
    .unwrap()
}

/// The constructs of the `rs` domain, in declaration order.
const CONSTRUCTS: &[&str] = &[
    "module",
    "struct",
    "enum",
    "variant",
    "union",
    "trait",
    "function",
    "method",
    "field",
    "constant",
    "static",
    "type-alias",
    "macro",
];

/// The roles of the `rs` domain: rustdoc's intra-doc link prefixes.
const ROLES: &[&str] = &[
    "fn", "method", "mod", "struct", "enum", "union", "trait", "macro", "field", "variant",
    "static", "type", "const", "obj",
];

#[test]
fn declares_the_rust_vocabulary() {
    let vocabulary = Rust.vocabulary();
    assert!(
        vocabulary.problems().is_empty(),
        "{:?}",
        vocabulary.problems()
    );
    let setup = lsdocs_plugin_sdk::testing::setup(&plugin(), InitializeParams::default());
    let defines = serde_json::to_value(plugin().capabilities_for(&setup).defines).unwrap();
    let names = |items: &Value| -> Vec<String> {
        items
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["name"].as_str().unwrap().to_owned())
            .collect()
    };
    let mut directives: Vec<String> = CONSTRUCTS
        .iter()
        .flat_map(|c| [format!("rs:{c}"), format!("rs:auto-{c}")])
        .collect();
    directives.extend([
        "rs:current-module".to_owned(),
        "rs:currentmodule".to_owned(),
    ]);
    assert_eq!(names(&defines["directives"]), directives);
    let roles: Vec<String> = ROLES.iter().map(|r| format!("rs:{r}")).collect();
    assert_eq!(names(&defines["roles"]), roles);
    // What each role takes, as object types.
    let takes: Vec<(String, Vec<String>)> = vocabulary
        .roles
        .iter()
        .map(|r| (r.name.clone(), r.takes.clone()))
        .collect();
    let expected: Vec<(String, Vec<String>)> = [
        ("fn", &["function", "method"][..]),
        ("method", &["function", "method"]),
        ("mod", &["module"]),
        ("struct", &["struct"]),
        ("enum", &["enum"]),
        ("union", &["union"]),
        ("trait", &["trait"]),
        ("macro", &["macro"]),
        ("field", &["field"]),
        ("variant", &["variant"]),
        ("static", &["static"]),
        ("type", &["type", "struct", "enum", "union", "trait"]),
        ("const", &["constant"]),
        ("obj", &[]),
    ]
    .iter()
    .map(|(n, t)| ((*n).to_owned(), t.iter().map(|t| (*t).to_owned()).collect()))
    .collect();
    assert_eq!(takes, expected);
}

#[tokio::test]
async fn static_is_its_own_construct() {
    let found = extract(json!({"crates": ["tests/fixture"]}));
    assert_eq!(
        find(&found.items, "geo::COUNT").construct.as_deref(),
        Some("static")
    );
    let page = "```{rs:currentmodule} geo\n```\n\nSee {rs:static}`COUNT` and {rs:const}`COUNT`.\n";
    let out = run_page(page).await;
    let (guide, _) = &out[0];
    // `rs:const` takes constants only: shown, not linked.
    assert_eq!(
        links(&guide.children),
        ["COUNT -> api/rs/geo.md#rs.geo.COUNT"]
    );
    let (geo, _) = &out[2];
    let kind = geo
        .descendants()
        .find_map(|n| match n {
            Node::ObjectTarget(t) if t.id == "rs.geo.COUNT" => Some(t.kind.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(kind, "static");
}

/// The links in `nodes`: text and URL.
fn links(nodes: &[Node]) -> Vec<String> {
    nodes
        .iter()
        .flat_map(Node::descendants)
        .filter_map(|n| match n {
            Node::Link(l) => Some(format!("{} -> {}", plain_text(&l.children), l.url)),
            _ => None,
        })
        .collect()
}

/// Runs the plugin's hooks on `page` (`guide.md`) and the fixture crate,
/// with no diagnostics: the pages out.
async fn run_page(
    page: &str,
) -> Vec<(
    lsdocs_plugin_sdk::doctree::Document,
    Vec<lsdocs_plugin_sdk::protocol::Diagnostic>,
)> {
    run_crates(json!(["tests/fixture"]), page).await.documents
}

/// Runs the plugin's hooks on `page` (`guide.md`) and `crates`, with no
/// diagnostics: the pages out and the collections written.
async fn run_crates(crates: Value, page: &str) -> lsdocs_plugin_sdk::testing::TestRun {
    let plugin = plugin();
    let init = lsdocs_plugin_sdk::Setup::with_settings(
        InitializeParams {
            project: ProjectInfo {
                root: Some(root().to_string_lossy().into_owned()),
                ..ProjectInfo::default()
            },
            ..InitializeParams::default()
        },
        with_target(json!({"crates": crates})),
    );
    let declared = declared_syntax(&plugin, &init);
    let (guide, diagnostics) =
        lsdocs_parser_markdown::myst::parse_with_syntax("guide.md", page, &declared);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let ctx = context_with_parsers(
        &plugin,
        &init,
        vec![
            lsdocs_parser_markdown::myst::plugin(),
            lsdocs_parser_rst::plugin(),
        ],
    );
    let out = run(&plugin, &ctx, vec![guide]).await.unwrap();
    assert!(
        out.project_diagnostics.is_empty(),
        "{:?}",
        out.project_diagnostics
    );
    for (doc, diagnostics) in &out.documents {
        assert!(diagnostics.is_empty(), "{}: {diagnostics:?}", doc.source);
    }
    out
}

/// The roles are rustdoc's disambiguators: `type@` takes any type,
/// `method@` (as `fn@`) any function, associated functions without
/// `self` included.
#[tokio::test]
async fn roles_follow_rustdoc() {
    let page = "```{rs:current-module} geo\n```\n\nSee {rs:type}`Point`, {rs:type}`Area`, {rs:type}`Pair`, {rs:method}`Point::new` and {rs:method}`Point::norm`.\n";
    let out = run_crates(json!(["tests/fixture"]), page).await;
    let (guide, _) = &out.documents[0];
    let urls: Vec<String> = links(&guide.children)
        .into_iter()
        .map(|l| l.rsplit(" -> ").next().unwrap().to_owned())
        .collect();
    assert_eq!(
        urls,
        [
            "api/rs/geo.md#rs.geo.Point",
            "api/rs/geo.md#rs.geo.Area",
            "api/rs/geo.md#rs.geo.Pair",
            "api/rs/geo.md#rs.geo.Point.new",
            "api/rs/geo.md#rs.geo.Point.norm"
        ]
    );
    // What the resolver is told each role takes.
    let roles: Vec<Value> = out
        .entries("link-roles")
        .into_iter()
        .map(|e| e.value)
        .collect();
    for (role, kinds) in [
        ("fn", json!(["function", "method"])),
        ("method", json!(["function", "method"])),
        ("type", json!(["type", "struct", "enum", "union", "trait"])),
    ] {
        let entry = json!({"domain": "rs", "role": role, "kinds": kinds, "domains": ["rs"]});
        assert!(roles.contains(&entry), "no {entry} in {roles:#?}");
    }
}

/// Every kind rustdoc documents is one of the domain's constructs, so an
/// auto directive places it and a role links it: derive and attribute
/// macros are macros, trait aliases traits, extern types type aliases,
/// re-exports what they re-export.
#[tokio::test]
async fn every_kind_has_a_construct() {
    let found = extract(json!({"crates": ["tests/fixture", "tests/fixture-macros"]}));
    assert!(found.diagnostics.is_empty(), "{:?}", found.diagnostics);
    for (path, construct) in [
        ("geo_macros::Shape", "macro"),
        ("geo_macros::sized", "macro"),
        ("geo::CopyArea", "trait"),
        ("geo::Opaque", "type-alias"),
        ("geo::HashMap", "struct"),
        ("geo::Circle", "struct"),
    ] {
        assert_eq!(
            find(&found.items, path).construct.as_deref(),
            Some(construct),
            "{path}"
        );
    }
    assert_eq!(
        sig(&found.items, "geo_macros::Shape"),
        "#[derive(Shape)]\n// helper attributes: #[shape]"
    );
    let page = "```{rs:current-module} geo\n```\n\n```{rs:auto-trait} CopyArea\n```\n\n```{rs:auto-type-alias} Opaque\n```\n\n```{rs:auto-struct} HashMap\n```\n\n```{rs:auto-macro} geo_macros::Shape\n```\n\n```{rs:auto-macro} geo_macros::sized\n```\n\nSee {rs:macro}`geo_macros::Shape`, {rs:trait}`CopyArea`, {rs:type}`Opaque` and {rs:struct}`HashMap`.\n";
    let out = run_crates(json!(["tests/fixture", "tests/fixture-macros"]), page).await;
    let (guide, _) = &out.documents[0];
    let all = links(&guide.children);
    for expected in [
        "api/rs/geo_macros.md#rs.geo_macros.Shape",
        "api/rs/geo.md#rs.geo.CopyArea",
        "api/rs/geo.md#rs.geo.Opaque",
        "api/rs/geo.md#rs.geo.HashMap",
    ] {
        assert!(
            all.iter().any(|l| l.ends_with(&format!(" -> {expected}"))),
            "no {expected}: {all:?}"
        );
    }
    for expected in [
        "pub trait CopyArea = Area + Copy;",
        "pub type Opaque;",
        "pub use std::collections::HashMap;",
        "#[derive(Shape)]",
        "#[sized]",
    ] {
        assert!(
            guide.descendants().any(|n| matches!(
                n,
                Node::CodeBlock(c) if c.value.starts_with(expected)
            )),
            "no {expected}"
        );
    }
}

#[test]
fn declares_hooks() {
    let plugin = plugin();
    let setup = lsdocs_plugin_sdk::testing::setup(&plugin, InitializeParams::default());
    let capabilities = plugin.capabilities_for(&setup);
    let directives: Vec<String> = CONSTRUCTS
        .iter()
        .flat_map(|c| [format!("rs:{c}"), format!("rs:auto-{c}")])
        .chain([
            "rs:current-module".to_owned(),
            "rs:currentmodule".to_owned(),
        ])
        .collect();
    let describing: Vec<Value> = directives
        .iter()
        .filter(|d| !d.starts_with("rs:auto-"))
        .map(|d| json!({"directive": d}))
        .collect();
    let described = json!({"collection": {
        "name": "apidoc-rs-described",
        "shape": {"record": {"domain": "string", "path": {"list": "string"}, "kind": "any", "construct": {"optional": "string"}}}
    }});
    let index = json!({"collection": {
        "name": "apidoc-rs-index",
        "shape": {"record": {"index": "any", "items": "any"}}
    }});
    let link_targets = json!({"collection": {
        "name": "link-targets",
        "shape": {"record": {
            "domain": "string",
            "kind": "string",
            "name": "string",
            "target": "target",
            "title": {"optional": "inline"},
            "priority": {"optional": "integer"}
        }}
    }});
    let link_roles = json!({"collection": {
        "name": "link-roles",
        "shape": {"record": {
            "domain": "string",
            "role": "string",
            "kinds": {"list": "string"},
            "domains": {"list": "string"}
        }}
    }});
    let mut applying: Vec<Value> = directives.iter().map(|d| json!({"directive": d})).collect();
    applying.push(json!({"role": "rs:*"}));
    applying.extend(ROLES.iter().map(|r| json!({"role": r})));
    applying.extend([json!({"node": "custom:api-item"}), index.clone()]);
    assert_eq!(
        serde_json::to_value(&capabilities.hooks).unwrap(),
        json!([
            {
                "id": "collect",
                "scope": "document",
                "stage": "generate",
                "priority": 300,
                "reads": describing,
                "writes": [described]
            },
            {
                "id": "generate",
                "scope": "project",
                "stage": "generate",
                "reads": [described],
                "writes": [index, link_targets, link_roles, {"documents": {}}]
            },
            {
                "id": "apply",
                "scope": "document",
                "stage": "edit",
                "priority": 300,
                "reads": applying,
                "writes": [{"node": "*"}]
            }
        ])
    );
    assert!(capabilities.cache.is_some());
    let defines = serde_json::to_value(&capabilities.defines).unwrap();
    assert_eq!(
        defines["nodes"],
        json!([
            {"name": "custom:api-item", "override": true},
            {"name": "custom:api-kind", "override": true}
        ])
    );
}

#[test]
/// Rustdoc's spans place doc comments: mapped lines are the docs text.
/// (Docs with rewritten links or hidden example lines are not mapped.)
fn rustdoc_items_get_docs_lines() {
    let found = extract(json!({"crates": ["tests/fixture"]}));
    let mut mapped = 0;
    let mut documented = 0;
    for item in found.items.iter().flat_map(Item::walk) {
        let Some(docs) = &item.docs else { continue };
        documented += 1;
        if item.docs_lines.is_empty() {
            continue;
        }
        mapped += 1;
        let file = item.location.as_ref().unwrap().file.clone();
        let source = std::fs::read_to_string(root().join(file)).unwrap();
        for (line, &at) in docs.lines().zip(&item.docs_lines) {
            let at = at as usize;
            assert_eq!(
                &source[at..at + line.len()],
                line,
                "{}",
                item.qualified("::")
            );
        }
    }
    assert!(mapped * 2 > documented, "{mapped}/{documented}");
}

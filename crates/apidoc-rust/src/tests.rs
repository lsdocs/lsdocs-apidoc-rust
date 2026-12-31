#![allow(clippy::unwrap_used, clippy::panic)]

//! These run rustdoc on `tests/fixture`, with the plugin's nightly
//! toolchain ([`crate::NIGHTLY`]), which must be installed.

use std::path::PathBuf;

use lsdocs_apidoc::{DocNode, Item, ItemKind, placeholder};
use lsdocs_apidoc_plugin::{Extracted, Language, Run};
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
    Rust.extract(&with_target(options), &root(), &Run::detached())
        .unwrap()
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

/// The signature of each item in `items`, its own name marked as `[name]`.
fn marked(items: &[Item]) -> Vec<String> {
    let all = items.iter().flat_map(Item::walk);
    all.map(|item| {
        let mut text = Rust.signature(item);
        for [start, end] in Rust.signature_names(item).into_iter().rev() {
            text.insert(end as usize, ']');
            text.insert(start as usize, '[');
        }
        text
    })
    .collect()
}

fn docs<'a>(items: &'a [Item], path: &str) -> &'a str {
    find(items, path).docs.as_deref().unwrap_or_default()
}

#[test]
fn the_own_name_is_marked() {
    let found = extract(json!({"crates": ["tests/fixture"]}));
    assert_eq!(
        marked(&found.items),
        [
            "crate [geo]",
            "pub type [Opaque];",
            "pub mod [shapes]",
            "pub mod [one]",
            "pub struct [Kind];",
            "pub mod [two]",
            "pub struct [Kind];",
            "pub struct [Circle]",
            "pub [center]: Point",
            "pub [radius]: f64",
            "pub struct [Square](pub f64);",
            "pub struct [Shed]",
            "pub [width]: f64",
            "pub [height]: f64",
            "pub fn [demo]()",
            "pub struct [Stack]<S, const N: usize>",
            "pub [top]: Option<S>",
            "pub fn [push](&mut self, shape: Circle)",
            "pub fn [push](&mut self, shape: Square)",
            "pub fn [flat](&self)",
            "pub fn [top](&self) -> Option<&S>",
            "pub struct [Crate]<S = Circle>(_);",
            "pub fn [hold](&self)",
            "pub fn [hold](&self)",
            "pub fn [hold](&self)",
            "pub fn [hold](&self)",
            "pub mod [layout]",
            "pub struct [Px];",
            "pub fn [other]()",
            "pub fn [to_px]() -> Px",
            "pub struct [Revealed](pub u8);",
            "pub use shapes::[Circle];",
            "pub use std::collections::[HashMap];",
            "pub struct [Point]",
            "pub [x]: f64",
            "pub [y]: f64",
            "pub const [ORIGIN]: Point;",
            "pub const fn [new](x: f64, y: f64) -> Self",
            "pub fn [norm](&self) -> f64",
            "pub fn [shift](&mut self, by: impl Into<Point>)",
            "pub trait [Area]: Debug",
            "type [Unit];",
            "const [SIDES]: usize = 0;",
            "fn [area](&self) -> f64;",
            "fn [double](&self) -> f64 { ... }",
            "pub enum [Direction]",
            "[North] = 1",
            "[East](u32)",
            "[South] { far: u32 }",
            "[far]: u32",
            "pub union [Bits]",
            "pub [f]: f32",
            "pub [u]: u32",
            "pub type [Pair]<T> = (T, T);",
            "pub const [ANSWER]: u32 = 42;",
            "pub static mut [COUNT]: usize = 0;",
            "pub fn [total]<'a, I, A>(items: I, scale: Option<&'a [f64]>) -> Result<f64, String>\nwhere\n    I: IntoIterator<Item = &'a A>,\n    A: Area + 'a,",
            "pub unsafe extern \"C\" fn [raw](ptr: *const u8, len: usize) -> i32",
            "pub async fn [later]()",
            "pub fn [old]()",
            "pub trait [CopyArea] = Area + Copy;",
            "macro_rules! [point] {\n    ($x:expr, $y:expr) => { ... };\n}",
            "pub struct [Secret](pub u8);",
            "pub fn [globbed]()",
        ]
    );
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
            "layout",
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
        format!(
            "Geometry, for testing.\n\nSee {}, {} and {}.",
            placeholder(0),
            placeholder(1),
            placeholder(2)
        )
    );
    assert_eq!(find(items, "geo").docs_nodes.len(), 3);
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
    assert_eq!(docs(items, "geo::Circle"), placeholder(0));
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
    // The trait implementations are links to rustdoc's pages.
    let point = find(items, "geo::Point");
    assert_eq!(point.sections[0].0, "Trait implementations");
    assert!(
        point.sections[0]
            .1
            .starts_with(&format!("- {}\n", placeholder(0))),
        "{:?}",
        point.sections
    );
    assert_eq!(
        point.docs_nodes[0].node,
        DocNode::Link {
            url: "https://doc.rust-lang.org/stable/core/fmt/trait.Debug.html".into(),
            title: Some("Debug".into())
        }
    );
    let norm = find(items, "geo::Point::norm");
    assert_eq!(
        norm.docs.as_deref().unwrap(),
        format!("How far from {}.", placeholder(0))
    );
    assert_eq!(
        norm.docs_nodes[0].node,
        DocNode::Role {
            domain: "rs".into(),
            role: "const".into(),
            target: "geo::Point::ORIGIN".into(),
            title: Some("Point::ORIGIN".into())
        }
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
    let area_item = find(items, "geo::Area");
    let implementors: Vec<DocNode> = area_item
        .docs_nodes
        .iter()
        .map(|n| n.node.clone())
        .collect();
    let role = |target: &str, title: &str| DocNode::Role {
        domain: "rs".into(),
        role: "struct".into(),
        target: target.into(),
        title: Some(title.into()),
    };
    assert!(
        implementors.ends_with(&[
            role("geo::shapes::Circle", "Circle"),
            role("geo::shapes::Square", "Square")
        ]),
        "{implementors:?}"
    );
    let at = implementors.len();
    assert_eq!(
        area_item.sections,
        [(
            "Implementors".to_owned(),
            format!("- {}\n- {}", placeholder(at - 2), placeholder(at - 1))
        )]
    );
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
        find(items, "geo::old").deprecated.as_deref(),
        Some("Since 0.2.0: use `total` or it, see [why](https://x.test), not v[i] or m[i][j]")
    );
    assert_eq!(docs(items, "geo::old"), "Old.");
    let location = find(items, "geo::shapes::Circle").location.clone().unwrap();
    assert_eq!(location.file, "tests/fixture/src/shapes.rs");
    assert_eq!(location.line, Some(7));
}

#[test]
fn undocumented_struct_with_deprecated_fields() {
    let found = extract(json!({"crates": ["tests/fixture"]}));
    let shed = find(&found.items, "geo::shapes::Shed");
    assert!(shed.docs.is_none());
    // The traits it implements link all the same.
    assert_eq!(
        shed.sections,
        [(
            "Trait implementations".to_owned(),
            format!("- {}", placeholder(0))
        )]
    );
    assert!(matches!(
        &shed.docs_nodes[0].node,
        DocNode::Link { title: Some(title), .. } if title == "Clone"
    ));
    assert_eq!(shed.deprecated.as_deref(), Some("use `Square`"));
    // rustdoc gives the struct's own deprecation to its fields too.
    let of = |name: &str| {
        let field = shed.members.iter().find(|m| m.name() == name).unwrap();
        field.deprecated.as_deref()
    };
    assert_eq!(of("width"), None);
    assert_eq!(of("height"), Some("Since 0.3.0: sheds are flat"));
}

#[test]
fn reads_json_files_and_checks_their_format() {
    // The JSON the other tests have rustdoc write. Cargo runs one at a
    // time and writes it once: after this it is whole.
    let json = PathBuf::from(target_dir()).join("doc/geo.json");
    extract(json!({"crates": ["tests/fixture"]}));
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
    assert!(Rust.extract(&json!({}), &root(), &Run::detached()).is_err());
}

#[tokio::test]
async fn documents_a_crate_with_references() {
    // No page is generated: the page places the modules.
    let page = "```{rs:current-module} geo\n```\n\nSee {rs:struct}`Point`, {rs:fn}`~geo::Point::norm` and {rs:trait}`shapes::Circle`.\n\n```{rs:auto-module} geo\n```\n\n```{rs:auto-module} geo::shapes\n```\n";
    let out = run_page(page).await;
    let sources: Vec<&str> = out.iter().map(|(d, _)| d.source.as_str()).collect();
    assert_eq!(sources, ["guide.md"]);
    let (geo, _) = &out[0];
    let all = links(&geo.children);
    // `rs:trait` does not take a struct: shown, not linked.
    assert_eq!(
        &all[..2],
        ["Point -> #rs.geo.Point", "norm() -> #rs.geo.Point.norm"]
    );
    assert!(geo.descendants().any(|n| matches!(
        n,
        Node::CodeBlock(c) if c.value.starts_with("pub fn total<'a, I, A>")
    )));
    for expected in [
        "Point -> #rs.geo.Point",
        "the shapes -> #rs.geo.shapes",
        "Vec -> https://doc.rust-lang.org/stable/alloc/vec/struct.Vec.html",
        "Point::ORIGIN -> #rs.geo.Point.ORIGIN",
        "Circle -> #rs.geo.shapes.Circle",
    ] {
        assert!(all.contains(&expected.to_owned()), "no {expected}: {all:?}");
    }
    // Headings are sections where they are written.
    let headings: Vec<String> = geo
        .descendants()
        .filter_map(|n| match n {
            Node::Section(s) => match s.children.first() {
                Some(Node::Heading(h)) => Some(plain_text(&h.children)),
                _ => None,
            },
            _ => None,
        })
        .collect();
    for expected in ["Examples", "Arguments"] {
        assert!(
            headings.iter().any(|h| h == expected),
            "no {expected}: {headings:?}"
        );
    }
    // What the plugin adds is under no heading.
    assert!(!headings.iter().any(|h| h == "Trait implementations"));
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
}

#[tokio::test]
async fn code_directives_are_rust_without_hidden_lines() {
    let out = run_page("```{rs:auto-function} geo::shapes::demo\n```\n").await;
    let block = out[0].0.descendants().find_map(|n| match n {
        Node::Directive(d) if d.name == "code-block" => Some(d),
        _ => None,
    });
    let block = block.unwrap();
    assert_eq!(block.argument.as_deref(), Some("rust"));
    assert_eq!(block.content.as_deref().unwrap().trim_end(), "demo();");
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
        "rs:auto-group".to_owned(),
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
    let page = "```{rs:currentmodule} geo\n```\n\nSee {rs:static}`COUNT` and {rs:const}`COUNT`.\n\n```{rs:auto-static} COUNT\n```\n";
    let out = run_page(page).await;
    let (guide, _) = &out[0];
    // `rs:const` takes constants only: shown, not linked.
    assert_eq!(links(&guide.children), ["COUNT -> #rs.geo.COUNT"]);
    let kind = guide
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
    run_with(json!({"crates": crates}), page).await
}

/// [`run_crates`] with `settings`.
async fn run_with(settings: Value, page: &str) -> lsdocs_plugin_sdk::testing::TestRun {
    let plugin = plugin();
    let init = lsdocs_plugin_sdk::Setup::with_settings(
        InitializeParams {
            project: ProjectInfo {
                root: Some(root().to_string_lossy().into_owned()),
                ..ProjectInfo::default()
            },
            ..InitializeParams::default()
        },
        with_target(settings),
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
    let page = "```{rs:current-module} geo\n```\n\nSee {rs:type}`Point`, {rs:type}`Area`, {rs:type}`Pair`, {rs:method}`Point::new` and {rs:method}`Point::norm`.\n\n```{rs:auto-module} geo\n```\n";
    let out = run_crates(json!(["tests/fixture"]), page).await;
    let (guide, _) = &out.documents[0];
    let urls: Vec<String> = links(&guide.children)
        .into_iter()
        .map(|l| l.rsplit(" -> ").next().unwrap().to_owned())
        .collect();
    assert_eq!(
        urls[..5],
        [
            "#rs.geo.Point",
            "#rs.geo.Area",
            "#rs.geo.Pair",
            "#rs.geo.Point.new",
            "#rs.geo.Point.norm"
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
        "#rs.geo_macros.Shape",
        "#rs.geo.CopyArea",
        "#rs.geo.Opaque",
        "#rs.geo.HashMap",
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
            "rs:auto-group".to_owned(),
            "rs:current-module".to_owned(),
            "rs:currentmodule".to_owned(),
        ])
        .collect();
    // `collect` reads the auto directives too, to record their placements.
    let describing: Vec<Value> = directives.iter().map(|d| json!({"directive": d})).collect();
    let described = json!({"collection": {
        "name": "apidoc-rs-described",
        "shape": {"record": {"domain": "string", "path": {"list": "string"}, "kind": "any", "construct": {"optional": "string"}}}
    }});
    let placed = json!({"collection": {
        "name": "apidoc-rs-placed",
        "shape": {"record": {
            "domain": "string",
            "name": "string",
            "construct": "string",
            "group": "boolean",
            "within": {"optional": {"list": "string"}},
            "within_anchor": {"optional": "string"},
            "within_text": {"optional": "string"},
            "scope": {"list": "string"},
            "members": {"optional": "boolean"},
            "preset": "any",
            "summary": {"optional": "boolean"},
            "text": {"optional": "boolean"},
            "span": "any",
            "generated": "boolean"
        }}
    }});
    let index = json!({"collection": {
        "name": "apidoc-rs-index",
        "shape": {"record": {
            "index": "any",
            "extracted": "any",
            "items": "any",
            "syntax": "any",
            "parsed": "any",
            "groups": "any",
            "laid_out": "any",
            "names": "any",
            "in_place": "any",
            "anchors": "any",
            "owners": "any"
        }}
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
    let static_files = json!({"collection": {
        "name": "static-files",
        "shape": {"record": {"path": "output-path"}}
    }});
    let files = json!({"collection": {
        "name": "files",
        "shape": {"record": {
            "path": "output-path",
            "content": "file",
            "base": {"optional": {"enum": ["outside"]}}
        }}
    }});
    let mut placing = describing.clone();
    placing.push(index.clone());
    let mut applying = vec![json!({"role": "rs:*"})];
    applying.extend(ROLES.iter().map(|r| json!({"role": r})));
    applying.extend([
        json!({"node": "custom:api-item"}),
        json!({"node": "custom:api-scope"}),
        json!({"node": "custom:api-mention"}),
        index.clone(),
    ]);
    assert_eq!(
        serde_json::to_value(&capabilities.hooks).unwrap(),
        json!([
            {
                "id": "pages",
                "scope": "project",
                "stage": "generate",
                "reads": [],
                "writes": [{"documents": {}}],
            },
            {
                "id": "collect",
                "scope": "document",
                "stage": "generate",
                "priority": 700,
                "reads": describing,
                "writes": [described, placed]
            },
            {
                "id": "generate",
                "scope": "project",
                "stage": "generate",
                "priority": 800,
                "reads": [described, placed],
                "writes": [index, link_targets, link_roles, static_files, files]
            },
            {
                "id": "place",
                "scope": "document",
                "stage": "draft",
                "reads": placing,
                "writes": [{"node": "*"}]
            },
            {
                "id": "apply",
                "scope": "document",
                "stage": "edit",
                "priority": 300,
                "reads": applying,
                "writes": [
                    {"node": "link"},
                    {"node": "pending_reference"},
                    {"node": "inline_code"},
                    {"node": "text"},
                    {"node": "custom:api-scope"},
                    {"node": "custom:api-mention"}
                ]
            }
        ])
    );
    assert!(capabilities.cache.is_some());
    let defines = serde_json::to_value(&capabilities.defines).unwrap();
    assert_eq!(
        defines["nodes"],
        json!([
            {"name": "custom:api-item", "override": true},
            {"name": "custom:api-scope", "override": true},
            {"name": "custom:api-mention", "override": true},
            {"name": "custom:api-signature", "override": true},
            {"name": "custom:api-body", "override": true},
            {"name": "custom:api-field", "override": true}
        ])
    );
}

/// Rustdoc's spans place doc comments: the equal-length pairs of the
/// docs map are the docs text, and a placeholder's pair is the construct
/// it stands for. (Docs rustdoc did not take from `///` and `//!` lines
/// are not mapped.)
#[test]
fn rustdoc_items_get_docs_maps() {
    let found = extract(json!({"crates": ["tests/fixture"]}));
    let mut mapped = 0;
    let mut documented = 0;
    let mut constructs = 0;
    for item in found.items.iter().flat_map(Item::walk) {
        let Some(docs) = &item.docs else { continue };
        documented += 1;
        if item.docs_map.is_empty() {
            continue;
        }
        mapped += 1;
        let file = item.location.as_ref().unwrap().file.clone();
        let source = std::fs::read_to_string(root().join(file)).unwrap();
        for pair in &item.docs_map {
            let text = &docs[pair.text[0] as usize..pair.text[1] as usize];
            let from = &source[pair.source[0] as usize..pair.source[1] as usize];
            if !text.starts_with('\u{E000}') {
                assert_eq!(from, text, "{}", item.qualified("::"));
            } else {
                constructs += 1;
                let index: usize = text
                    .trim_start_matches('\u{E000}')
                    .trim_end_matches('\u{E001}')
                    .parse()
                    .unwrap();
                assert_eq!(
                    docs.find(&placeholder(index)).map(|_| ()),
                    Some(()),
                    "{}",
                    item.qualified("::")
                );
                if matches!(item.docs_nodes[index].node, DocNode::Role { .. }) {
                    assert_eq!(from, item.docs_nodes[index].original);
                }
            }
        }
    }
    assert!(mapped * 2 > documented, "{mapped}/{documented}");
    assert!(constructs > 0);
}

#[test]
fn intra_doc_link_becomes_a_role_node() {
    let found = extract(json!({"crates": ["tests/fixture"]}));
    let geo = find(&found.items, "geo");
    assert_eq!(
        geo.docs.as_deref(),
        Some(
            format!(
                "Geometry, for testing.\n\nSee {}, {} and {}.",
                placeholder(0),
                placeholder(1),
                placeholder(2)
            )
            .as_str()
        )
    );
    assert_eq!(
        geo.docs_nodes[0].node,
        DocNode::Role {
            domain: "rs".into(),
            role: "struct".into(),
            target: "geo::Point".into(),
            title: Some("Point".into())
        }
    );
    assert_eq!(geo.docs_nodes[0].original, "[`Point`]");
    // Another crate's item is a link to its rustdoc page.
    assert_eq!(
        geo.docs_nodes[2].node,
        DocNode::Link {
            url: "https://doc.rust-lang.org/stable/alloc/vec/struct.Vec.html".into(),
            title: Some("Vec".into())
        }
    );
    // The placeholder's span covers the link as written in the source.
    let source = std::fs::read_to_string(root().join("tests/fixture/src/lib.rs")).unwrap();
    let at = geo.docs.as_deref().unwrap().find(&placeholder(0)).unwrap() as u32;
    let pair = geo.docs_map.iter().find(|p| p.text[0] == at).unwrap();
    assert_eq!(
        &source[pair.source[0] as usize..pair.source[1] as usize],
        "[`Point`]"
    );
}

#[test]
fn headings_and_code_are_left_to_the_parser() {
    let found = extract(json!({"crates": ["tests/fixture"]}));
    let point = find(&found.items, "geo::Point").docs.clone().unwrap();
    assert!(
        point.starts_with("A point.\n\n# Examples\n\n```\n# use geo::Point;\nlet p ="),
        "{point}"
    );
}

/// A module's comment lays out its members under its headings.
#[tokio::test]
async fn rust_module_lays_out_its_members() {
    let page = "# API\n\n```{rs:auto-module} geo::layout\n```\n";
    let out = run_page(page).await;
    let (doc, diagnostics) = &out[0];
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let section = |title: &str| {
        doc.descendants()
            .find(|n| {
                matches!(n, Node::Section(s) if matches!(s.children.first(),
                    Some(Node::Heading(h)) if plain_text(&h.children) == title))
            })
            .unwrap()
            .children()
    };
    // The items under each heading, by the ids links to them go to.
    let items = |title: &str| -> Vec<String> {
        let mut inner = lsdocs_plugin_sdk::doctree::Document::new("section");
        inner.children = section(title).to_vec();
        inner
            .descendants()
            .filter_map(|n| match n {
                Node::ObjectTarget(t) => Some(t.id.clone()),
                _ => None,
            })
            .collect()
    };
    assert_eq!(items("Helpers"), ["rs.geo.layout.to_px"]);
    assert_eq!(items("Units"), ["rs.geo.layout.Px"]);
    let shown = doc
        .descendants()
        .filter(|n| matches!(n, Node::ObjectTarget(_)))
        .count();
    assert_eq!(shown, 4, "the module, two under headings and `other`");
}

#[test]
fn reexport_note_is_a_paragraph_node() {
    let found = extract(json!({"crates": ["tests/fixture"]}));
    let circle = find(&found.items, "geo::Circle");
    assert_eq!(circle.docs.as_deref(), Some(placeholder(0).as_str()));
    assert_eq!(
        circle.docs_nodes[0].node,
        DocNode::Paragraph {
            text: "Re-export of geo::shapes::Circle.".into()
        }
    );
}

#[test]
fn crates_entries_take_the_syntax_keys() {
    assert_eq!(Rust.entries_option(), "crates");
    let found = extract(json!({"crates": [
        {"path": "tests/fixture", "doc_format": "rst", "doc_style": "sphinx"}
    ]}));
    assert!(found.diagnostics.is_empty(), "{:?}", found.diagnostics);
    assert_eq!(found.items[0].qualified("::"), "geo");
}

#[test]
fn path_only_entry_is_an_override() {
    // `tests/fixture/src` has no Cargo.toml and lies inside a crate: it
    // documents nothing, it sets syntax for the files under it.
    let found = extract(json!({"crates": [
        "tests/fixture",
        {"path": "tests/fixture/src", "doc_style": "plain"}
    ]}));
    assert!(found.diagnostics.is_empty(), "{:?}", found.diagnostics);
    assert_eq!(found.items.len(), 1);
    // Outside any crate it is still a missing crate.
    let found = extract(json!({"crates": [{"path": "tests/nowhere", "doc_style": "plain"}]}));
    assert_eq!(found.diagnostics.len(), 1);
}

#[test]
fn items_no_entry_holds_take_their_crate_entrys_path() {
    // A crate named by its manifest holds none of its sources as an entry
    // path, so its items resolve as the entry does.
    let found = extract(json!({"crates": ["tests/fixture/Cargo.toml"]}));
    let point = find(&found.items, "geo::Point");
    assert_eq!(
        point.location.as_ref().unwrap().file,
        "tests/fixture/Cargo.toml"
    );
    assert!(point.docs_map.is_empty());
    // A directory entry holds its sources: locations stay.
    let found = extract(json!({"crates": ["tests/fixture"]}));
    assert_eq!(
        find(&found.items, "geo::Point")
            .location
            .as_ref()
            .unwrap()
            .file,
        "tests/fixture/src/lib.rs"
    );
}

/// A crate in `dir` named `name`, with its own workspace.
fn write_crate(dir: &std::path::Path, name: &str, extra: &str) {
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n{extra}"
        ),
    )
    .unwrap();
    std::fs::write(dir.join("src/lib.rs"), format!("//! The {name} crate.\n")).unwrap();
}

#[test]
fn a_crate_inside_another_crates_directory_stays_a_crate() {
    let ws = std::env::temp_dir().join(format!("lsdocs-apidoc-rust-nested-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&ws);
    write_crate(&ws, "other", "");
    write_crate(&ws.join("crates/my-crate"), "my-crate", "");
    std::fs::create_dir_all(ws.join("site")).unwrap();
    let options = with_target(json!({
        "crates": ["../crates/my-crate", {"path": "..", "package": "other"}]
    }));
    let found = Rust
        .extract(&options, &ws.join("site"), &Run::detached())
        .unwrap();
    let _ = std::fs::remove_dir_all(&ws);
    assert!(found.diagnostics.is_empty(), "{:?}", found.diagnostics);
    let names: Vec<String> = found.items.iter().map(|i| i.qualified("::")).collect();
    assert_eq!(names, ["my_crate", "other"]);
}

#[test]
fn cache_key_names_the_nightly() {
    let key = Rust.cache_key();
    assert!(key.starts_with(crate::NIGHTLY), "{key}");
    // The toolchain's own version follows.
    assert!(key.contains("rustc"), "{key}");
}

/// Whether process `pid` is running.
fn running(pid: u32) -> bool {
    if cfg!(windows) {
        let out = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).contains(&pid.to_string())
    } else {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .output()
            .unwrap()
            .status
            .success()
    }
}

#[test]
fn cancel_kills_cargo() {
    // A crate whose build script sleeps: cargo is running its child when
    // the run is cancelled.
    let dir =
        std::env::temp_dir().join(format!("lsdocs-apidoc-rust-cancel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    write_crate(&dir, "slow", "");
    std::fs::write(
        dir.join("build.rs"),
        "fn main() {\n    let at = std::path::Path::new(&std::env::var(\"CARGO_MANIFEST_DIR\").unwrap()).join(\"pid\");\n    std::fs::write(at, std::process::id().to_string()).unwrap();\n    std::thread::sleep(std::time::Duration::from_secs(120));\n}\n",
    )
    .unwrap();
    let pid_file = dir.join("pid");
    let started = std::time::Instant::now();
    let error = crate::cargo::document(
        &crate::cargo::CrateEntry {
            path: ".".into(),
            ..Default::default()
        },
        &dir,
        &crate::cargo::Settings {
            toolchain: crate::NIGHTLY.into(),
            target_dir: Some(PathBuf::from(target_dir()).join("cancel")),
            private: false,
        },
        &|_, _| {},
        &|| pid_file.exists(),
    )
    .err()
    .unwrap();
    assert!(started.elapsed().as_secs() < 100, "{error}");
    assert!(error.contains("cancelled"), "{error}");
    let pid: u32 = std::fs::read_to_string(&pid_file).unwrap().parse().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));
    let alive = running(pid);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!alive, "the build script (pid {pid}) is still running");
}

/// Two impls of a type may each have a method of one name: the later is
/// named by what its impl is for, so links reach both.
#[tokio::test]
async fn methods_of_one_name_have_names_of_their_own() {
    let found = extract(json!({"crates": ["tests/fixture"]}));
    let stack = find(&found.items, "geo::shapes::Stack");
    let names: Vec<String> = stack.members.iter().map(|m| m.qualified("::")).collect();
    assert_eq!(
        names,
        [
            "geo::shapes::Stack::top",
            "geo::shapes::Stack::push",
            "geo::shapes::Stack<Square, 2>::push",
            "geo::shapes::Stack::flat",
            "geo::shapes::Stack::top",
        ]
    );
    // Each doc comment has its own links, also a field's and its getter's.
    let links: Vec<&str> = stack
        .members
        .iter()
        .filter_map(|m| match &m.docs_nodes.first()?.node {
            DocNode::Role { target, .. } => Some(target.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        links,
        [
            "geo::shapes::Square",
            "geo::shapes::Circle",
            "geo::shapes::Square",
            "geo::shapes::Stack::top",
            "geo::shapes::Shed",
        ]
    );
    let page = "```{rs:auto-module} geo::shapes\n```\n\n{rs:method}`Stack::push` {rs:method}`Stack<Square, 2>::push`\n";
    let out = run_page(page).await;
    let html = format!("{:?}", out[0].0);
    for name in ["Stack", "Stack<Square, 2>"] {
        let path = ["geo", "shapes", name, "push"].map(str::to_owned);
        let id = lsdocs_apidoc::anchor("rs", &path);
        assert_eq!(html.matches(&format!("id: \"{id}\"")).count(), 1, "{id}");
        assert!(html.contains(&format!("#{id}\"")), "{id}");
    }
}

/// Also where the impl leaves out the arguments, or two are for types of
/// one name.
#[test]
fn every_method_of_one_name_has_its_own() {
    let found = extract(json!({"crates": ["tests/fixture"]}));
    let members = &find(&found.items, "geo::shapes::Crate").members;
    let found: Vec<(String, &str)> = members
        .iter()
        .map(|m| match &m.docs_nodes[0].node {
            DocNode::Role { target, .. } => (m.qualified("::"), target.as_str()),
            node => panic!("{node:?}"),
        })
        .collect();
    let expected = [
        ("geo::shapes::Crate::hold", "geo::shapes::Square"),
        ("geo::shapes::Crate<Circle>::hold", "geo::shapes::Circle"),
        ("geo::shapes::Crate<Kind>::hold", "geo::shapes::one::Kind"),
        ("geo::shapes::Crate<Kind>-2::hold", "geo::shapes::two::Kind"),
    ]
    .map(|(name, link)| (name.to_owned(), link));
    assert_eq!(found, expected);
}

/// A field and a method may have one name: a link names the kind.
#[test]
fn links_name_the_kind() {
    let found = extract(json!({"crates": ["tests/fixture"]}));
    let flat = find(&found.items, "geo::shapes::Stack::flat");
    let roles: Vec<(&str, &str)> = flat
        .docs_nodes
        .iter()
        .filter_map(|n| match &n.node {
            DocNode::Role { role, target, .. } => Some((role.as_str(), target.as_str())),
            _ => None,
        })
        .collect();
    let top = "geo::shapes::Stack::top";
    assert_eq!(roles, [("fn", top), ("field", top)]);
}

#[tokio::test]
async fn generates_pages() {
    let settings = json!({
        "crates": ["tests/fixture"], "pages": {"root": "api", "split": "class"},
    });
    let out = run_with(settings, "# Guide\n").await;
    let sources: Vec<&str> = out
        .documents
        .iter()
        .map(|(d, _)| d.source.as_str())
        .collect();
    for source in [
        "api/index.md",
        "api/geo/index.md",
        "api/geo/Point.md",
        "api/geo/shapes/index.md",
        "api/geo/shapes/Stack.md",
        "api/geo/shapes/one/Kind.md",
    ] {
        assert!(sources.contains(&source), "{source}: {sources:?}");
    }
}

/// What is changed to make a crate compile, or be there at all.
#[test]
fn failed_crate_is_looked_at_again() {
    let dir = std::env::temp_dir().join(format!("lsdocs-rs-fails-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (file, text) in [
        (
            "k/Cargo.toml",
            "[package]\nname = \"k\"\nedition = \"2021\"\n[workspace]\n",
        ),
        ("k/src/lib.rs", "pub mod foo;\n"),
        ("k/src/in/notes.txt", ""),
        ("k/target/x.rs", ""),
    ] {
        let path = dir.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let options = with_target(json!({"crates": ["k", "later/Cargo.toml", "x.json"]}));
    let found = Rust.extract(&options, &dir, &Run::detached()).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(found.diagnostics.len(), 3, "{:?}", found.diagnostics);
    assert_eq!(
        found.files,
        [
            "k",
            "k/Cargo.toml",
            "k/src",
            "k/src/in",
            "k/src/lib.rs",
            "later/Cargo.toml",
            "x.json",
        ]
    );
}

/// The types a signature names are links, by the items rustdoc says they
/// are.
#[test]
fn types_in_signatures_are_links() {
    let found = extract(json!({"crates": ["tests/fixture"]}));
    let links = |path: &str| -> Vec<String> {
        let signature = find(&found.items, path).signature.as_ref().unwrap();
        let text = signature.text.as_deref().unwrap();
        let of = |at: [u32; 2]| &text[at[0] as usize..at[1] as usize];
        let links = signature.links.iter();
        links
            .map(|l| format!("{}: {} {}", of(l.at), l.role, l.target.join("::")))
            .collect()
    };
    let point = "Point: struct geo::Point";
    assert_eq!(links("geo::Point::ORIGIN"), [point]);
    assert_eq!(
        links("geo::Point::shift"),
        ["Into: trait core::convert::Into", point]
    );
    assert_eq!(links("geo::shapes::Circle::center"), [point]);
    assert_eq!(links("geo::Area"), ["Debug: trait core::fmt::Debug"]);
    assert_eq!(
        links("geo::CopyArea"),
        ["Area: trait geo::Area", "Copy: trait core::marker::Copy"]
    );
    // On more lines, each where it is written.
    assert_eq!(
        links("geo::total"),
        [
            "Option: enum core::option::Option",
            "Result: enum core::result::Result",
            "String: struct alloc::string::String",
            "IntoIterator: trait core::iter::traits::collect::IntoIterator",
            "Area: trait geo::Area",
        ]
    );
    assert_eq!(
        links("geo::shapes::Crate"),
        ["Circle: struct geo::shapes::Circle"]
    );
    assert_eq!(links("geo::layout::to_px"), ["Px: struct geo::layout::Px"]);
    assert_eq!(links("geo::Point::new"), [""; 0]);
    // What is not a signature is only text.
    let all = serde_json::to_string(&found.items).unwrap();
    assert!(!all.contains(['\u{fdd0}', '\u{fdd1}', '\u{fdd2}']));
}

/// A signature is laid out by what is shown of it.
#[test]
fn links_do_not_count_as_width() {
    let found = extract(json!({"crates": ["tests/fixture"]}));
    assert!(!sig(&found.items, "geo::shapes::Stack::top").contains('\n'));
    assert!(sig(&found.items, "geo::total").starts_with("pub fn total<'a, I, A>(items: I, "));
}

#[tokio::test]
async fn placed_types_are_links() {
    let page = "```{rs:auto-function} geo::layout::to_px\n```\n\n```{rs:auto-struct} geo::layout::Px\n```\n";
    let out = run_page(page).await;
    let (doc, diagnostics) = &out[0];
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert!(
        links(&doc.children).contains(&"Px -> #rs.geo.layout.Px".to_owned()),
        "{:?}",
        links(&doc.children)
    );
}

/// Two crates, `dep` with items of a private module, which `user` names.
#[test]
fn links_lead_to_where_another_crate_documents_an_item() {
    let ws = std::env::temp_dir().join(format!("lsdocs-apidoc-rust-dep-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&ws);
    write_crate(&ws.join("dep"), "dep", "");
    write_crate(
        &ws.join("user"),
        "user",
        "[dependencies]\ndep = { path = \"../dep\" }\n",
    );
    let dep = "pub mod prelude { pub use crate::inner::{Al, Thing}; }\n\
        mod inner {\n    pub struct Thing;\n    pub enum Old {}\n    pub type Al = u8;\n    pub struct Hidden;\n}\n\
        pub use inner::{Al, Old as New, Thing};\n\
        /// Own.\npub fn own(a: Al, b: Thing, \u{e9}: inner::Hidden) -> Thing { b }\n";
    let user = "struct Private;\n/// See [`dep::Thing`].\n\
        #[allow(private_interfaces)]\npub fn f(a: dep::Thing, b: dep::New, c: Private) {}\n";
    std::fs::write(ws.join("dep/src/lib.rs"), dep).unwrap();
    std::fs::write(ws.join("user/src/lib.rs"), user).unwrap();
    let options = with_target(json!({"crates": ["user", "dep"]}));
    let found = Rust.extract(&options, &ws, &Run::detached()).unwrap();
    let _ = std::fs::remove_dir_all(&ws);
    assert!(found.diagnostics.is_empty(), "{:?}", found.diagnostics);
    let targets = |path: &str| -> Vec<String> {
        let links = &find(&found.items, path).signature.as_ref().unwrap().links;
        links.iter().map(|l| l.target.join("::")).collect()
    };
    assert_eq!(targets("user::f"), ["dep::Thing", "dep::New"]);
    // The shorter of two paths, whichever comes first; none to a private
    // item.
    assert_eq!(targets("dep::own"), ["dep::Al", "dep::Thing", "dep::Thing"]);
    assert!(matches!(
        &find(&found.items, "user::f").docs_nodes[0].node,
        DocNode::Role { target, .. } if target == "dep::Thing"
    ));
}

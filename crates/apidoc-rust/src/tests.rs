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
    // Hidden doctest lines go; code blocks say they are Rust. The trait
    // implementations are links to rustdoc's pages.
    let point = find(items, "geo::Point");
    assert!(
        point.docs.as_deref().unwrap().starts_with(&format!(
            "A point.\n\n# Examples\n\n{}\n\n# Trait implementations\n\n- {}\n",
            placeholder(0),
            placeholder(1)
        )),
        "{}",
        docs(items, "geo::Point")
    );
    assert_eq!(
        point.docs_nodes[1].node,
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
            role: "obj".into(),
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
        role: "obj".into(),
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
    assert!(docs(items, "geo::Area").ends_with(&format!(
        "# Implementors\n\n- {}\n- {}",
        placeholder(at - 2),
        placeholder(at - 1)
    )));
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
    let new = geo
        .descendants()
        .find(|n| {
            matches!(n, Node::Custom(c) if c.kind == "api-item"
                && matches!(c.children.first(), Some(Node::ObjectTarget(t)) if t.id == "rs.geo.Point.new"))
        })
        .unwrap();
    assert!(plain_text(std::slice::from_ref(new)).contains("Parameters"));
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
            "scope": {"list": "string"},
            "members": "boolean",
            "span": "any"
        }}
    }});
    let index = json!({"collection": {
        "name": "apidoc-rs-index",
        "shape": {"record": {
            "index": "any",
            "extracted": "any",
            "items": "any",
            "syntax": "any",
            "parsed": "any"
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
                "writes": [described, placed]
            },
            {
                "id": "generate",
                "scope": "project",
                "stage": "generate",
                "reads": [described, placed],
                "writes": [index, link_targets, link_roles]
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
        json!([{"name": "custom:api-item", "override": true}])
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
            role: "obj".into(),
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
fn fenced_code_becomes_a_code_block_without_hidden_lines() {
    let found = extract(json!({"crates": ["tests/fixture"]}));
    let point = find(&found.items, "geo::Point");
    // The block is the first node; the trait implementations follow.
    assert!(
        point
            .docs
            .as_deref()
            .unwrap()
            .starts_with(&format!("A point.\n\n# Examples\n\n{}\n\n", placeholder(0)))
    );
    assert_eq!(
        point.docs_nodes[0].node,
        DocNode::CodeBlock {
            language: Some("rust".into()),
            code: "let p = Point::new(1.0, 2.0);\nassert_eq!(p.x, 1.0);".into()
        }
    );
    assert!(
        point.docs_nodes[0]
            .original
            .starts_with("```\n# use geo::Point;")
    );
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

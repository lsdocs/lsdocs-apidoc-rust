//! rustdoc's JSON (a [`Crate`]) to API items.
//!
//! What a crate's public modules hold is documented where it is; an item
//! re-exported from a private module (`pub use inner::Thing`, or a glob)
//! is documented where it is re-exported, under the name it has there, as
//! rustdoc's pages do. Re-exports of items documented elsewhere (in the
//! crate, or another crate) are items of their own that link to them.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use lsdocs_apidoc::marks::{self, plain};
use lsdocs_apidoc::{
    DocNode, Item, ItemKind, Location, Param, ParamKind, RecordedNode, Signature, Visibility,
    docs_map_of_lines,
};
use rustdoc_types::{
    Crate, GenericParamDefKind, Id, Impl, ItemEnum, ItemKind as RdKind, StructKind, Type,
    VariantKind, Visibility as RdVisibility,
};

use crate::docs::{self, Target};
use crate::lines::Sources;
use crate::types;

/// Values longer than this are cut (`...`).
const MAX_VALUE: usize = 80;

/// Signatures longer than this put each parameter on its own line.
const MAX_LINE: usize = 100;

/// An item: its path, which items of other kinds may have too (a field and
/// its getter), and its kind.
type Key = (Vec<String>, ItemKind);

fn key(item: &Item) -> Key {
    (item.path.clone(), item.kind.clone())
}

/// One crate's items, before its doc comments are rewritten.
pub(crate) struct Extracted {
    /// The crate's root module, everything inside.
    pub root: Item,
    /// The files its items are in, as rustdoc names them.
    pub files: Vec<String>,
    /// Where each item was documented, by rustdoc id.
    documented: HashMap<Id, Vec<String>>,
    /// The rustdoc id of each documented item.
    ids: HashMap<Key, Id>,
    /// The sections added after items' doc comments (trait
    /// implementations, implementors): titles and texts.
    sections: HashMap<Key, Vec<(String, String)>>,
    /// The re-export notes of items.
    notes: HashMap<Key, String>,
}

/// The crate's items.
pub(crate) fn extract(krate: &Crate) -> Option<Extracted> {
    let mut walker = Walker {
        krate,
        reachable: HashSet::new(),
        documented: HashMap::new(),
        ids: HashMap::new(),
        sections: HashMap::new(),
        notes: HashMap::new(),
        files: BTreeMap::new(),
        inlining: Vec::new(),
    };
    walker.reach(&krate.root);
    let root = walker.item(&krate.root, &[], None)?;
    Some(Extracted {
        root,
        files: walker.files.into_keys().collect(),
        documented: walker.documented,
        ids: walker.ids,
        sections: walker.sections,
        notes: walker.notes,
    })
}

/// Rewrites the doc comments of every crate's items, now that it is known
/// where each item is documented: intra-doc links become nodes behind
/// placeholders (roles to items documented in any of the crates, links to
/// rustdoc pages for others), and the docs map follows. `root` is the
/// project directory, which the items' files are relative to.
pub(crate) fn finish(crates: Vec<(Crate, Extracted)>, root: &Path) -> Vec<Item> {
    let names = Names::of(&crates);
    let mut sources = Sources::new(root);
    let mut out = Vec::new();
    for (krate, extracted) in &crates {
        let mut root = extracted.root.clone();
        rewrite(&mut root, krate, extracted, &names, &mut sources);
        out.push(root);
    }
    out
}

/// What the documented crates call their items.
struct Names {
    crates: HashSet<String>,
    /// Where the items are documented that are defined elsewhere (in a
    /// private module), by the path and role other crates know them by.
    exported: HashMap<(Vec<String>, &'static str), Vec<String>>,
}

impl Names {
    fn of(crates: &[(Crate, Extracted)]) -> Self {
        let mut exported = HashMap::new();
        for (krate, extracted) in crates {
            for (id, path) in &extracted.documented {
                if let Some(summary) = krate.paths.get(id)
                    && summary.path != *path
                {
                    let known = (summary.path.clone(), role(Some(summary.kind)));
                    exported.insert(known, path.clone());
                }
            }
        }
        let names = crates.iter().filter_map(|(_, e)| e.root.path.first());
        Self {
            crates: names.cloned().collect(),
            exported,
        }
    }

    /// The path of the item of `kind` another crate knows as `path`.
    fn path(&self, path: &[String], kind: RdKind) -> Vec<String> {
        let exported = self.exported.get(&(path.to_vec(), role(Some(kind))));
        exported.cloned().unwrap_or_else(|| path.to_vec())
    }
}

fn rewrite(
    item: &mut Item,
    krate: &Crate,
    extracted: &Extracted,
    names: &Names,
    sources: &mut Sources,
) {
    let key = key(item);
    let links = extracted
        .ids
        .get(&key)
        .and_then(|id| krate.index.get(id))
        .map(|i| &i.links);
    let resolve = |dest: &str| -> Option<Target> {
        let id = links?.get(dest)?;
        Some(target(krate, extracted, names, id))
    };
    let original = item.docs.take();
    let line_starts = match (&original, &item.location) {
        (Some(docs), Some(location)) => sources.docs_lines(location, docs),
        _ => Vec::new(),
    };
    let mut nodes: Vec<RecordedNode> = Vec::new();
    let mut text = String::new();
    let mut map = Vec::new();
    if let Some(original) = &original {
        let cleaned = docs::clean(original, &mut nodes, &resolve);
        if !line_starts.is_empty() {
            map = docs::through(
                &cleaned.segments,
                &docs_map_of_lines(original, &line_starts),
            );
        }
        text = cleaned.text;
    }
    if let Some(note) = extracted.notes.get(&key) {
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(&docs::note(
            &mut nodes,
            DocNode::Paragraph { text: note.clone() },
            note,
        ));
    }
    // rustdoc resolves no links in a deprecation note: they are their text.
    // Other brackets (`v[i]`) are not links.
    if let Some(note) = &mut item.deprecated {
        *note = docs::clean(note, &mut nodes, &|dest| {
            let written = dest.starts_with('`') || note.contains(&format!("]({dest})"));
            (written && !dest.contains("://")).then_some(Target::Text)
        })
        .text;
    }
    for (title, added) in extracted.sections.get(&key).into_iter().flatten() {
        let added = docs::clean(added, &mut nodes, &|dest| {
            Some(match dest.parse::<u32>() {
                Ok(n) => target(krate, extracted, names, &Id(n)),
                Err(_) => Target::Text,
            })
        });
        item.sections.push((title.clone(), added.text));
    }
    if text.trim().is_empty() {
        item.docs = None;
    } else {
        item.docs = Some(text);
        item.docs_map = map;
    }
    item.docs_nodes = nodes;
    if let Some(signature) = &mut item.signature {
        signature.links.retain_mut(|link| {
            let id = link.target.first().and_then(|id| id.parse().ok());
            let Some((path, kind)) = id.and_then(|id| named(krate, extracted, names, &Id(id)))
            else {
                return false;
            };
            link.target = path;
            role(kind).clone_into(&mut link.role);
            true
        });
    }
    for member in &mut item.members {
        rewrite(member, krate, extracted, names, sources);
    }
}

/// The path and kind of the item a signature names: where it is documented,
/// or its own in another crate. None for a private one.
fn named(
    krate: &Crate,
    extracted: &Extracted,
    names: &Names,
    id: &Id,
) -> Option<(Vec<String>, Option<RdKind>)> {
    if let Some(path) = extracted.documented.get(id) {
        let kind = krate.index.get(id).map(|i| i.inner.item_kind());
        return Some((path.clone(), kind));
    }
    let summary = krate.paths.get(id).filter(|s| s.crate_id != 0)?;
    Some((names.path(&summary.path, summary.kind), Some(summary.kind)))
}

/// What rustdoc's item `id` is to a link.
fn target(krate: &Crate, extracted: &Extracted, names: &Names, id: &Id) -> Target {
    if let Some(path) = extracted.documented.get(id) {
        let kind = krate.index.get(id).map(|i| i.inner.item_kind());
        return Target::Item(path.clone(), role(kind));
    }
    let Some(summary) = krate.paths.get(id) else {
        return Target::Text;
    };
    if summary.crate_id == 0 {
        return Target::Text;
    }
    let Some(external) = krate.external_crates.get(&summary.crate_id) else {
        return Target::Text;
    };
    if names.crates.contains(&external.name) {
        let path = names.path(&summary.path, summary.kind);
        return Target::Item(path, role(Some(summary.kind)));
    }
    match url(external, &summary.path, &summary.kind) {
        Some(url) => Target::Url(url),
        None => Target::Text,
    }
}

/// The role that names an item of `kind`: a struct's field and its method
/// may have one name, and so may a module and a function.
fn role(kind: Option<RdKind>) -> &'static str {
    match kind {
        Some(RdKind::Module) => "mod",
        Some(RdKind::Struct) => "struct",
        Some(RdKind::Enum) => "enum",
        Some(RdKind::Union) => "union",
        Some(RdKind::Trait | RdKind::TraitAlias) => "trait",
        Some(RdKind::Function) => "fn",
        Some(RdKind::StructField) => "field",
        Some(RdKind::Variant) => "variant",
        Some(RdKind::Static) => "static",
        Some(RdKind::Constant | RdKind::AssocConst) => "const",
        Some(RdKind::TypeAlias | RdKind::AssocType | RdKind::ExternType) => "type",
        Some(RdKind::Macro | RdKind::ProcAttribute | RdKind::ProcDerive) => "macro",
        _ => "obj",
    }
}

/// The address of another crate's item on its rustdoc pages: its own
/// `html_root_url` (the standard library's stable docs for its crates), or
/// docs.rs.
fn url(external: &rustdoc_types::ExternalCrate, path: &[String], kind: &RdKind) -> Option<String> {
    let mut root = match &external.html_root_url {
        Some(url) => url.replace("doc.rust-lang.org/nightly/", "doc.rust-lang.org/stable/"),
        None => format!("https://docs.rs/{}/latest/", external.name),
    };
    if !root.ends_with('/') {
        root.push('/');
    }
    let (name, dirs) = path.split_last()?;
    let dirs = dirs.join("/");
    let prefix = match kind {
        RdKind::Module => return Some(format!("{root}{}/index.html", path.join("/"))),
        RdKind::Variant | RdKind::StructField | RdKind::AssocConst | RdKind::AssocType => {
            let (parent, outer) = dirs.rsplit_once('/')?;
            let fragment = match kind {
                RdKind::Variant => "variant",
                RdKind::StructField => "structfield",
                RdKind::AssocConst => "associatedconstant",
                _ => "associatedtype",
            };
            // The parent's kind is not known; enums have variants.
            let parent_kind = if *kind == RdKind::Variant {
                "enum"
            } else {
                "struct"
            };
            return Some(format!(
                "{root}{parent}/{parent_kind}.{outer}.html#{fragment}.{name}"
            ));
        }
        RdKind::Struct => "struct",
        RdKind::Enum => "enum",
        RdKind::Union => "union",
        RdKind::Trait => "trait",
        RdKind::TraitAlias => "traitalias",
        RdKind::Function => "fn",
        RdKind::TypeAlias => "type",
        RdKind::Constant => "constant",
        RdKind::Static => "static",
        RdKind::Macro => "macro",
        RdKind::ProcAttribute => "attr",
        RdKind::ProcDerive => "derive",
        RdKind::Primitive => "primitive",
        RdKind::Keyword => "keyword",
        RdKind::ExternType => "foreigntype",
        _ => return None,
    };
    Some(format!("{root}{dirs}/{prefix}.{name}.html"))
}

struct Walker<'a> {
    krate: &'a Crate,
    /// Items public modules hold directly (not through a re-export).
    reachable: HashSet<Id>,
    documented: HashMap<Id, Vec<String>>,
    ids: HashMap<Key, Id>,
    sections: HashMap<Key, Vec<(String, String)>>,
    notes: HashMap<Key, String>,
    files: BTreeMap<String, ()>,
    /// Modules being inlined (glob re-exports), against cycles.
    inlining: Vec<Id>,
}

impl Walker<'_> {
    /// Notes what public modules hold directly, from `module` down.
    fn reach(&mut self, module: &Id) {
        let Some(ItemEnum::Module(m)) = self.krate.index.get(module).map(|i| &i.inner) else {
            return;
        };
        for id in &m.items {
            let Some(item) = self.krate.index.get(id) else {
                continue;
            };
            match &item.inner {
                ItemEnum::Use(_) => {}
                ItemEnum::Module(inner) if !inner.is_stripped => {
                    self.reachable.insert(*id);
                    self.reach(id);
                }
                ItemEnum::Module(_) => {}
                _ => {
                    self.reachable.insert(*id);
                }
            }
        }
    }

    /// The items a module holds, re-exports resolved.
    fn module_items(&mut self, ids: &[Id], path: &[String]) -> Vec<Item> {
        let mut out = Vec::new();
        for id in ids {
            let Some(item) = self.krate.index.get(id) else {
                continue;
            };
            match &item.inner {
                ItemEnum::Use(u) => out.extend(self.reexport(id, u, path)),
                ItemEnum::Module(m) if m.is_stripped => {}
                ItemEnum::Impl(_) | ItemEnum::ExternCrate { .. } | ItemEnum::Primitive(_) => {}
                _ => out.extend(self.item(id, path, None)),
            }
        }
        out
    }

    /// A `pub use`: the item itself if it is not documented anywhere else
    /// (or, for a glob, the items of the module), else an item that links
    /// to it.
    fn reexport(&mut self, id: &Id, u: &rustdoc_types::Use, path: &[String]) -> Vec<Item> {
        let target = u.id.and_then(|t| self.krate.index.get(&t).map(|_| t));
        if u.is_glob {
            let Some(target) = target else {
                return Vec::new();
            };
            if self.reachable.contains(&target) || self.inlining.contains(&target) {
                return Vec::new();
            }
            let Some(ItemEnum::Module(m)) = self.krate.index.get(&target).map(|i| &i.inner) else {
                return Vec::new();
            };
            self.inlining.push(target);
            let items = self.module_items(&m.items.clone(), path);
            self.inlining.pop();
            return items;
        }
        if let Some(target) = target
            && !self.reachable.contains(&target)
            && self.krate.index.get(&target).map(|i| i.crate_id) == Some(0)
        {
            return self
                .item(&target, path, Some(&u.name))
                .into_iter()
                .collect();
        }
        // A re-export of something documented elsewhere.
        let mut full = path.to_vec();
        full.push(u.name.clone());
        let mut item = Item::new(ItemKind::Other("re-export".into()), full.clone());
        // It is what it re-exports, as rustdoc's disambiguators see it.
        item.construct =
            u.id.and_then(|t| {
                self.krate
                    .index
                    .get(&t)
                    .map(|i| i.inner.item_kind())
                    .or_else(|| self.krate.paths.get(&t).map(|s| s.kind))
            })
            .and_then(|k| construct(&k))
            .map(str::to_owned);
        let last = u.source.rsplit("::").next().unwrap_or(&u.source);
        let text = if last == u.name {
            format!("pub use {};", u.source)
        } else {
            format!("pub use {} as {};", u.source, u.name)
        };
        item.signature = Some(Signature {
            text: Some(text),
            ..Signature::default()
        });
        if let Some(own) = self.krate.index.get(id) {
            item.docs.clone_from(&own.docs);
            item.location = self.location(own);
        }
        if let Some(target) = u.id {
            item.reexport_of = self
                .documented
                .get(&target)
                .cloned()
                .or_else(|| self.krate.paths.get(&target).map(|s| s.path.clone()));
            let shown = item
                .reexport_of
                .as_ref()
                .map_or_else(|| u.source.clone(), |path| path.join("::"));
            self.notes
                .insert(key(&item), format!("Re-export of {shown}."));
        }
        self.ids.insert(key(&item), *id);
        vec![item]
    }

    fn location(&mut self, item: &rustdoc_types::Item) -> Option<Location> {
        if item.crate_id != 0 {
            return None;
        }
        let span = item.span.as_ref()?;
        let file = span.filename.to_string_lossy().replace('\\', "/");
        self.files.insert(file.clone(), ());
        Some(Location {
            file,
            line: u32::try_from(span.begin.0).ok(),
        })
    }

    /// The item `id`, at `path` (its parent's), named `name` or its own.
    fn item(&mut self, id: &Id, path: &[String], name: Option<&str>) -> Option<Item> {
        let krate = self.krate;
        let source = krate.index.get(id)?;
        let name = name.or(source.name.as_deref())?.to_owned();
        let mut full = path.to_vec();
        full.push(name.clone());
        let vis = visibility(&source.visibility);
        let pub_ = match &source.visibility {
            RdVisibility::Public => "pub ".to_owned(),
            RdVisibility::Default => String::new(),
            RdVisibility::Crate => "pub(crate) ".to_owned(),
            RdVisibility::Restricted { path, .. } => format!("pub(in {path}) "),
        };
        let mut item = match &source.inner {
            ItemEnum::Module(m) => {
                let mut item = Item::new(ItemKind::Module, full.clone());
                item.signature = Some(text(if m.is_crate {
                    format!("crate {name}")
                } else {
                    format!("{pub_}mod {name}")
                }));
                self.document(*id, &full);
                item.members = self.module_items(&m.items, &full);
                item
            }
            ItemEnum::Struct(s) => {
                let mut item = Item::new(ItemKind::Struct, full.clone());
                let generics = types::params(&s.generics);
                let where_ = types::where_clause(&s.generics);
                let text = match &s.kind {
                    StructKind::Unit => format!("{pub_}struct {name}{generics}{where_};"),
                    StructKind::Tuple(fields) => format!(
                        "{pub_}struct {name}{generics}({}){where_};",
                        self.tuple_fields(fields)
                    ),
                    StructKind::Plain {
                        has_stripped_fields,
                        fields,
                    } => {
                        let body = if *has_stripped_fields && fields.is_empty() {
                            " { /* private fields */ }"
                        } else {
                            ""
                        };
                        format!("{pub_}struct {name}{generics}{where_}{body}")
                    }
                };
                item.signature = Some(generic(text, &s.generics));
                self.document(*id, &full);
                match &s.kind {
                    StructKind::Plain { fields, .. } => {
                        item.members = fields
                            .iter()
                            .filter_map(|f| self.item(f, &full, None))
                            .collect();
                    }
                    StructKind::Tuple(fields) => {
                        item.members = self.documented_tuple_fields(fields, &full);
                    }
                    StructKind::Unit => {}
                }
                self.impls(&mut item, &s.impls);
                item
            }
            ItemEnum::Union(u) => {
                let mut item = Item::new(ItemKind::Union, full.clone());
                item.signature = Some(generic(
                    format!(
                        "{pub_}union {name}{}{}",
                        types::params(&u.generics),
                        types::where_clause(&u.generics)
                    ),
                    &u.generics,
                ));
                self.document(*id, &full);
                item.members = u
                    .fields
                    .iter()
                    .filter_map(|f| self.item(f, &full, None))
                    .collect();
                self.impls(&mut item, &u.impls);
                item
            }
            ItemEnum::StructField(t) => {
                let mut item = Item::new(ItemKind::Field, full.clone());
                item.ty = Some(plain(&types::ty(t)));
                item.signature = Some(text(format!("{pub_}{name}: {}", types::ty(t))));
                item
            }
            ItemEnum::Enum(e) => {
                let mut item = Item::new(ItemKind::Enum, full.clone());
                let body = if e.has_stripped_variants && e.variants.is_empty() {
                    " { /* private variants */ }"
                } else {
                    ""
                };
                item.signature = Some(generic(
                    format!(
                        "{pub_}enum {name}{}{}{body}",
                        types::params(&e.generics),
                        types::where_clause(&e.generics)
                    ),
                    &e.generics,
                ));
                self.document(*id, &full);
                item.members = e
                    .variants
                    .iter()
                    .filter_map(|v| self.item(v, &full, None))
                    .collect();
                self.impls(&mut item, &e.impls);
                item
            }
            ItemEnum::Variant(v) => {
                let mut item = Item::new(ItemKind::Variant, full.clone());
                let mut text = name.clone();
                match &v.kind {
                    VariantKind::Plain => {}
                    VariantKind::Tuple(fields) => {
                        text.push_str(&format!("({})", self.tuple_fields(fields)));
                        item.members = self.documented_tuple_fields(fields, &full);
                    }
                    VariantKind::Struct {
                        fields,
                        has_stripped_fields,
                    } => {
                        let mut shown: Vec<String> = fields
                            .iter()
                            .filter_map(|f| krate.index.get(f))
                            .filter_map(|f| match &f.inner {
                                ItemEnum::StructField(t) => Some(format!(
                                    "{}: {}",
                                    f.name.as_deref().unwrap_or("_"),
                                    types::ty(t)
                                )),
                                _ => None,
                            })
                            .collect();
                        if *has_stripped_fields {
                            shown.push("..".into());
                        }
                        text.push_str(&format!(" {{ {} }}", shown.join(", ")));
                        item.members = fields
                            .iter()
                            .filter(|f| krate.index.get(f).is_some_and(|f| f.docs.is_some()))
                            .filter_map(|f| self.item(f, &full, None))
                            .collect();
                    }
                }
                if let Some(d) = &v.discriminant {
                    text.push_str(&format!(" = {}", d.expr));
                    item.value = Some(d.value.clone());
                }
                item.signature = Some(self::text(text));
                item
            }
            ItemEnum::Function(f) => {
                let inputs = types::inputs(&f.sig);
                let receiver = f.sig.inputs.first().is_some_and(|(n, _)| n == "self");
                let kind = if receiver {
                    ItemKind::Method
                } else {
                    ItemKind::Function
                };
                let mut item = Item::new(kind, full.clone());
                let head = format!(
                    "{pub_}{}fn {name}{}",
                    types::header(&f.header),
                    types::params(&f.generics)
                );
                let output = f
                    .sig
                    .output
                    .as_ref()
                    .map(|t| format!(" -> {}", types::ty(t)))
                    .unwrap_or_default();
                let written: Vec<&str> = inputs.iter().map(|(_, w)| w.as_str()).collect();
                let one_line = format!("{head}({}){output}", written.join(", "));
                let mut text = if plain(&one_line).len() > MAX_LINE {
                    format!("{head}(\n    {},\n){output}", written.join(",\n    "))
                } else {
                    one_line
                };
                text.push_str(&types::where_clause(&f.generics));
                let mut modifiers = Vec::new();
                for (on, word) in [
                    (f.header.is_const, "const"),
                    (f.header.is_async, "async"),
                    (f.header.is_unsafe, "unsafe"),
                ] {
                    if on {
                        modifiers.push(word.to_owned());
                    }
                }
                item.signature = Some(Signature {
                    generics: types::param_list(&f.generics),
                    params: f
                        .sig
                        .inputs
                        .iter()
                        .map(|(n, t)| Param {
                            name: n.clone(),
                            ty: Some(plain(&types::ty(t))),
                            default: None,
                            kind: if n == "self" {
                                ParamKind::Receiver
                            } else {
                                ParamKind::Normal
                            },
                        })
                        .collect(),
                    returns: f.sig.output.as_ref().map(|t| plain(&types::ty(t))),
                    modifiers,
                    ..linked(&text)
                });
                item
            }
            ItemEnum::Trait(t) => {
                let mut item = Item::new(ItemKind::Trait, full.clone());
                let supertraits = if t.bounds.is_empty() {
                    String::new()
                } else {
                    format!(": {}", types::bounds(&t.bounds))
                };
                item.bases = t
                    .bounds
                    .iter()
                    .map(|b| plain(&types::bounds(std::slice::from_ref(b))))
                    .collect();
                item.signature = Some(generic(
                    format!(
                        "{pub_}{}{}trait {name}{}{supertraits}{}",
                        if t.is_unsafe { "unsafe " } else { "" },
                        if t.is_auto { "auto " } else { "" },
                        types::params(&t.generics),
                        types::where_clause(&t.generics)
                    ),
                    &t.generics,
                ));
                self.document(*id, &full);
                item.members = t
                    .items
                    .iter()
                    .filter_map(|i| self.item(i, &full, None))
                    .collect();
                // Trait methods: `;` when required, `{ ... }` when provided.
                for (member, mid) in item.members.iter_mut().zip(&t.items) {
                    if let Some(ItemEnum::Function(f)) = krate.index.get(mid).map(|i| &i.inner)
                        && let Some(sig) = &mut member.signature
                        && let Some(text) = &mut sig.text
                    {
                        text.push_str(if f.has_body { " { ... }" } else { ";" });
                    }
                }
                self.implementors(&item, &t.implementations);
                item
            }
            ItemEnum::TraitAlias(t) => {
                let mut item = Item::new(ItemKind::Other("trait alias".into()), full.clone());
                item.construct = Some("trait".into());
                item.signature = Some(text(format!(
                    "{pub_}trait {name}{} = {}{};",
                    types::params(&t.generics),
                    types::bounds(&t.params),
                    types::where_clause(&t.generics)
                )));
                item
            }
            ItemEnum::TypeAlias(t) => {
                let mut item = Item::new(ItemKind::TypeAlias, full.clone());
                item.ty = Some(plain(&types::ty(&t.type_)));
                item.signature = Some(generic(
                    format!(
                        "{pub_}type {name}{}{} = {};",
                        types::params(&t.generics),
                        types::where_clause(&t.generics),
                        types::ty(&t.type_)
                    ),
                    &t.generics,
                ));
                item
            }
            ItemEnum::Constant { type_, const_ } => {
                let mut item = Item::new(ItemKind::Constant, full.clone());
                let value = if const_.expr == "_" {
                    const_.value.clone().unwrap_or_else(|| "_".into())
                } else {
                    const_.expr.clone()
                };
                let value = cut(&value);
                item.ty = Some(plain(&types::ty(type_)));
                item.value = Some(value.clone());
                item.signature = Some(text(format!(
                    "{pub_}const {name}: {} = {value};",
                    types::ty(type_)
                )));
                item
            }
            ItemEnum::Static(s) => {
                let mut item = Item::new(ItemKind::Variable, full.clone());
                item.construct = Some("static".into());
                item.ty = Some(plain(&types::ty(&s.type_)));
                let value = cut(&s.expr);
                let value = if value.is_empty() {
                    String::new()
                } else {
                    format!(" = {value}")
                };
                item.signature = Some(text(format!(
                    "{pub_}static {}{name}: {}{value};",
                    if s.is_mutable { "mut " } else { "" },
                    types::ty(&s.type_)
                )));
                item
            }
            ItemEnum::ExternType => {
                let mut item = Item::new(ItemKind::Other("extern type".into()), full.clone());
                item.construct = Some("type-alias".into());
                item.signature = Some(text(format!("{pub_}type {name};")));
                item
            }
            ItemEnum::Macro(source) => {
                let mut item = Item::new(ItemKind::Macro, full.clone());
                item.signature = Some(text(source.clone()));
                item
            }
            ItemEnum::ProcMacro(p) => {
                use rustdoc_types::MacroKind;
                let (kind, text) = match p.kind {
                    MacroKind::Bang => {
                        (ItemKind::Macro, format!("{name}!() {{ /* proc-macro */ }}"))
                    }
                    MacroKind::Attr => (
                        ItemKind::Other("attribute macro".into()),
                        format!("#[{name}]"),
                    ),
                    MacroKind::Derive => {
                        let mut text = format!("#[derive({name})]");
                        if !p.helpers.is_empty() {
                            text.push_str(&format!(
                                "\n// helper attributes: {}",
                                p.helpers
                                    .iter()
                                    .map(|h| format!("#[{h}]"))
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            ));
                        }
                        (ItemKind::Other("derive macro".into()), text)
                    }
                };
                let mut item = Item::new(kind, full.clone());
                // `macro@` takes every macro.
                item.construct = Some("macro".into());
                item.signature = Some(self::text(text));
                item
            }
            ItemEnum::AssocConst { type_, value, .. } => {
                let mut item = Item::new(ItemKind::Constant, full.clone());
                item.ty = Some(plain(&types::ty(type_)));
                let value = value
                    .as_deref()
                    .filter(|v| *v != "_")
                    .map(|v| format!(" = {}", cut(v)))
                    .unwrap_or_default();
                item.signature = Some(text(format!(
                    "{pub_}const {name}: {}{value};",
                    types::ty(type_)
                )));
                item
            }
            ItemEnum::AssocType {
                generics,
                bounds,
                type_,
                ..
            } => {
                let mut item = Item::new(ItemKind::TypeAlias, full.clone());
                let mut text = format!("type {name}{}", types::params(generics));
                if !bounds.is_empty() {
                    text.push_str(&format!(": {}", types::bounds(bounds)));
                }
                text.push_str(&types::where_clause(generics));
                if let Some(t) = type_ {
                    item.ty = Some(plain(&types::ty(t)));
                    text.push_str(&format!(" = {}", types::ty(t)));
                }
                text.push(';');
                item.signature = Some(self::text(text));
                item
            }
            ItemEnum::Use(_)
            | ItemEnum::Impl(_)
            | ItemEnum::ExternCrate { .. }
            | ItemEnum::Primitive(_) => return None,
        };
        item.visibility = vis;
        item.docs.clone_from(&source.docs);
        item.location = self.location(source);
        if let Some(deprecation) = &source.deprecation {
            item.deprecated = Some(match (&deprecation.since, &deprecation.note) {
                (Some(since), Some(note)) => format!("Since {since}: {note}"),
                (Some(since), None) => format!("Since {since}."),
                (None, Some(note)) => note.clone(),
                (None, None) => String::new(),
            });
        }
        // A field has its struct's deprecation if it has none of its own:
        // said once.
        for field in item
            .members
            .iter_mut()
            .filter(|m| m.kind == ItemKind::Field && m.deprecated == item.deprecated)
        {
            field.deprecated = None;
        }
        self.document(*id, &full);
        self.ids.insert(key(&item), *id);
        Some(item)
    }

    /// Notes where an item is documented: at the shortest of its paths, if
    /// it is re-exported more than once.
    fn document(&mut self, id: Id, path: &[String]) {
        let known = self.documented.get(&id);
        if known.is_none_or(|known| path.len() < known.len()) {
            self.documented.insert(id, path.to_vec());
        }
    }

    /// Adds a section after an item's doc comment.
    fn add(&mut self, item: &Item, title: &str, lines: &[String]) {
        self.sections
            .entry(key(item))
            .or_default()
            .push((title.to_owned(), lines.join("\n")));
    }

    /// A tuple's fields, as written in it: `pub T, _`.
    fn tuple_fields(&self, fields: &[Option<Id>]) -> String {
        fields
            .iter()
            .map(|f| match f.and_then(|f| self.krate.index.get(&f)) {
                Some(field) => match &field.inner {
                    ItemEnum::StructField(t) => {
                        let pub_ = if field.visibility == RdVisibility::Public {
                            "pub "
                        } else {
                            ""
                        };
                        format!("{pub_}{}", types::ty(t))
                    }
                    _ => "_".into(),
                },
                None => "_".into(),
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// A tuple's documented fields, as members (`0`, `1`, ...).
    fn documented_tuple_fields(&mut self, fields: &[Option<Id>], path: &[String]) -> Vec<Item> {
        fields
            .iter()
            .flatten()
            .filter(|f| self.krate.index.get(f).is_some_and(|f| f.docs.is_some()))
            .filter_map(|f| self.item(f, path, None))
            .collect()
    }

    /// A type's impls: inherent ones' items become its members; the traits
    /// it implements are listed in its documentation. Impls for different
    /// arguments (`Stack<Circle>`, `Stack<Square>`) may have items of one
    /// name: the later is `Stack<Square>::push`, so each has its own path.
    fn impls(&mut self, item: &mut Item, impls: &[Id]) {
        let mut traits: Vec<String> = Vec::new();
        let mut taken: HashSet<Vec<String>> = HashSet::new();
        for id in impls {
            let Some(ItemEnum::Impl(imp)) = self.krate.index.get(id).map(|i| &i.inner) else {
                continue;
            };
            if imp.is_synthetic || imp.blanket_impl.is_some() {
                continue;
            }
            match &imp.trait_ {
                None => {
                    let mut own = item.path.clone();
                    if let Some(last) = own.last_mut() {
                        last.push_str(&self.arguments(&imp.for_));
                    }
                    for id in &imp.items {
                        let Some(name) = self.krate.index.get(id).and_then(|i| i.name.clone())
                        else {
                            continue;
                        };
                        let free = |path: &Vec<String>| {
                            !taken
                                .contains(&path.iter().chain([&name]).cloned().collect::<Vec<_>>())
                        };
                        // Arguments of one name from different modules are
                        // numbered.
                        let numbered = (2..).map(|n| {
                            let mut path = own.clone();
                            if let Some(last) = path.last_mut() {
                                last.push_str(&format!("-{n}"));
                            }
                            path
                        });
                        let path = [item.path.clone(), own.clone()]
                            .into_iter()
                            .chain(numbered)
                            .find(free);
                        if let Some(member) = path.and_then(|path| self.item(id, &path, None)) {
                            taken.insert(member.path.clone());
                            item.members.push(member);
                        }
                    }
                }
                Some(trait_) => {
                    item.bases.push(plain(&types::path(trait_)));
                    traits.push(impl_line(imp, trait_));
                }
            }
        }
        if !traits.is_empty() {
            self.add(item, "Trait implementations", &traits);
        }
    }

    /// The generic arguments of the type an impl is for, `<Square, 2>`: the
    /// defaults of its parameters if the impl leaves them out.
    fn arguments(&self, for_: &Type) -> String {
        if let Some((_, arguments)) = plain(&types::ty(for_)).split_once('<') {
            return format!("<{arguments}");
        }
        let Type::ResolvedPath(path) = for_ else {
            return String::new();
        };
        let generics = match self.krate.index.get(&path.id).map(|i| &i.inner) {
            Some(ItemEnum::Struct(s)) => &s.generics,
            Some(ItemEnum::Enum(e)) => &e.generics,
            Some(ItemEnum::Union(u)) => &u.generics,
            _ => return String::new(),
        };
        let defaults: Vec<String> = generics
            .params
            .iter()
            .filter_map(|p| match &p.kind {
                GenericParamDefKind::Type { default, .. } => {
                    default.as_ref().map(|t| plain(&types::ty(t)))
                }
                GenericParamDefKind::Const { default, .. } => default.clone(),
                GenericParamDefKind::Lifetime { .. } => None,
            })
            .collect();
        if defaults.is_empty() {
            String::new()
        } else {
            format!("<{}>", defaults.join(", "))
        }
    }

    /// Lists the types implementing a trait in its documentation.
    fn implementors(&mut self, item: &Item, impls: &[Id]) {
        let lines: Vec<String> = impls
            .iter()
            .filter_map(|id| match self.krate.index.get(id).map(|i| &i.inner) {
                Some(ItemEnum::Impl(imp)) if !imp.is_synthetic => {
                    let shown = plain(&types::ty(&imp.for_));
                    Some(match &imp.for_ {
                        Type::ResolvedPath(p) => {
                            format!(
                                "- {}[`{shown}`]({}){}",
                                negative(imp),
                                p.id.0,
                                generics_of(imp)
                            )
                        }
                        _ => format!("- {}`{shown}`{}", negative(imp), generics_of(imp)),
                    })
                }
                _ => None,
            })
            .collect();
        if !lines.is_empty() {
            self.add(item, "Implementors", &lines);
        }
    }
}

/// The construct of an item of rustdoc's `kind`: none for what is not
/// documented as an item (primitive types, keywords, impls, ...).
fn construct(kind: &RdKind) -> Option<&'static str> {
    Some(match kind {
        RdKind::Module => "module",
        RdKind::Struct => "struct",
        RdKind::Enum => "enum",
        RdKind::Variant => "variant",
        RdKind::Union => "union",
        RdKind::StructField => "field",
        RdKind::Trait | RdKind::TraitAlias => "trait",
        RdKind::Function => "function",
        RdKind::TypeAlias | RdKind::ExternType | RdKind::AssocType => "type-alias",
        RdKind::Constant | RdKind::AssocConst => "constant",
        RdKind::Static => "static",
        RdKind::Macro | RdKind::ProcAttribute | RdKind::ProcDerive => "macro",
        _ => return None,
    })
}

fn negative(imp: &Impl) -> &'static str {
    if imp.is_negative { "!" } else { "" }
}

fn generics_of(imp: &Impl) -> String {
    let params = plain(&types::params(&imp.generics));
    if params.is_empty() {
        String::new()
    } else {
        format!(" (`impl{params}`)")
    }
}

/// A trait implementation, as a list item linking to the trait: rustdoc
/// ids stand in for destinations (`[`Clone`](17)`), resolved later.
fn impl_line(imp: &Impl, trait_: &rustdoc_types::Path) -> String {
    format!(
        "- {}[`{}`]({}){}",
        negative(imp),
        plain(&types::path(trait_)),
        trait_.id.0,
        generics_of(imp)
    )
}

fn visibility(v: &RdVisibility) -> Visibility {
    match v {
        RdVisibility::Public | RdVisibility::Default => Visibility::Public,
        RdVisibility::Crate | RdVisibility::Restricted { .. } => Visibility::Internal,
    }
}

fn text(text: String) -> Signature {
    linked(&text)
}

/// A signature of what `written` says. Its links' targets are rustdoc ids
/// until it is known where the items are documented.
fn linked(written: &str) -> Signature {
    let (text, links) = marks::linked(written, |id| Some((vec![id.to_owned()], String::new())));
    Signature {
        text: Some(text),
        links,
        ..Signature::default()
    }
}

fn generic(text: String, generics: &rustdoc_types::Generics) -> Signature {
    Signature {
        generics: types::param_list(generics),
        ..linked(&text)
    }
}

/// `value`, cut to [`MAX_VALUE`] characters.
fn cut(value: &str) -> String {
    let value = value.trim();
    if value.chars().count() > MAX_VALUE {
        let cut: String = value.chars().take(MAX_VALUE).collect();
        format!("{cut}...")
    } else {
        value.to_owned()
    }
}

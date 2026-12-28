//! What the rules need to know about one source file, read from its text:
//! which lines are tests only, its modules and what they import and define,
//! and every path written outside the tests.

use std::collections::{BTreeSet, HashSet};

use proc_macro2::{TokenStream, TokenTree};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};

/// First segments that make a path worth keeping when it is found among a
/// macro's tokens, where nothing says what is a path.
const TOKEN_PATH_HEADS: [&str; 5] = ["crate", "super", "self", "egui", "eframe"];
/// A `use` of a module's own name, as in `use a::{self}`.
const SELF: &str = "self";
const DEAD_CODE: &str = "dead_code";

#[derive(Default)]
pub struct FileFacts {
    /// Lines of the items that only tests are built with.
    pub test_lines: BTreeSet<usize>,
    pub lines: usize,
    /// The file's own module first, then each `mod name { … }` in it.
    pub modules: Vec<ModuleFacts>,
    /// The `mod name;` lines, which lead to other files.
    pub declared: Vec<Declared>,
    pub paths: Vec<PathUse>,
    /// Lines that allow unused code for more than one item, or without
    /// saying why.
    pub blanket_dead_code: Vec<(usize, &'static str)>,
}

impl FileFacts {
    pub fn production_lines(&self) -> usize {
        self.lines - self.test_lines.len()
    }
}

#[derive(Default)]
pub struct ModuleFacts {
    pub parent: usize,
    pub name: String,
    pub defines: HashSet<String>,
    pub imports: Vec<Import>,
}

/// One name a `use` brings in; `name` is `None` for `*`.
#[derive(Clone)]
pub struct Import {
    pub name: Option<String>,
    pub path: Vec<String>,
}

pub struct Declared {
    pub module: usize,
    pub name: String,
    pub test_only: bool,
}

pub struct PathUse {
    pub module: usize,
    pub segments: Vec<String>,
    pub line: usize,
}

pub fn read(text: &str) -> Result<FileFacts, syn::Error> {
    let file = syn::parse_file(text)?;
    let mut reader = Reader {
        facts: FileFacts {
            lines: text.lines().count(),
            modules: vec![ModuleFacts::default()],
            ..FileFacts::default()
        },
        module: 0,
    };
    reader.visit_file(&file);
    Ok(reader.facts)
}

/// Whether an item with these attributes is only there in a test build.
fn test_only(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("test")
            || (attr.path().is_ident("cfg")
                && attr.parse_args::<syn::Meta>().is_ok_and(|m| needs_test(&m)))
    })
}

/// Whether a `cfg` condition can only hold in a test build.
fn needs_test(condition: &syn::Meta) -> bool {
    let syn::Meta::List(list) = condition else {
        return condition.path().is_ident("test");
    };
    let parts = list.parse_args_with(
        syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated,
    );
    let Ok(parts) = parts else { return false };
    if list.path.is_ident("all") {
        parts.iter().any(needs_test)
    } else if list.path.is_ident("any") {
        !parts.is_empty() && parts.iter().all(needs_test)
    } else {
        false
    }
}

/// How much an attribute reaches.
#[derive(Clone, Copy, PartialEq)]
enum Reach {
    One,
    Many,
}

struct Reader {
    facts: FileFacts,
    module: usize,
}

impl Reader {
    /// Notes the lines of a test-only node, and says whether to skip it.
    fn skip_test(&mut self, attrs: &[syn::Attribute], node: proc_macro2::Span) -> bool {
        let only = test_only(attrs);
        if only {
            let first = attrs.iter().map(|a| a.span().start().line).min();
            let first = first.unwrap_or(node.start().line).min(node.start().line);
            self.facts.test_lines.extend(first..=node.end().line);
        }
        only
    }

    fn keep(&mut self, segments: Vec<String>, line: usize) {
        self.facts.paths.push(PathUse {
            module: self.module,
            segments,
            line,
        });
    }

    fn defines(&mut self, item: &syn::Item) {
        let name = match item {
            syn::Item::Const(i) => &i.ident,
            syn::Item::Enum(i) => &i.ident,
            syn::Item::Fn(i) => &i.sig.ident,
            syn::Item::Static(i) => &i.ident,
            syn::Item::Struct(i) => &i.ident,
            syn::Item::Trait(i) => &i.ident,
            syn::Item::Type(i) => &i.ident,
            syn::Item::Union(i) => &i.ident,
            syn::Item::Macro(syn::ItemMacro { ident: Some(i), .. }) => i,
            _ => return,
        };
        self.facts.modules[self.module]
            .defines
            .insert(name.to_string());
    }

    /// Every name a `use` tree brings in, and the path of each.
    fn imports(&mut self, tree: &syn::UseTree, prefix: &mut Vec<String>) {
        match tree {
            syn::UseTree::Path(path) => {
                prefix.push(path.ident.to_string());
                self.imports(&path.tree, prefix);
                prefix.pop();
            }
            syn::UseTree::Name(name) => {
                self.import(prefix, &name.ident, Some(name.ident.to_string()));
            }
            syn::UseTree::Rename(rename) => {
                self.import(prefix, &rename.ident, Some(rename.rename.to_string()));
            }
            syn::UseTree::Glob(glob) => {
                self.add_import(prefix.clone(), None, glob.span().start().line);
            }
            syn::UseTree::Group(group) => {
                for tree in &group.items {
                    self.imports(tree, prefix);
                }
            }
        }
    }

    fn import(&mut self, prefix: &[String], ident: &proc_macro2::Ident, name: Option<String>) {
        let mut path = prefix.to_vec();
        let mut name = name;
        if ident == SELF {
            // `use a::{self}` brings in `a` under its own name.
            if name.as_deref() == Some(SELF) {
                name = path.last().cloned();
            }
        } else {
            path.push(ident.to_string());
        }
        self.add_import(path, name, ident.span().start().line);
    }

    fn add_import(&mut self, path: Vec<String>, name: Option<String>, line: usize) {
        self.keep(path.clone(), line);
        self.facts.modules[self.module]
            .imports
            .push(Import { name, path });
    }

    /// The paths among a macro's tokens: `a::b::c` chains that start at one of
    /// [`TOKEN_PATH_HEADS`].
    fn token_paths(&mut self, tokens: TokenStream) {
        let tokens: Vec<TokenTree> = tokens.into_iter().collect();
        let colon =
            |i: usize| matches!(tokens.get(i), Some(TokenTree::Punct(p)) if p.as_char() == ':');
        let mut i = 0;
        while i < tokens.len() {
            match &tokens[i] {
                TokenTree::Group(group) => self.token_paths(group.stream()),
                TokenTree::Ident(head) if TOKEN_PATH_HEADS.iter().any(|h| head == h) => {
                    let mut segments = vec![head.to_string()];
                    while colon(i + 1) && colon(i + 2) {
                        let Some(TokenTree::Ident(next)) = tokens.get(i + 3) else {
                            break;
                        };
                        segments.push(next.to_string());
                        i += 3;
                    }
                    if segments.len() > 1 {
                        self.keep(segments, head.span().start().line);
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }

    /// An `allow(dead_code)` must be on one item and say why. One that only
    /// holds on some systems (`cfg_attr`) may cover a file: a file of one
    /// system's code is unused on the others.
    fn check_dead_code(&mut self, attr: &syn::Attribute, reach: Reach) {
        let syn::Meta::List(list) = &attr.meta else {
            return;
        };
        let text = list.tokens.to_string();
        let conditional = list.path.is_ident("cfg_attr");
        let lint = list.path.is_ident("allow") || list.path.is_ident("expect");
        if !(lint || conditional) || !text.contains(DEAD_CODE) {
            return;
        }
        let line = attr.span().start().line;
        if !text.contains("reason =") {
            self.facts
                .blanket_dead_code
                .push((line, "gives no `reason = \"…\"`"));
        }
        if reach == Reach::Many && !conditional {
            self.facts
                .blanket_dead_code
                .push((line, "covers more than one item"));
        }
    }
}

/// The attributes of the kinds of node that can be test-only.
fn item_attrs(item: &syn::Item) -> &[syn::Attribute] {
    match item {
        syn::Item::Const(i) => &i.attrs,
        syn::Item::Enum(i) => &i.attrs,
        syn::Item::ExternCrate(i) => &i.attrs,
        syn::Item::Fn(i) => &i.attrs,
        syn::Item::ForeignMod(i) => &i.attrs,
        syn::Item::Impl(i) => &i.attrs,
        syn::Item::Macro(i) => &i.attrs,
        syn::Item::Mod(i) => &i.attrs,
        syn::Item::Static(i) => &i.attrs,
        syn::Item::Struct(i) => &i.attrs,
        syn::Item::Trait(i) => &i.attrs,
        syn::Item::Type(i) => &i.attrs,
        syn::Item::Union(i) => &i.attrs,
        syn::Item::Use(i) => &i.attrs,
        _ => &[],
    }
}

fn impl_item_attrs(item: &syn::ImplItem) -> &[syn::Attribute] {
    match item {
        syn::ImplItem::Const(i) => &i.attrs,
        syn::ImplItem::Fn(i) => &i.attrs,
        syn::ImplItem::Type(i) => &i.attrs,
        syn::ImplItem::Macro(i) => &i.attrs,
        _ => &[],
    }
}

fn stmt_attrs(stmt: &syn::Stmt) -> &[syn::Attribute] {
    match stmt {
        syn::Stmt::Local(s) => &s.attrs,
        syn::Stmt::Macro(s) => &s.attrs,
        syn::Stmt::Expr(syn::Expr::Block(e), _) => &e.attrs,
        syn::Stmt::Expr(syn::Expr::If(e), _) => &e.attrs,
        syn::Stmt::Expr(syn::Expr::Call(e), _) => &e.attrs,
        syn::Stmt::Expr(syn::Expr::MethodCall(e), _) => &e.attrs,
        syn::Stmt::Expr(syn::Expr::Assign(e), _) => &e.attrs,
        _ => &[],
    }
}

impl<'ast> Visit<'ast> for Reader {
    fn visit_item(&mut self, item: &'ast syn::Item) {
        let attrs = item_attrs(item);
        // A test-only `mod name;` still has to be followed to its file.
        if let syn::Item::Mod(module) = item {
            if module.content.is_none() {
                self.facts.declared.push(Declared {
                    module: self.module,
                    name: module.ident.to_string(),
                    test_only: test_only(attrs),
                });
            }
        }
        if self.skip_test(attrs, item.span()) {
            return;
        }
        // Outer attributes on these cover all that is inside them.
        if matches!(item, syn::Item::Mod(_) | syn::Item::Impl(_)) {
            for attr in attrs {
                self.check_dead_code(attr, Reach::Many);
            }
        }
        self.defines(item);
        visit::visit_item(self, item);
    }

    fn visit_item_mod(&mut self, module: &'ast syn::ItemMod) {
        if module.content.is_none() {
            return;
        }
        let parent = self.module;
        self.facts.modules.push(ModuleFacts {
            parent,
            name: module.ident.to_string(),
            ..ModuleFacts::default()
        });
        self.module = self.facts.modules.len() - 1;
        visit::visit_item_mod(self, module);
        self.module = parent;
    }

    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        self.imports(&item.tree, &mut Vec::new());
    }

    fn visit_impl_item(&mut self, item: &'ast syn::ImplItem) {
        if !self.skip_test(impl_item_attrs(item), item.span()) {
            visit::visit_impl_item(self, item);
        }
    }

    fn visit_stmt(&mut self, stmt: &'ast syn::Stmt) {
        if !self.skip_test(stmt_attrs(stmt), stmt.span()) {
            visit::visit_stmt(self, stmt);
        }
    }

    fn visit_field(&mut self, field: &'ast syn::Field) {
        if !self.skip_test(&field.attrs, field.span()) {
            visit::visit_field(self, field);
        }
    }

    fn visit_field_value(&mut self, field: &'ast syn::FieldValue) {
        if !self.skip_test(&field.attrs, field.span()) {
            visit::visit_field_value(self, field);
        }
    }

    fn visit_arm(&mut self, arm: &'ast syn::Arm) {
        if !self.skip_test(&arm.attrs, arm.span()) {
            visit::visit_arm(self, arm);
        }
    }

    fn visit_variant(&mut self, variant: &'ast syn::Variant) {
        if !self.skip_test(&variant.attrs, variant.span()) {
            visit::visit_variant(self, variant);
        }
    }

    /// Every attribute passes here, on whatever it is. Those of a module or
    /// an `impl` are judged in `visit_item`.
    fn visit_attribute(&mut self, attr: &'ast syn::Attribute) {
        let reach = match attr.style {
            syn::AttrStyle::Inner(_) => Reach::Many,
            syn::AttrStyle::Outer => Reach::One,
        };
        self.check_dead_code(attr, reach);
    }

    /// `pub(in crate::app)` names a folder; it doesn't use it.
    fn visit_visibility(&mut self, _: &'ast syn::Visibility) {}

    fn visit_path(&mut self, path: &'ast syn::Path) {
        let segments = path.segments.iter().map(|s| s.ident.to_string()).collect();
        self.keep(segments, path.span().start().line);
        visit::visit_path(self, path);
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        self.token_paths(mac.tokens.clone());
        visit::visit_macro(self, mac);
    }
}

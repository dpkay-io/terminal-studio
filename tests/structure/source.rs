//! What the rules need to know about one source file, read from its text:
//! which lines are tests only, its modules and what they import and define,
//! and every path written outside the tests.

use std::collections::{BTreeSet, HashSet};

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};

use crate::attrs::{self, test_only};

/// A `use` of a module's own name, as in `use a::{self}`.
const SELF: &str = "self";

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
    pub calls: Vec<MethodCall>,
    /// Lines that allow unused code for more than one item, or without
    /// saying why.
    pub blanket_dead_code: BTreeSet<(usize, &'static str)>,
    /// Functions that are allowed to be longer than the limit.
    pub long_functions: Vec<LongFunction>,
    /// Lines that allow long functions on something that is not one function.
    pub wide_long_allows: Vec<usize>,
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

/// `receiver.name(…)`, with how many arguments it was given.
pub struct MethodCall {
    pub name: String,
    pub arguments: usize,
    pub line: usize,
}

pub struct LongFunction {
    /// Its name, after its type's for a method.
    pub name: String,
    /// From its `fn` to its closing brace, leaving out blank lines and lines
    /// that only hold a `//` comment.
    pub lines: usize,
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
        text: text.lines().collect(),
        of_type: None,
        on_functions: BTreeSet::new(),
        long_allows: BTreeSet::new(),
    };
    reader.visit_file(&file);
    let on_functions = reader.on_functions;
    let wide = reader.long_allows.into_iter();
    reader.facts.wide_long_allows = wide.filter(|l| !on_functions.contains(l)).collect();
    Ok(reader.facts)
}

struct Reader<'t> {
    facts: FileFacts,
    module: usize,
    text: Vec<&'t str>,
    /// The type whose `impl` is being read.
    of_type: Option<String>,
    /// Lines of long-function allowances that are on a function, and of all.
    on_functions: BTreeSet<usize>,
    long_allows: BTreeSet<usize>,
}

impl Reader<'_> {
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

    /// Notes what is wrong with an allowance of unused code. `many`: it
    /// covers more than one item.
    fn check_unused_code(&mut self, attr: &syn::Attribute, many: bool) {
        let line = attr.span().start().line;
        for allowance in attrs::allowances(attr) {
            for why in allowance.unused_code_problems(many) {
                self.facts.blanket_dead_code.insert((line, why));
            }
        }
    }

    /// Notes a function that is allowed to be long, with its length.
    fn function(&mut self, attrs: &[syn::Attribute], sig: &syn::Signature, end: usize) {
        let allows: Vec<usize> = attrs
            .iter()
            .filter(|a| attrs::allowances(a).iter().any(|w| w.of_long_functions()))
            .map(|a| a.span().start().line)
            .collect();
        if allows.is_empty() {
            return;
        }
        self.on_functions.extend(allows);
        let start = sig.fn_token.span.start().line;
        let code = |line: &&&str| {
            let line = line.trim_start();
            !line.is_empty() && !line.starts_with("//")
        };
        let name = match &self.of_type {
            Some(of) => format!("{of}::{}", sig.ident),
            None => sig.ident.to_string(),
        };
        self.facts.long_functions.push(LongFunction {
            name,
            lines: self.text[start - 1..end].iter().filter(code).count(),
        });
    }

    fn call(&mut self, name: String, arguments: usize, line: usize) {
        self.facts.calls.push(MethodCall {
            name,
            arguments,
            line,
        });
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

    /// The paths and method calls among a macro's tokens: `a::b` chains and
    /// `.name(…)`.
    fn token_paths(&mut self, tokens: TokenStream) {
        let tokens: Vec<TokenTree> = tokens.into_iter().collect();
        let punct = |i: usize, c: char| matches!(tokens.get(i), Some(TokenTree::Punct(p)) if p.as_char() == c);
        let mut i = 0;
        while i < tokens.len() {
            match &tokens[i] {
                TokenTree::Group(group) => self.token_paths(group.stream()),
                TokenTree::Ident(head) => {
                    let mut segments = vec![head.to_string()];
                    let after_dot = i > 0 && punct(i - 1, '.');
                    while punct(i + 1, ':') && punct(i + 2, ':') {
                        let Some(TokenTree::Ident(next)) = tokens.get(i + 3) else {
                            break;
                        };
                        segments.push(next.to_string());
                        i += 3;
                    }
                    let line = head.span().start().line;
                    match tokens.get(i + 1) {
                        _ if segments.len() > 1 => self.keep(segments, line),
                        Some(TokenTree::Group(args))
                            if after_dot && args.delimiter() == Delimiter::Parenthesis =>
                        {
                            self.call(head.to_string(), argument_count(args.stream()), line);
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
}

/// How many comma-separated arguments `tokens` are.
fn argument_count(tokens: TokenStream) -> usize {
    let mut count = 0;
    let mut in_argument = false;
    for token in tokens {
        match token {
            TokenTree::Punct(p) if p.as_char() == ',' => in_argument = false,
            _ if !in_argument => {
                in_argument = true;
                count += 1;
            }
            _ => {}
        }
    }
    count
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

impl<'ast> Visit<'ast> for Reader<'_> {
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
        if matches!(
            item,
            syn::Item::Mod(_) | syn::Item::Impl(_) | syn::Item::Trait(_) | syn::Item::ForeignMod(_)
        ) {
            for attr in attrs {
                self.check_unused_code(attr, true);
            }
        }
        if let syn::Item::Fn(f) = item {
            self.function(
                &f.attrs,
                &f.sig,
                f.block.brace_token.span.close().end().line,
            );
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

    fn visit_item_impl(&mut self, item: &'ast syn::ItemImpl) {
        let outer = self.of_type.take();
        if let syn::Type::Path(of) = &*item.self_ty {
            self.of_type = of.path.segments.last().map(|s| s.ident.to_string());
        }
        visit::visit_item_impl(self, item);
        self.of_type = outer;
    }

    fn visit_impl_item(&mut self, item: &'ast syn::ImplItem) {
        if self.skip_test(impl_item_attrs(item), item.span()) {
            return;
        }
        if let syn::ImplItem::Fn(f) = item {
            self.function(
                &f.attrs,
                &f.sig,
                f.block.brace_token.span.close().end().line,
            );
        }
        visit::visit_impl_item(self, item);
    }

    fn visit_trait_item_fn(&mut self, f: &'ast syn::TraitItemFn) {
        if self.skip_test(&f.attrs, f.span()) {
            return;
        }
        if let Some(block) = &f.default {
            self.function(&f.attrs, &f.sig, block.brace_token.span.close().end().line);
        }
        visit::visit_trait_item_fn(self, f);
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        let line = call.method.span().start().line;
        self.call(call.method.to_string(), call.args.len(), line);
        visit::visit_expr_method_call(self, call);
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
        let inner = matches!(attr.style, syn::AttrStyle::Inner(_));
        self.check_unused_code(attr, inner);
        if attrs::allowances(attr)
            .iter()
            .any(|w| w.of_long_functions())
        {
            self.long_allows.insert(attr.span().start().line);
        }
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

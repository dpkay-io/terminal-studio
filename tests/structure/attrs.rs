//! What a file's attributes say: whether an item is only for tests, and which
//! of them allow what the structure rules hold back.

use syn::punctuated::Punctuated;
use syn::{Meta, Token};

/// Lints whose `allow` covers unused code.
const UNUSED_CODE: [&str; 3] = ["dead_code", "unused", "warnings"];
/// Lints whose `allow` switches off the function length limit.
const LONG_FUNCTION: [&str; 3] = ["clippy::too_many_lines", "clippy::pedantic", "warnings"];
/// A `cfg` that depends only on the system, so what it guards is built there.
const SYSTEM_FLAGS: [&str; 2] = ["unix", "windows"];
const SYSTEM_KEYS: [&str; 3] = ["target_os", "target_family", "target_arch"];

/// Whether an item with these attributes is only there in a test build.
pub fn test_only(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("test")
            || (attr.path().is_ident("cfg")
                && attr.parse_args::<Meta>().is_ok_and(|m| needs_test(&m)))
    })
}

/// The comma-separated parts of `list(…)`.
fn parts(list: &syn::MetaList) -> Vec<Meta> {
    list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
        .map(|parts| parts.into_iter().collect())
        .unwrap_or_default()
}

/// Whether a `cfg` condition can only hold in a test build.
fn needs_test(condition: &Meta) -> bool {
    let Meta::List(list) = condition else {
        return condition.path().is_ident("test");
    };
    let parts = parts(list);
    if list.path.is_ident("all") {
        parts.iter().any(needs_test)
    } else if list.path.is_ident("any") {
        !parts.is_empty() && parts.iter().all(needs_test)
    } else {
        false
    }
}

/// Whether a `cfg` condition names the system and nothing else.
fn system_only(condition: &Meta) -> bool {
    let named = |names: &[&str]| names.iter().any(|n| condition.path().is_ident(n));
    match condition {
        Meta::Path(_) => named(&SYSTEM_FLAGS),
        Meta::NameValue(_) => named(&SYSTEM_KEYS),
        Meta::List(list) => {
            let parts = parts(list);
            named(&["not", "any", "all"]) && !parts.is_empty() && parts.iter().all(system_only)
        }
    }
}

/// One `allow` or `expect`, with the `cfg_attr` conditions around it.
pub struct Allowance {
    pub lints: Vec<String>,
    pub gives_reason: bool,
    /// `None` without a `cfg_attr`; else whether every condition names only
    /// the system.
    pub system_only: Option<bool>,
}

impl Allowance {
    fn covers(&self, lints: &[&str]) -> bool {
        self.lints.iter().any(|lint| lints.contains(&lint.as_str()))
    }

    pub fn of_long_functions(&self) -> bool {
        self.covers(&LONG_FUNCTION)
    }

    /// What is wrong with it as an allowance of unused code. `many`: it covers
    /// more than one item.
    pub fn unused_code_problems(&self, many: bool) -> Vec<&'static str> {
        let mut problems = Vec::new();
        if !self.covers(&UNUSED_CODE) {
            return problems;
        }
        if !self.gives_reason {
            problems.push("gives no `reason = \"…\"`");
        }
        // A file of one system's code is unused on the others.
        if many && self.system_only != Some(true) {
            problems.push("covers more than one item, and not just for another system");
        }
        problems
    }
}

fn lint_name(path: &syn::Path) -> String {
    let segments: Vec<String> = path.segments.iter().map(|s| s.ident.to_string()).collect();
    segments.join("::")
}

/// Every `allow` and `expect` an attribute holds.
pub fn allowances(attr: &syn::Attribute) -> Vec<Allowance> {
    let mut found = Vec::new();
    collect(&attr.meta, None, &mut found);
    found
}

fn collect(meta: &Meta, condition: Option<bool>, found: &mut Vec<Allowance>) {
    let Meta::List(list) = meta else { return };
    let parts = parts(list);
    if list.path.is_ident("cfg_attr") {
        let Some((first, rest)) = parts.split_first() else {
            return;
        };
        let system = condition.unwrap_or(true) && system_only(first);
        for part in rest {
            collect(part, Some(system), found);
        }
    } else if list.path.is_ident("allow") || list.path.is_ident("expect") {
        found.push(Allowance {
            lints: parts
                .iter()
                .filter(|p| matches!(p, Meta::Path(_)))
                .map(|p| lint_name(p.path()))
                .collect(),
            gives_reason: parts.iter().any(|p| p.path().is_ident("reason")),
            system_only: condition,
        });
    }
}

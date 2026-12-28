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

/// What `cfg` says on each system the app is built for.
struct System {
    os: &'static str,
    family: &'static str,
    arch: &'static str,
}

const BUILT_FOR: [System; 3] = [
    System {
        os: "macos",
        family: "unix",
        arch: "aarch64",
    },
    System {
        os: "linux",
        family: "unix",
        arch: "x86_64",
    },
    System {
        os: "windows",
        family: "windows",
        arch: "x86_64",
    },
];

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

/// Whether a condition that names only the system holds on one of them.
fn holds(condition: &Meta, system: &System) -> bool {
    match condition {
        Meta::Path(flag) => flag.is_ident(system.family),
        Meta::NameValue(pair) => {
            let value = match &pair.value {
                syn::Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Str(text),
                    ..
                }) => text.value(),
                _ => return false,
            };
            let is = |key: &str| pair.path.is_ident(key);
            (is("target_os") && value == system.os)
                || (is("target_family") && value == system.family)
                || (is("target_arch") && value == system.arch)
        }
        Meta::List(list) => {
            let parts = parts(list);
            if list.path.is_ident("not") {
                !parts.iter().any(|part| holds(part, system))
            } else if list.path.is_ident("all") {
                parts.iter().all(|part| holds(part, system))
            } else {
                parts.iter().any(|part| holds(part, system))
            }
        }
    }
}

/// The `cfg_attr` conditions around an attribute, taken together.
#[derive(Clone, Copy)]
struct Condition {
    system_only: bool,
    /// Whether all of them hold, on each system built for.
    on: [bool; BUILT_FOR.len()],
}

impl Condition {
    fn and(around: Option<Condition>, condition: &Meta) -> Condition {
        let around = around.unwrap_or(Condition {
            system_only: true,
            on: [true; BUILT_FOR.len()],
        });
        let mut on = around.on;
        for (on, system) in on.iter_mut().zip(&BUILT_FOR) {
            *on = *on && holds(condition, system);
        }
        Condition {
            system_only: around.system_only && system_only(condition),
            on,
        }
    }

    /// Whether it leaves at least one system's build without the attribute.
    fn leaves_one_out(self) -> bool {
        self.system_only && !self.on.iter().all(|on| *on)
    }
}

/// One `allow` or `expect`, with the `cfg_attr` conditions around it.
pub struct Allowance {
    pub lints: Vec<String>,
    pub gives_reason: bool,
    /// Whether it is under a `cfg_attr` that names only the system and leaves
    /// one of them out.
    pub only_some_systems: bool,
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
        if many && !self.only_some_systems {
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

fn collect(meta: &Meta, condition: Option<Condition>, found: &mut Vec<Allowance>) {
    let Meta::List(list) = meta else { return };
    let parts = parts(list);
    if list.path.is_ident("cfg_attr") {
        let Some((first, rest)) = parts.split_first() else {
            return;
        };
        let condition = Condition::and(condition, first);
        for part in rest {
            collect(part, Some(condition), found);
        }
    } else if list.path.is_ident("allow") || list.path.is_ident("expect") {
        found.push(Allowance {
            lints: parts
                .iter()
                .filter(|p| matches!(p, Meta::Path(_)))
                .map(|p| lint_name(p.path()))
                .collect(),
            gives_reason: parts.iter().any(|p| p.path().is_ident("reason")),
            only_some_systems: condition.is_some_and(Condition::leaves_one_out),
        });
    }
}

//! What may be allowed by an attribute, and how long an allowed function is.

use crate::rules::{self};
use crate::tests_rules::{tree, ROOT};

/// How many complaints about unused code the text of one file gets.
fn unused_code_complaints(text: &str) -> usize {
    rules::blanket_dead_code(&tree(&[(ROOT, text)])).len()
}

#[test]
fn unused_code_may_be_allowed_on_one_item_with_a_reason() {
    let fine = "
        #[expect(dead_code, reason = \"r\")]
        fn f() {}
        enum E {
            #[cfg_attr(unix, allow(dead_code, reason = \"r\"))]
            V,
        }
    ";
    assert_eq!(unused_code_complaints(fine), 0);
}

#[test]
fn a_whole_file_may_be_allowed_for_another_system_only() {
    for text in [
        "#![cfg_attr(unix, allow(dead_code, reason = \"r\"))]",
        "#![cfg_attr(not(target_os = \"windows\"), allow(unused, reason = \"r\"))]",
        "#![cfg_attr(any(windows, target_arch = \"x86\"), expect(dead_code, reason = \"r\"))]",
        "#[cfg_attr(all(unix, not(target_family = \"wasm\")), allow(dead_code, reason = \"r\"))] mod m {}",
        "#![allow(clippy::unused_self)]",
    ] {
        assert_eq!(unused_code_complaints(text), 0, "{text}");
    }
}

#[test]
fn unused_code_allowed_widely_or_without_a_reason_is_refused() {
    for text in [
        "#![allow(dead_code, reason = \"r\")]",
        "#![allow(unused, reason = \"r\")]",
        "#![allow(warnings, reason = \"r\")]",
        "#[allow(unused, reason = \"r\")] mod m {}",
        "#[expect(dead_code, reason = \"r\")] impl u8 {}",
        "#[allow(dead_code, reason = \"r\")] trait T {}",
        "#![cfg_attr(not(test), allow(dead_code, reason = \"r\"))]",
        "#![cfg_attr(all(), allow(dead_code, reason = \"r\"))]",
        "#![cfg_attr(any(unix, windows), allow(dead_code, reason = \"r\"))]",
        "#![cfg_attr(not(target_os = \"ios\"), allow(dead_code, reason = \"r\"))]",
        "#[cfg_attr(any(target_family = \"unix\", target_os = \"windows\"), allow(dead_code, reason = \"r\"))] mod m {}",
        "#![cfg_attr(any(), allow(dead_code, reason = \"r\"))]",
        "#[cfg_attr(not(feature = \"testkit\"), allow(dead_code, reason = \"r\"))] mod m {}",
        "#![cfg_attr(unix, cfg_attr(not(test), allow(dead_code, reason = \"r\")))]",
        "#[allow(dead_code)] fn f() {}",
        "#[allow(unused)] fn f() {}",
        "struct S { #[allow(dead_code)] a: u8 }",
        "impl S { #[allow(dead_code)] fn f() {} }",
    ] {
        assert_eq!(unused_code_complaints(text), 1, "{text}");
    }
}

/// The long functions of one file, by `file name` and length.
fn long_functions(text: &str) -> Vec<(String, usize)> {
    let found = rules::long_functions(&tree(&[(ROOT, text)]));
    found.into_iter().map(|(k, v)| (k, v.size)).collect()
}

#[test]
fn an_allowed_long_function_is_measured_without_blanks_and_comments() {
    let text = "
        /// Doc.
        #[expect(clippy::too_many_lines, reason = \"r\")]
        fn free() {
            // why

            let a = 1;
        }
        struct S;
        impl S {
            #[cfg_attr(unix, allow(clippy::too_many_lines))]
            fn method(&self) {}
        }
        fn short() {}
    ";
    assert_eq!(
        long_functions(text),
        [
            ("src/lib.rs S::method".to_string(), 1),
            ("src/lib.rs free".to_string(), 3),
        ]
    );
}

#[test]
fn a_long_function_allowance_has_to_be_on_the_function() {
    for text in [
        "#![allow(clippy::too_many_lines)]",
        "#[allow(clippy::too_many_lines)] mod m {}",
        "#[expect(clippy::pedantic)] impl u8 {}",
    ] {
        let found = rules::wide_long_allows(&tree(&[(ROOT, text)]));
        assert_eq!(found.len(), 1, "{text}");
    }
    let fine = "#[cfg(test)] #[allow(clippy::too_many_lines)] mod t {}
                #[allow(clippy::too_many_lines)] fn f() {}";
    assert!(rules::wide_long_allows(&tree(&[(ROOT, fine)])).is_empty());
}

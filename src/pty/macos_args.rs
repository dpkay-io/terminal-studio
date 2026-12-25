//! A process's arguments on macOS, each on its own.
//!
//! `ps` prints them joined by spaces, so where one ends is lost: `git log -5`
//! and `git "log -5"` look the same. The kernel hands them out separately,
//! but only for the user's own processes (not for `sudo`, say).

use std::ffi::{c_int, c_void};

/// The arguments of `pid`, the program first. `None` if the system doesn't
/// tell this user.
pub(super) fn arguments(pid: u32) -> Option<Vec<String>> {
    let mut query = [
        libc::CTL_KERN,
        libc::KERN_PROCARGS2,
        c_int::try_from(pid).ok()?,
    ];
    let mut data: Vec<u8> = Vec::with_capacity(max_size()?);
    let mut size = data.capacity();
    // SAFETY: `data` has room for `size` bytes, and the kernel sets `size` to
    // how many it wrote.
    unsafe {
        let asked = libc::sysctl(
            query.as_mut_ptr(),
            query.len() as libc::c_uint,
            data.as_mut_ptr().cast::<c_void>(),
            &mut size,
            std::ptr::null_mut(),
            0,
        );
        if asked != 0 {
            return None;
        }
        data.set_len(size.min(data.capacity()));
    }
    parse(&data)
}

/// The most a process's arguments and environment can take.
fn max_size() -> Option<usize> {
    let mut query = [libc::CTL_KERN, libc::KERN_ARGMAX];
    let mut max: c_int = 0;
    let mut size = std::mem::size_of::<c_int>();
    // SAFETY: `max` is a c_int and `size` says so.
    let asked = unsafe {
        libc::sysctl(
            query.as_mut_ptr(),
            query.len() as libc::c_uint,
            (&mut max as *mut c_int).cast::<c_void>(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    (asked == 0).then(|| usize::try_from(max).ok()).flatten()
}

/// What the kernel gives: the number of arguments, the program's path, zeros
/// up to the next word, the arguments, the environment. Each ends in a zero.
///
/// Empty arguments are left out, as on Linux: a program that gives itself a
/// new title (`claude` does) leaves zeros where its arguments were.
fn parse(data: &[u8]) -> Option<Vec<String>> {
    let (count, rest) = data.split_first_chunk::<4>()?;
    let count = usize::try_from(i32::from_ne_bytes(*count)).ok()?;
    let path_end = rest.iter().position(|&byte| byte == 0)?;
    let after_path = &rest[path_end..];
    let first = after_path.iter().position(|&byte| byte != 0)?;
    let arguments: Vec<String> = after_path[first..]
        .split(|&byte| byte == 0)
        .take(count)
        .filter(|argument| !argument.is_empty())
        .map(|argument| String::from_utf8_lossy(argument).into_owned())
        .collect();
    (!arguments.is_empty()).then_some(arguments)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(count: i32, rest: &[u8]) -> Vec<u8> {
        [&count.to_ne_bytes(), rest].concat()
    }

    #[test]
    fn arguments_are_kept_apart_and_the_environment_left_out() {
        let data = block(
            3,
            b"/usr/bin/git\0\0\0\0git\0commit\0-m two words\0HOME=/x\0",
        );
        assert_eq!(parse(&data).unwrap(), ["git", "commit", "-m two words"]);
    }

    #[test]
    fn a_program_that_changed_its_title_has_only_that() {
        let data = block(3, b"/opt/bin/node\0\0\0claude\0\0\0\0\0\0\0\0\0HOME=/x\0");
        assert_eq!(parse(&data).unwrap(), ["claude"]);
    }

    #[test]
    fn broken_answers_give_nothing() {
        for data in [
            &b""[..],
            b"\x01\0",
            &block(1, b""),
            &block(1, b"/bin/ls"),
            &block(1, b"/bin/ls\0\0"),
            &block(-1, b"/bin/ls\0ls\0"),
            &block(0, b"/bin/ls\0HOME=/x\0"),
        ] {
            assert_eq!(parse(data), None, "{data:?}");
        }
    }

    #[test]
    fn this_test_has_the_arguments_it_was_started_with() {
        let own: Vec<String> = std::env::args().filter(|a| !a.is_empty()).collect();
        assert_eq!(arguments(std::process::id()).unwrap(), own);
    }

    #[test]
    fn a_system_process_does_not_tell() {
        // SAFETY: no arguments, can't fail.
        if unsafe { libc::geteuid() } != 0 {
            assert_eq!(arguments(1), None);
        }
    }
}

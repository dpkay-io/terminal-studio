//! The line that starts a terminal's program again, for a restored or a
//! duplicated terminal, written for the shell it is typed into.

use crate::pty::foreground::ForegroundProcess;
use crate::pty::ShellKind;

/// What PowerShell takes for a single quote, inside single quotes too.
const POWERSHELL_QUOTES: [char; 5] = ['\'', '\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}'];

/// The line that starts `program` again when typed into `shell`. `None`
/// where that can't be said for certain, as a line that is only nearly right
/// could do something else (`rm "my notes"` is not `rm my notes`): the
/// arguments are a guess, or the shell wouldn't pass them on unchanged.
pub(super) fn command_to_run_again(
    program: &ForegroundProcess,
    shell: &ShellKind,
) -> Option<String> {
    if !program.args_known {
        return None;
    }
    let words = &program.cmdline;
    // Typed, these are key presses: a tab completes a file name.
    if words.iter().any(|word| word.contains(char::is_control)) {
        return None;
    }
    match shell {
        ShellKind::PowerShell | ShellKind::Pwsh => {
            let words: Option<Vec<String>> = words.iter().map(|w| powershell_word(w)).collect();
            Some(format!("& {}", words?.join(" ")))
        }
        ShellKind::Bash
            if cfg!(target_os = "windows") && !words.iter().all(|w| git_bash_keeps(w)) =>
        {
            None
        }
        ShellKind::Bash | ShellKind::Zsh | ShellKind::Sh => Some(unix_line(words, r"'\''", r"\")),
        ShellKind::Fish => Some(unix_line(words, r"\'", r"\\")),
        // The Command Prompt replaces a `%NAME%` even in quotes. What runs
        // in WSL is a Linux program, which Windows doesn't list.
        ShellKind::Cmd | ShellKind::Wsl => None,
    }
}

/// The words, each in single quotes where it needs them. `quote` and
/// `backslash` are how the shell writes those two inside such quotes.
fn unix_line(words: &[String], quote: &str, backslash: &str) -> String {
    let is_plain = |c: char| c.is_alphanumeric() || "-_./:@=".contains(c);
    let quoted = words.iter().map(|word| {
        // zsh takes `=ls` for the path of `ls`.
        if !word.is_empty() && !word.starts_with('=') && word.chars().all(is_plain) {
            return word.clone();
        }
        let inside = word.replace('\\', backslash).replace('\'', quote);
        format!("'{inside}'")
    });
    quoted.collect::<Vec<_>>().join(" ")
}

/// Git Bash hands a Windows program `/tmp`, `-I/tmp`, `--dir=/tmp` or
/// `./here:/there` as Windows paths, quoted or not. A relative path, one with
/// a drive and a web address stay as they are.
fn git_bash_keeps(word: &str) -> bool {
    let Some((before, after)) = word.split_once('/') else {
        let has_late_colon = word.chars().skip("C:".len()).any(|c| c == ':');
        return !(word.contains('\\') && has_late_colon);
    };
    if let Some(scheme) = before.strip_suffix(':').filter(|_| after.starts_with('/')) {
        return scheme.len() > 1 && scheme.chars().all(|c| c.is_ascii_alphanumeric());
    }
    let is_drive = matches!(before.as_bytes(), [letter, b':'] if letter.is_ascii_alphabetic());
    let is_name = !before.is_empty()
        && !before.starts_with('-')
        && before
            .chars()
            .all(|c| c.is_alphanumeric() || "-_. ".contains(c));
    // A list of paths, or a path after an equals sign, may still follow.
    (is_drive || is_name) && !after.contains([':', '='])
}

/// `None` for a word Windows PowerShell hands to a program changed: it puts
/// quotes around one with a space, but escapes neither a quote in it nor a
/// backslash before the closing one.
fn powershell_word(word: &str) -> Option<String> {
    let has_space = word.contains(char::is_whitespace);
    if word.is_empty() || word.contains('"') || (has_space && word.ends_with('\\')) {
        return None;
    }
    // It splits `-Dkey.name=1` at the dot, taking it for its own parameter.
    let is_plain = if word.starts_with('-') {
        |c: char| c.is_alphanumeric() || "-_=".contains(c)
    } else {
        |c: char| c.is_alphanumeric() || r"-_./:=\".contains(c)
    };
    if word.chars().all(is_plain) {
        return Some(word.to_string());
    }
    let mut quoted = String::from("'");
    for c in word.chars() {
        quoted.push(c);
        if POWERSHELL_QUOTES.contains(&c) {
            quoted.push(c);
        }
    }
    quoted.push('\'');
    Some(quoted)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(cmdline: &[&str]) -> ForegroundProcess {
        ForegroundProcess {
            name: cmdline[0].into(),
            cmdline: cmdline.iter().map(|word| word.to_string()).collect(),
            args_known: true,
            pid: None,
        }
    }

    fn typed(cmdline: &[&str], shell: ShellKind) -> Option<String> {
        command_to_run_again(&program(cmdline), &shell)
    }

    #[test]
    fn a_program_is_run_again_with_the_same_arguments() {
        for shell in [ShellKind::Bash, ShellKind::Zsh, ShellKind::Sh] {
            assert_eq!(
                typed(&["git", "log", "-5"], shell.clone()).unwrap(),
                "git log -5"
            );
            assert_eq!(
                typed(&["vim", "my notes", "it's", "a;b"], shell).unwrap(),
                r"vim 'my notes' 'it'\''s' 'a;b'"
            );
        }
        for shell in [ShellKind::PowerShell, ShellKind::Pwsh] {
            assert_eq!(
                typed(&["git", "log", "-5"], shell.clone()).unwrap(),
                "& git log -5"
            );
            assert_eq!(
                typed(&["vim", "my notes", "it's", "a;b"], shell).unwrap(),
                "& vim 'my notes' 'it''s' 'a;b'"
            );
        }
    }

    #[test]
    fn a_windows_path_keeps_its_backslashes() {
        let line = [r"C:\Program Files\Git\cmd\git.exe", r"C:\src"];
        assert_eq!(
            typed(&line, ShellKind::Bash).unwrap(),
            r"'C:\Program Files\Git\cmd\git.exe' 'C:\src'"
        );
        assert_eq!(
            typed(&line, ShellKind::PowerShell).unwrap(),
            r"& 'C:\Program Files\Git\cmd\git.exe' C:\src"
        );
    }

    #[test]
    fn powershell_takes_no_word_for_its_own_syntax() {
        assert_eq!(
            typed(
                &["java", "-Dkey.name=1", "@args", "it\u{2019}s"],
                ShellKind::PowerShell
            )
            .unwrap(),
            "& java '-Dkey.name=1' '@args' 'it\u{2019}\u{2019}s'"
        );
    }

    #[test]
    fn a_program_whose_arguments_are_a_guess_is_not_run_again() {
        let mut guess = program(&["sudo", "rm", "my", "notes"]);
        guess.args_known = false;
        for shell in [ShellKind::Bash, ShellKind::PowerShell] {
            assert_eq!(command_to_run_again(&guess, &shell), None);
        }
    }

    /// Typed into a shell, a tab completes a file name, quoted or not.
    #[test]
    fn an_argument_with_a_key_press_in_it_is_not_typed() {
        for shell in [
            ShellKind::Bash,
            ShellKind::Zsh,
            ShellKind::Fish,
            ShellKind::Sh,
            ShellKind::PowerShell,
        ] {
            for word in ["-F\t", "two\nlines", "\u{1b}[A", "\u{7f}"] {
                assert_eq!(typed(&["awk", word], shell.clone()), None, "{word:?}");
            }
        }
    }

    #[test]
    fn fish_has_its_own_escapes_inside_quotes() {
        assert_eq!(
            typed(&["tool", r"C:\dir\", "it's"], ShellKind::Fish).unwrap(),
            r"tool 'C:\\dir\\' 'it\'s'"
        );
    }

    /// zsh replaces `=ls` with the path of `ls`.
    #[test]
    fn a_word_that_starts_with_an_equals_sign_is_quoted() {
        assert_eq!(
            typed(&["tool", "=ls", "a=b"], ShellKind::Zsh).unwrap(),
            "tool '=ls' a=b"
        );
    }

    #[test]
    fn git_bash_changes_what_looks_like_a_unix_path() {
        for word in [
            "/c",
            "-I/usr/include",
            "--dir=/tmp",
            "ab:/c",
            "/",
            "x,/y",
            "./data:/data",
            "../a:/b",
            "out/a=/tmp",
            "C:/a:/b",
            r"a\b:c",
        ] {
            assert!(!git_bash_keeps(word), "{word}");
        }
        for word in KEPT_BY_GIT_BASH {
            assert!(git_bash_keeps(word), "{word}");
        }
    }

    const KEPT_BY_GIT_BASH: [&str; 9] = [
        "--flag=1",
        "src/my-file.rs",
        "./x",
        "../a b/c",
        "https://example.com/a",
        "C:/Program Files/x",
        r"C:\Program Files\x",
        "localhost:8080",
        "https://example.com:80/a?b=/c",
    ];

    #[test]
    fn a_shell_that_would_change_the_arguments_gets_no_line() {
        for word in ["say \"hi\"", r"C:\my notes\", ""] {
            assert_eq!(typed(&["tool", word], ShellKind::PowerShell), None);
            assert!(typed(&["tool", word], ShellKind::Bash).is_some());
        }
        for shell in [ShellKind::Cmd, ShellKind::Wsl] {
            assert_eq!(typed(&["git", "log"], shell), None);
        }
    }

    /// Runs `line` in the real shell and returns the arguments that reached
    /// the program, this test's own binary (`shows_its_arguments`).
    fn reached(shell: &ShellKind, exe: &str, before: &[&str], words: &[&str]) -> Vec<String> {
        let me = std::env::current_exe().unwrap();
        let mut cmdline = vec![me.to_str().unwrap(), SHOWS, "--exact", "--ignored"];
        cmdline.extend(["--nocapture", "--"]);
        cmdline.extend(words);
        let line = typed(&cmdline, shell.clone()).unwrap();
        let output = std::process::Command::new(exe)
            .args(before)
            .arg(&line)
            .output()
            .unwrap();
        let shown = String::from_utf8_lossy(&output.stdout).into_owned();
        shown
            .lines()
            .filter_map(|l| l.strip_prefix(ARGUMENT))
            .map(str::to_owned)
            .collect()
    }

    const SHOWS: &str = "app::run_again::tests::shows_its_arguments";
    const ARGUMENT: &str = "argument: ";

    /// Not a test: the program the test below has the shells run.
    #[test]
    #[ignore = "run by the test below"]
    fn shows_its_arguments() {
        println!();
        for word in std::env::args().skip_while(|a| a != "--").skip(1) {
            println!("{ARGUMENT}{word}");
        }
    }

    #[test]
    fn a_real_shell_passes_the_arguments_on_unchanged() {
        let words = ["my notes", "it's", "-Dkey.name=1", "@args", "$HOME", "a;b"];
        #[cfg(not(target_os = "windows"))]
        assert_eq!(reached(&ShellKind::Sh, "/bin/sh", &["-c"], &words), words);
        #[cfg(target_os = "windows")]
        {
            let flags = ["-NoProfile", "-Command"];
            let powershell = ShellKind::PowerShell;
            assert_eq!(
                reached(&powershell, "powershell.exe", &flags, &words),
                words
            );
            use crate::pty::bash_locator::windows_sys_probe::bash;
            if let Some(found) = bash().filter(|found| found.is_windows_bash()) {
                let exe = found.path.to_str().unwrap();
                assert_eq!(reached(&ShellKind::Bash, exe, &["-c"], &words), words);
                assert_eq!(
                    reached(&ShellKind::Bash, exe, &["-c"], &KEPT_BY_GIT_BASH),
                    KEPT_BY_GIT_BASH
                );
            }
        }
    }
}

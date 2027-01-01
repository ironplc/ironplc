//! Decides when a command line program writes color.

use std::env;
use std::ffi::OsStr;
use std::io::{stderr, IsTerminal};

/// Returns true if a program should color what it writes to standard error.
///
/// Color is for a person reading a terminal: escape codes in piped output are
/// noise to the program reading it. It is also off when `NO_COLOR` is set to
/// a non-empty value, as <https://no-color.org> specifies, and when `TERM`
/// says that the terminal cannot show it.
pub fn use_color_on_stderr() -> bool {
    use_color(
        stderr().is_terminal(),
        env::var_os("NO_COLOR").as_deref(),
        env::var_os("TERM").as_deref(),
    )
}

/// The rule of [`use_color_on_stderr`], given the values of the environment
/// variables `NO_COLOR` and `TERM`.
fn use_color(is_terminal: bool, no_color: Option<&OsStr>, term: Option<&OsStr>) -> bool {
    let refused = no_color.is_some_and(|value| !value.is_empty());
    let incapable = term.is_some_and(|value| value == "dumb");
    is_terminal && !refused && !incapable
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    /// Color needs a terminal that can show it and a user who has not
    /// refused it.
    #[rstest]
    #[case::terminal(true, None, Some("xterm"), true)]
    #[case::terminal_without_term(true, None, None, true)]
    #[case::empty_no_color(true, Some(""), Some("xterm"), true)]
    #[case::no_color(true, Some("1"), Some("xterm"), false)]
    #[case::dumb_terminal(true, None, Some("dumb"), false)]
    #[case::not_a_terminal(false, None, Some("xterm"), false)]
    fn use_color_when_environment_then_expected(
        #[case] is_terminal: bool,
        #[case] no_color: Option<&str>,
        #[case] term: Option<&str>,
        #[case] expected: bool,
    ) {
        let actual = use_color(is_terminal, no_color.map(OsStr::new), term.map(OsStr::new));
        assert_eq!(actual, expected);
    }
}

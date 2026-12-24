//! Refusing a program whose debug section would hold a name too long for
//! it (REQ-CF-codegen-046).
//!
//! The debug section writes each name after a one-byte length, so a name
//! longer than 255 bytes would not read back: a reader drops the whole
//! section, and with it every name. The check reads the names from the
//! finished container, so it covers each name the compiler records, also
//! one it forms from a name in the source, such as a program's
//! `<name>_init`.

use ironplc_container::debug_section::MAX_NAME_BYTES;
use ironplc_container::Container;
use ironplc_ir::FileId;
use ironplc_ir::{Diagnostic, Label};

/// How many characters of a name too long to record a diagnostic shows.
const SHOWN_CHARACTERS: usize = 32;

/// P9997 at the first name the debug section of `container` holds that is
/// longer than [`MAX_NAME_BYTES`] bytes.
pub(crate) fn check(container: &Container) -> Result<(), Diagnostic> {
    let long = container
        .debug_section
        .as_ref()
        .and_then(|debug| debug.long_names().next());
    let Some(name) = long else {
        return Ok(());
    };
    // The container holds no source location, so the message names the
    // name instead.
    Err(Diagnostic::not_supported(Label::file(
        FileId::default(),
        format!("Name longer than {MAX_NAME_BYTES} bytes"),
    ))
    .with_context("name", &shown(name))
    .with_context("bytes", &name.len().to_string()))
}

/// The first [`SHOWN_CHARACTERS`] characters of `name`, and an ellipsis
/// when it has more.
fn shown(name: &str) -> String {
    let mut characters = name.chars();
    let mut shown: String = characters.by_ref().take(SHOWN_CHARACTERS).collect();
    if characters.next().is_some() {
        shown.push('…');
    }
    shown
}

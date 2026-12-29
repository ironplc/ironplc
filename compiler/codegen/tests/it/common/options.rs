//! The options a test compiles with, named by what the test needs rather than
//! by how the options select it.

use ironplc_parser::options::{BaseSetName, CompilerOptions};

/// `options` with the names IEC 61131-3 Edition 3 adds to the standard
/// library: `ATAN2`, and `CTU_INT`, `CTD_INT` and `CTUD_INT`. They are the
/// `iec61131-3-ed3` base set's.
pub fn with_edition_3_names(options: CompilerOptions) -> CompilerOptions {
    CompilerOptions {
        base_set: BaseSetName::Iec61131_3Ed3,
        ..options
    }
}

//! Compile-time check that the container lists each function at the index
//! of its id (REQ-CF-codegen-036).
//!
//! A reader of the container finds a function by its id as an index into
//! the function directory, so a `CALL`, `METHOD_CALL` or `FB_CALL` naming
//! function `n` runs the body at entry `n`, with that entry's stack depth
//! and parameter count. A body listed at another index makes every call of
//! it run the wrong body: the verifier reports that only when the two bodies
//! differ in shape, and otherwise the program computes the wrong values.
//! So a directory out of order is a codegen defect, reported as P9998
//! before the container escapes codegen.

use ironplc_container::Container;
use ironplc_ir::FileId;
use ironplc_ir::{Diagnostic, Label};

/// Verifies that each entry of `container`'s function directory is at the
/// index of its function id.
///
/// A violation is reported as [`Problem::InternalError`] (P9998): it is a
/// bug in the compiler rather than a mistake in the program being compiled.
///
/// [`Problem::InternalError`]: ironplc_problems::Problem::InternalError
pub(crate) fn verify_function_directory(container: &Container) -> Result<(), Diagnostic> {
    for (index, entry) in container.code.functions.iter().enumerate() {
        if usize::from(entry.function_id.raw()) != index {
            return Err(Diagnostic::internal_error_at(Label::file(
                FileId::default(),
                format!(
                    "codegen listed function {} at index {index} of the function directory",
                    entry.function_id.raw()
                ),
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use ironplc_container::{opcode, ContainerBuilder, FunctionId};

    use super::verify_function_directory;

    const RET_VOID: &[u8] = &[opcode::RET_VOID];

    #[test]
    fn verify_function_directory_when_each_function_at_its_id_then_ok() {
        let container = ContainerBuilder::new()
            .add_function(FunctionId::new(0), RET_VOID, 0, 0, 0)
            .add_function(FunctionId::new(1), RET_VOID, 0, 0, 0)
            .add_function(FunctionId::new(2), RET_VOID, 0, 0, 0)
            .build();

        assert!(verify_function_directory(&container).is_ok());
    }

    #[test]
    fn verify_function_directory_when_function_at_other_index_then_internal_error() {
        let container = ContainerBuilder::new()
            .add_function(FunctionId::new(0), RET_VOID, 0, 0, 0)
            .add_function(FunctionId::new(2), RET_VOID, 0, 0, 0)
            .add_function(FunctionId::new(1), RET_VOID, 0, 0, 0)
            .build();

        let diagnostic = verify_function_directory(&container).unwrap_err();

        assert_eq!(diagnostic.code, "P9998");
        assert!(diagnostic.primary.message.contains("function 2 at index 1"));
    }
}

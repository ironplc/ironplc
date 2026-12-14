//! Semantic rule that gates METHOD and PROPERTY declarations behind the
//! flags that allow them where they are declared.
//!
//! - In a PROGRAM, members need `--allow-program-methods` (P4108). CODESYS,
//!   TwinCAT and RuSTy accept them; IEC 61131-3 declares no members in a
//!   PROGRAM, so the Edition 3 dialect does not enable the flag.
//! - Anywhere, members need `--allow-fb-inheritance` (P4107). Without that
//!   flag the METHOD and PROPERTY keywords demote to identifiers, so text
//!   never reaches this rule with a member. A PLCopen XML file builds the
//!   declarations directly, which is how a member arrives here without the
//!   flag; reporting it keeps the file from compiling with its members
//!   silently left out.
//!
//! Per ADR-0040 the grammar accepts members in a PROGRAM unconditionally:
//! whether one is allowed is visible only in the parsed structure, so a
//! post-parse check enforces the flag.
//!
//! ## Fails (without `--allow-program-methods`)
//!
//! ```ignore
//! PROGRAM main
//! VAR
//!     x : INT;
//! END_VAR
//! METHOD Reset
//!     x := 0;
//! END_METHOD
//!     x := x + 1;
//! END_PROGRAM
//! ```
use ironplc_dsl::{
    common::{FunctionBlockDeclaration, Library, LibraryElementKind, ProgramDeclaration},
    core::{Id, Located},
    diagnostic::{Diagnostic, Label},
    oop::{MethodDeclaration, PropertyDeclaration},
};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;

use crate::{result::SemanticResult, semantic_context::SemanticContext};

pub fn apply(
    lib: &Library,
    _context: &SemanticContext,
    options: &CompilerOptions,
) -> SemanticResult {
    let mut diagnostics = Vec::new();
    for element in &lib.elements {
        let (methods, properties, in_program) = match element {
            LibraryElementKind::FunctionBlockDeclaration(FunctionBlockDeclaration {
                methods,
                properties,
                ..
            }) => (methods, properties, false),
            LibraryElementKind::ProgramDeclaration(ProgramDeclaration {
                methods,
                properties,
                ..
            }) => (methods, properties, true),
            _ => continue,
        };
        let problem: fn() -> Problem = if !options.allow_fb_inheritance {
            || Problem::MemberDeclarationNotAllowed
        } else if in_program && !options.allow_program_methods {
            || Problem::ProgramMemberNotAllowed
        } else {
            continue;
        };
        report(&mut diagnostics, problem, methods, properties);
    }

    if diagnostics.is_empty() {
        Ok(())
    } else {
        Err(diagnostics)
    }
}

/// Reports `problem()` at each member's name, methods first.
fn report(
    diagnostics: &mut Vec<Diagnostic>,
    problem: fn() -> Problem,
    methods: &[MethodDeclaration],
    properties: &[PropertyDeclaration],
) {
    let members = methods.iter().map(|method| (&method.name, "Method")).chain(
        properties
            .iter()
            .map(|property| (&property.name, "Property")),
    );
    for (name, kind) in members {
        diagnostics.push(member_diagnostic(problem(), name, kind));
    }
}

fn member_diagnostic(problem: Problem, name: &Id, kind: &str) -> Diagnostic {
    Diagnostic::problem(
        problem,
        Label::span(name.span(), format!("{kind} declaration")),
    )
    .with_context_id("member", name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(allow_fb_inheritance: bool, allow_program_methods: bool) -> CompilerOptions {
        CompilerOptions {
            allow_fb_inheritance,
            allow_program_methods,
            ..CompilerOptions::default()
        }
    }

    const PROGRAM_WITH_MEMBERS: &str = "
PROGRAM main
VAR
    x : INT;
END_VAR
METHOD Reset
    x := 0;
END_METHOD
PROPERTY Value : INT
GET
    Value := x;
END_GET
END_PROPERTY
    x := x + 1;
END_PROGRAM";

    const BLOCK_WITH_METHOD: &str = "
FUNCTION_BLOCK FB_Counter
VAR
    x : INT;
END_VAR
METHOD Reset
    x := 0;
END_METHOD
    x := x + 1;
END_FUNCTION_BLOCK";

    rule_err!(
        apply_when_program_member_without_flag_then_error_per_member,
        PROGRAM_WITH_MEMBERS,
        [Problem::ProgramMemberNotAllowed; 2],
        opts(true, false)
    );

    rule_ok!(
        apply_when_program_member_with_flag_then_ok,
        PROGRAM_WITH_MEMBERS,
        opts(true, true)
    );

    rule_ok!(
        apply_when_block_member_without_program_flag_then_ok,
        BLOCK_WITH_METHOD,
        opts(true, false)
    );

    /// Text cannot declare a member without `--allow-fb-inheritance`, so the
    /// library is resolved with it and checked without it, as a PLCopen XML
    /// file's library would be.
    #[test]
    fn apply_when_member_without_fb_inheritance_then_error() {
        for (source, expected) in [(BLOCK_WITH_METHOD, 1), (PROGRAM_WITH_MEMBERS, 2)] {
            let codes: Vec<String> = crate::test_helpers::rule_diagnostics_with(
                apply,
                source,
                &opts(true, true),
                &opts(false, true),
            )
            .into_iter()
            .map(|diagnostic| diagnostic.code)
            .collect();

            assert_eq!(
                codes,
                vec![Problem::MemberDeclarationNotAllowed.code().to_string(); expected]
            );
        }
    }
}

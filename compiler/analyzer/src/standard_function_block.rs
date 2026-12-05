//! Which standard function block a type is.
//!
//! A standard function block (`TON`, `CTU_DINT`, ...) is known by its type,
//! not by its spelling: a user-defined block named like one is a user-defined
//! block. The type environment records the identity on each standard block's
//! type ([`crate::TypeAttributes::standard_block`]), and a backend asks the
//! type rather than matching a name.

// The identity is the lowered program's too, which names the standard block
// a POU stands for; it is defined there and re-exported here.
pub use ironplc_ir::lowered::{CounterWidth, FirstCall, StandardFunctionBlock};

#[cfg(test)]
mod tests {
    use ironplc_dsl::common::TypeName;
    use ironplc_parser::options::CompilerOptions;
    use ironplc_problems::Problem;
    use spec_test_macro::spec_test;

    use super::*;
    use crate::stages::analyze;
    use crate::test_helpers::{diagnostic_codes, parse_and_resolve_types_with_options};

    /// The options that name the `INT` counters `CTU_INT`, `CTD_INT` and
    /// `CTUD_INT`.
    fn int_counter_names() -> CompilerOptions {
        CompilerOptions {
            allow_int_counter_names: true,
            ..CompilerOptions::default()
        }
    }

    /// The standard block identity the type environment records under
    /// `options` for the type `name`, in a library that declares a user
    /// block `CTU_UINT`.
    fn identity_of(name: &str, options: &CompilerOptions) -> Option<StandardFunctionBlock> {
        let (_, context) = parse_and_resolve_types_with_options(
            "
FUNCTION_BLOCK CTU_UINT
VAR_INPUT CU : BOOL; END_VAR
VAR_OUTPUT CV : UINT; END_VAR
END_FUNCTION_BLOCK",
            options,
        );
        context
            .types()
            .get(&TypeName::from(name))
            .unwrap()
            .standard_block
    }

    /// The codes of the problems `analyze` reports for `program` under
    /// `options`.
    fn analyze_codes(program: &str, options: &CompilerOptions) -> Vec<String> {
        let library = ironplc_parser::parse_program(program, &Default::default(), options).unwrap();
        let diagnostics = match analyze(&[&library], options) {
            Ok((_, context)) => context.diagnostics().to_vec(),
            Err(diagnostics) => diagnostics,
        };
        diagnostic_codes(&diagnostics)
            .into_iter()
            .map(String::from)
            .collect()
    }

    #[spec_test(REQ_CB_analyzer_001)]
    fn standard_block_when_standard_counter_then_records_its_width() {
        let options = CompilerOptions::default();
        assert_eq!(
            Some(StandardFunctionBlock::Ctu(CounterWidth::Int)),
            identity_of("CTU", &options)
        );
        assert_eq!(
            Some(StandardFunctionBlock::Ctu(CounterWidth::Lint)),
            identity_of("ctu_lint", &options)
        );
    }

    #[spec_test(REQ_CB_analyzer_002)]
    fn standard_block_when_user_block_named_like_standard_then_none() {
        assert_eq!(None, identity_of("CTU_UINT", &CompilerOptions::default()));
    }

    #[spec_test(REQ_CW_analyzer_001)]
    fn standard_block_when_int_counter_name_allowed_then_records_plain_counter() {
        let options = int_counter_names();
        assert_eq!(
            Some(StandardFunctionBlock::Ctu(CounterWidth::Int)),
            identity_of("CTU_INT", &options)
        );
        assert_eq!(
            Some(StandardFunctionBlock::Ctd(CounterWidth::Int)),
            identity_of("ctd_int", &options)
        );
        assert_eq!(
            Some(StandardFunctionBlock::Ctud(CounterWidth::Int)),
            identity_of("Ctud_Int", &options)
        );
    }

    #[spec_test(REQ_CW_analyzer_001)]
    fn analyze_when_int_counter_name_allowed_then_ok() {
        let program = "
PROGRAM main
VAR up : CTU_INT; down : CTD_INT; both : CTUD_INT; out : INT; END_VAR
up(CU := TRUE, PV := 1, CV => out);
down(CD := TRUE, LD := FALSE, PV := 1);
both(CU := TRUE, CD := FALSE, R := FALSE, LD := FALSE, PV := 1);
END_PROGRAM";
        assert_eq!(
            analyze_codes(program, &int_counter_names()),
            Vec::<String>::new()
        );
    }

    #[spec_test(REQ_CW_analyzer_002)]
    fn analyze_when_int_counter_name_not_allowed_then_p2008() {
        let program = "
PROGRAM main
VAR up : CTU_INT; END_VAR
END_PROGRAM";
        assert_eq!(
            analyze_codes(program, &CompilerOptions::default()),
            [Problem::UndeclaredUnknownType.code()]
        );
    }

    #[spec_test(REQ_CW_analyzer_002)]
    fn standard_block_when_int_counter_name_not_allowed_then_user_block() {
        let (_, context) = parse_and_resolve_types_with_options(
            "
FUNCTION_BLOCK CTU_INT
VAR_INPUT CU : BOOL; END_VAR
END_FUNCTION_BLOCK",
            &CompilerOptions::default(),
        );
        assert_eq!(
            None,
            context
                .types()
                .get(&TypeName::from("CTU_INT"))
                .unwrap()
                .standard_block
        );
    }

    #[spec_test(REQ_CW_analyzer_003)]
    fn analyze_when_user_block_named_int_counter_and_allowed_then_p4013_and_p4015() {
        let program = "
FUNCTION_BLOCK CTD_INT
VAR_INPUT CD : BOOL; END_VAR
END_FUNCTION_BLOCK";
        assert_eq!(
            analyze_codes(program, &int_counter_names()),
            [
                Problem::PouDeclNameDuplicated.code(),
                Problem::StdlibTypeRedefinition.code()
            ]
        );
    }
}

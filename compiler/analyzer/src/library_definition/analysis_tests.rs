//! What analysis says about a TwinCAT program that uses `Tc2_Standard`'s
//! names, with and without the definition activated.

use ironplc_dsl::common::Library;
use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Profile};
use ironplc_problems::Problem;

use crate::stages::analyze;
use crate::test_helpers::{analyze_with_tc2_standard, codes, diagnostic_codes};

fn parse(source: &str, options: &CompilerOptions) -> Library {
    ironplc_parser::parse_program(source, &FileId::default(), options).expect("parses")
}

/// A program with a `STRING` `s` and `t`, an `INT` `n`, and `decl` among its
/// variables, whose body is `body`.
fn program(decl: &str, body: &str) -> String {
    format!(
        "PROGRAM main
VAR s : STRING; t : STRING; n : INT; {decl} END_VAR
{body}
END_PROGRAM"
    )
}

fn twincat() -> CompilerOptions {
    CompilerOptions::from_profile(Profile::TwinCat)
}

/// The problem codes of `source` under `options`, with `Tc2_Standard`
/// activated.
fn codes_with_tc2_standard(source: &str, options: &CompilerOptions) -> Vec<String> {
    let library = parse(source, options);
    let (_, context) = analyze_with_tc2_standard(&[&library], options).expect("analyzes");
    diagnostic_codes(context.diagnostics())
        .into_iter()
        .map(str::to_string)
        .collect()
}

/// The problem codes of `source` under `options`, with no library.
fn codes_without(source: &str, options: &CompilerOptions) -> Vec<String> {
    let library = parse(source, options);
    let (_, context) = analyze(&[&library], options).expect("analyzes");
    diagnostic_codes(context.diagnostics())
        .into_iter()
        .map(str::to_string)
        .collect()
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_007)]
fn analyze_when_twincat_without_tc2_standard_then_len_undeclared() {
    let codes_found = codes_without(&program("", "n := LEN(STR := s);"), &twincat());

    assert_eq!(codes_found, codes(&[Problem::FunctionCallUndeclared]));
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_007)]
fn analyze_when_twincat_without_tc2_standard_then_ton_undeclared_type() {
    let codes_found = codes_without(&program("timer : TON;", ""), &twincat());

    assert_eq!(codes_found, codes(&[Problem::UndeclaredUnknownType]));
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_013)]
fn analyze_when_tc2_standard_then_len_of_str_binds() {
    let codes_found = codes_with_tc2_standard(&program("", "n := LEN(STR := s);"), &twincat());

    assert!(codes_found.is_empty(), "{codes_found:?}");
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_014)]
fn analyze_when_tc2_standard_then_len_of_in_undeclared_input() {
    let codes_found = codes_with_tc2_standard(&program("", "n := LEN(IN := s);"), &twincat());

    assert_eq!(
        codes_found,
        codes(&[Problem::FunctionCallNamedArgUndeclared])
    );
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_015)]
fn analyze_when_tc2_standard_then_concat_of_str1_and_str2_binds() {
    let codes_found = codes_with_tc2_standard(
        &program("", "s := CONCAT(STR1 := s, STR2 := t);"),
        &twincat(),
    );

    assert!(codes_found.is_empty(), "{codes_found:?}");
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_015)]
fn analyze_when_tc2_standard_then_concat_of_three_wrong_count() {
    let codes_found = codes_with_tc2_standard(&program("", "s := CONCAT(s, t, s);"), &twincat());

    assert_eq!(codes_found, codes(&[Problem::FunctionCallWrongArgCount]));
}

#[test]
fn analyze_when_tc2_standard_then_its_blocks_and_w_functions_bind() {
    let codes_found = codes_with_tc2_standard(
        &program(
            "w : WSTRING; c : CTU; r : RS; tm : TON; trig : R_TRIG;",
            "c(CU := TRUE, RESET := FALSE, PV := 3);
r(SET := TRUE, RESET1 := FALSE);
tm(IN := r.Q1, PT := T#1s);
trig(CLK := tm.Q);
n := WLEN(STR := w) + WORD_TO_INT(c.CV);
w := WCONCAT(STR1 := w, STR2 := w);
s := LEFT(STR := s, SIZE := 3);",
        ),
        &twincat(),
    );

    assert!(codes_found.is_empty(), "{codes_found:?}");
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_016)]
fn analyze_when_iec_base_set_and_tc2_standard_then_duplicates() {
    let codes_found = codes_with_tc2_standard(&program("", "n := 1;"), &CompilerOptions::default());

    assert!(
        codes_found.contains(&Problem::FunctionDeclNameDuplicated.code().to_string()),
        "{codes_found:?}"
    );
    assert!(
        codes_found.contains(&Problem::StdlibTypeRedefinition.code().to_string()),
        "{codes_found:?}"
    );
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_017)]
fn analyze_when_tc2_standard_prefix_then_names_its_entries() {
    let options = CompilerOptions {
        allow_qualified_names: true,
        ..twincat()
    };
    let codes_found = codes_with_tc2_standard(
        &program(
            "timer : Tc2_Standard.TON;",
            "n := Tc2_Standard.LEN(STR := s);",
        ),
        &options,
    );

    assert!(codes_found.is_empty(), "{codes_found:?}");
}

/// The analyzed library and problem codes of `source` under the twincat
/// profile, with the test definition `IronPLC_Test` activated.
fn analyze_with_test_definition(source: &str) -> (Library, Vec<String>) {
    let options = twincat();
    let library = parse(source, &options);
    let mut files = crate::library_files::LibraryFiles::new();
    files.activate_definition("IronPLC_Test");
    let (library, context) =
        crate::stages::analyze_with_library_files(&[&library], &files, &options).expect("analyzes");
    let codes = diagnostic_codes(context.diagnostics())
        .into_iter()
        .map(str::to_string)
        .collect();
    (library, codes)
}

/// The inputs of the first call of `MID_AT` in `library`, in the order the
/// call lists them, each as its name and the text of its value.
fn mid_at_inputs(library: &Library) -> Vec<(String, String)> {
    use ironplc_dsl::textual::{Expr, ExprKind, Function};
    use ironplc_dsl::visitor::Visitor;
    struct FindCall(Option<Function>);
    impl Visitor<()> for FindCall {
        type Value = ();
        fn visit_function(&mut self, node: &Function) -> Result<(), ()> {
            if self.0.is_none() && node.name.original() == "MID_AT" {
                self.0 = Some(node.clone());
            }
            node.recurse_visit(self)
        }
    }
    fn value(expr: &Expr) -> String {
        use ironplc_dsl::common::ConstantKind;
        use ironplc_dsl::textual::{SymbolicVariableKind, Variable};
        match &expr.kind {
            ExprKind::Const(ConstantKind::IntegerLiteral(literal)) => literal.to_string(),
            ExprKind::Variable(Variable::Symbolic(SymbolicVariableKind::Named(named))) => {
                named.name.original().to_string()
            }
            other => format!("{other:?}"),
        }
    }
    let mut find = FindCall(None);
    let _ = find.walk(library);
    let call = find.0.expect("calls MID_AT");
    call.param_assignment
        .iter()
        .filter_map(|param| match param {
            ironplc_dsl::textual::ParamAssignmentKind::NamedInput(input) => {
                Some((input.name.original().to_string(), value(&input.expr)))
            }
            _ => None,
        })
        .collect()
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_010)]
fn analyze_when_entry_inputs_give_operand_numbers_then_named_call_binds_each_to_its_operand() {
    let (library, codes) = analyze_with_test_definition(&program(
        "",
        "t := MID_AT(START := 2, COUNT := 3, STR := s);",
    ));

    assert!(codes.is_empty(), "{codes:?}");
    assert_eq!(
        mid_at_inputs(&library),
        vec![
            ("STR".to_string(), "s".to_string()),
            ("COUNT".to_string(), "3".to_string()),
            ("START".to_string(), "2".to_string()),
        ]
    );
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_010)]
fn analyze_when_entry_inputs_give_operand_numbers_then_positional_call_binds_in_vendor_order() {
    let (library, codes) = analyze_with_test_definition(&program("", "t := MID_AT(2, s, 3);"));

    assert!(codes.is_empty(), "{codes:?}");
    assert_eq!(
        mid_at_inputs(&library),
        vec![
            ("STR".to_string(), "s".to_string()),
            ("COUNT".to_string(), "3".to_string()),
            ("START".to_string(), "2".to_string()),
        ]
    );
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_010)]
fn analyze_when_entry_inputs_give_operand_numbers_and_positional_in_operation_order_then_type_error(
) {
    let (_, codes) = analyze_with_test_definition(&program("", "t := MID_AT(s, 3, 2);"));

    assert_eq!(
        codes,
        crate::test_helpers::codes(&[
            Problem::FunctionCallArgTypeMismatch,
            Problem::FunctionCallArgTypeMismatch
        ])
    );
}

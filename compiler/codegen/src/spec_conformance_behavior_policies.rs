//! Spec conformance tests for behavior policies (codegen-owned requirements):
//! selecting the `STRING_TO_<numeric>` builtin, the `F_TRIG` type id and the
//! BCD builtins from the policies.
//!
//! Each test is annotated with `#[spec_test(REQ_BP_codegen_NNN)]`, which adds
//! `#[test]` and references a build-script-generated constant so the test
//! fails to compile if the requirement is removed from the spec. The
//! `all_spec_requirements_have_tests` meta-test in `spec_conformance` asserts
//! every codegen-owned requirement has a test.
//!
//! See `specs/design/behavior-policies.md`.

use ironplc_container::builtin::bcd::{self, Conversion, Width};
use ironplc_container::builtin::str_to_num::{self, Target};
use ironplc_container::policy::{
    BcdInvalidDigit, BcdOverflow, BehaviorPolicy, FTrigFirstCall, ShrNegative, StringToNumFailure,
    StringToNumNonNumeric,
};
use ironplc_container::{opcode, FunctionId};
use ironplc_ir::FileId;
use ironplc_parser::options::CompilerOptions;
use spec_test_macro::spec_test;

/// Every `STRING_TO_<integer>` function on the block and the target it
/// encodes; the bit-string functions share the unsigned target of their
/// width.
const FUNCTIONS: &[(&str, Target)] = &[
    ("UDINT", Target::U32),
    ("DWORD", Target::U32),
    ("DINT", Target::I32),
    ("USINT", Target::U8),
    ("BYTE", Target::U8),
    ("SINT", Target::I8),
    ("UINT", Target::U16),
    ("WORD", Target::U16),
    ("INT", Target::I16),
    ("LINT", Target::I64),
    ("ULINT", Target::U64),
    ("LWORD", Target::U64),
    ("REAL", Target::F32),
    ("LREAL", Target::F64),
];

/// A program converting the STRING `'1'` to `x : <type_name>` with
/// `STRING_TO_<type_name>`.
fn source(type_name: &str) -> String {
    format!(
        "PROGRAM main
VAR
    s : STRING := '1';
    x : {type_name};
END_VAR
    x := STRING_TO_{type_name}(s);
END_PROGRAM"
    )
}

/// Compiles [`source`] for `type_name` under the given policies and returns
/// the program body.
fn program_bytecode(
    type_name: &str,
    non_numeric: StringToNumNonNumeric,
    failure: StringToNumFailure,
) -> Vec<u8> {
    program_bytecode_of(&source(type_name), non_numeric, failure)
}

/// Compiles `source` under the given policies and returns the program body.
fn program_bytecode_of(
    source: &str,
    non_numeric: StringToNumNonNumeric,
    failure: StringToNumFailure,
) -> Vec<u8> {
    let options = CompilerOptions {
        policy_string_to_num_non_numeric: non_numeric,
        policy_string_to_num_failure: failure,
        ..CompilerOptions::default()
    };
    program_body(source, &options)
}

/// Compiles `source` under `options` and returns the program body.
fn program_body(source: &str, options: &CompilerOptions) -> Vec<u8> {
    let library = ironplc_parser::parse_program(source, &FileId::default(), options).unwrap();
    let (analyzed, ctx) = ironplc_analyzer::stages::analyze(&[&library], options).unwrap();
    let container = crate::test_support::compile_analyzed(&analyzed, &ctx).unwrap();
    container
        .code
        .get_function_bytecode(FunctionId::new(1))
        .unwrap()
        .to_vec()
}

/// The `BUILTIN` func_ids in `bytecode`, in order, walking the instructions
/// by their sizes so an operand byte is never mistaken for an opcode.
fn builtin_func_ids(bytecode: &[u8]) -> Vec<u16> {
    let mut func_ids = Vec::new();
    let mut pc = 0;
    while pc < bytecode.len() {
        let op = bytecode[pc];
        if op == opcode::BUILTIN {
            func_ids.push(u16::from_le_bytes([bytecode[pc + 1], bytecode[pc + 2]]));
        }
        pc += opcode::instruction_size(op);
    }
    func_ids
}

/// REQ-BP-codegen-001: for every function on the block, the builtin is the
/// one the block gives for its target and the selected policies, and only
/// that operand differs between selections.
#[spec_test(REQ_BP_codegen_001)]
fn codegen_spec_req_bp_001_builtin_selected_by_target_and_both_policies() {
    for (type_name, target) in FUNCTIONS {
        let baseline = program_bytecode(
            type_name,
            StringToNumNonNumeric::Reject,
            StringToNumFailure::Trap,
        );
        for non_numeric in StringToNumNonNumeric::ALL {
            for failure in StringToNumFailure::ALL {
                let bytecode = program_bytecode(type_name, *non_numeric, *failure);
                let expected = str_to_num::func_id(*target, *non_numeric, *failure);
                assert_eq!(builtin_func_ids(&bytecode), vec![expected], "{type_name}");

                assert_eq!(bytecode.len(), baseline.len());
                let differing = bytecode
                    .iter()
                    .zip(&baseline)
                    .filter(|(a, b)| a != b)
                    .count();
                let expected_differing = if expected == builtin_func_ids(&baseline)[0] {
                    0
                } else {
                    1
                };
                assert_eq!(
                    differing, expected_differing,
                    "{type_name} {non_numeric:?}/{failure:?}"
                );
            }
        }
    }
}

/// REQ-BP-codegen-002: the conversion emits no `TRUNC_*` of its own; the
/// instruction after the builtin is the value's consumer. The comparison
/// consumes the value directly, where an assignment to a sub-32-bit variable
/// would truncate on the store (a no-op on the in-range value the builtin
/// pushes, but not the conversion's doing).
#[spec_test(REQ_BP_codegen_002)]
fn codegen_spec_req_bp_002_no_truncation_after_the_builtin() {
    for (type_name, target) in FUNCTIONS {
        let source = format!(
            "PROGRAM main
VAR
    s : STRING := '1';
    x : {type_name};
    b : BOOL;
END_VAR
    b := STRING_TO_{type_name}(s) = x;
END_PROGRAM"
        );
        let bytecode = program_bytecode_of(
            &source,
            StringToNumNonNumeric::Reject,
            StringToNumFailure::Trap,
        );
        let position = bytecode.iter().position(|b| *b == opcode::BUILTIN).unwrap();
        // BUILTIN carries a two-byte func_id; the right-hand operand load,
        // at the target's width, is what follows the conversion.
        assert_eq!(bytecode[position + 3], load_opcode(*target), "{type_name}");
    }
}

/// The load opcode of the slot width a conversion to `target` is compared
/// at: the width the VM pushes for that target.
fn load_opcode(target: Target) -> u8 {
    match target {
        Target::U8 | Target::I8 | Target::U16 | Target::I16 | Target::U32 | Target::I32 => {
            opcode::LOAD_VAR_I32
        }
        Target::U64 | Target::I64 => opcode::LOAD_VAR_I64,
        Target::F32 => opcode::LOAD_VAR_F32,
        Target::F64 => opcode::LOAD_VAR_F64,
    }
}

/// Compiles a program that calls an `F_TRIG` under `first_call` and returns
/// the program body.
fn f_trig_bytecode(first_call: FTrigFirstCall) -> Vec<u8> {
    let source = "PROGRAM main
VAR
    edge : F_TRIG;
    clk : BOOL;
    q : BOOL;
END_VAR
    edge(CLK := clk, Q => q);
END_PROGRAM";
    let options = CompilerOptions {
        policy_f_trig_first_call: first_call,
        ..CompilerOptions::default()
    };
    program_body(source, &options)
}

/// The `FB_CALL` type ids in `bytecode`, in order.
fn fb_call_type_ids(bytecode: &[u8]) -> Vec<u16> {
    let mut type_ids = Vec::new();
    let mut pc = 0;
    while pc < bytecode.len() {
        let op = bytecode[pc];
        if op == opcode::FB_CALL {
            type_ids.push(u16::from_le_bytes([bytecode[pc + 1], bytecode[pc + 2]]));
        }
        pc += opcode::instruction_size(op);
    }
    type_ids
}

/// REQ-BP-codegen-003: an `F_TRIG` call is `FB_CALL` with the type id of the
/// selected alternative, and only that operand differs between selections.
#[spec_test(REQ_BP_codegen_003)]
fn codegen_spec_req_bp_003_f_trig_call_type_id_selected_by_policy() {
    let edge = f_trig_bytecode(FTrigFirstCall::Edge);
    let no_edge = f_trig_bytecode(FTrigFirstCall::NoEdge);

    assert_eq!(fb_call_type_ids(&edge), vec![0x0042]);
    assert_eq!(fb_call_type_ids(&no_edge), vec![0x0041]);
    assert_eq!(edge.len(), no_edge.len());
    let differing = edge.iter().zip(&no_edge).filter(|(a, b)| a != b).count();
    assert_eq!(differing, 1);
}

/// A program that decodes and encodes a bit string of each width.
const BCD_SOURCE: &str = "PROGRAM main
VAR
    b : BYTE; w : WORD; d : DWORD; l : LWORD;
    us : USINT; ui : UINT; ud : UDINT; ul : ULINT;
END_VAR
    us := BCD_TO_INT(b);
    ui := BCD_TO_INT(w);
    ud := BCD_TO_INT(d);
    ul := BCD_TO_INT(l);
    b := INT_TO_BCD(us);
    w := INT_TO_BCD(ui);
    d := INT_TO_BCD(ud);
    l := INT_TO_BCD(ul);
END_PROGRAM";

/// The BCD builtins in `bytecode`, in order: the other builtins it calls
/// convert the operands.
fn bcd_func_ids(bytecode: &[u8]) -> Vec<u16> {
    builtin_func_ids(bytecode)
        .into_iter()
        .filter(|id| bcd::decode(*id).is_some())
        .collect()
}

/// REQ-BP-codegen-004: `BCD_TO_INT` and `INT_TO_BCD` are `BUILTIN` with the
/// func_id the block gives for the width of the bit string and the selected
/// alternative, and only those operands differ between selections.
#[spec_test(REQ_BP_codegen_004)]
fn codegen_spec_req_bp_004_bcd_builtin_selected_by_width_and_policy() {
    let baseline = program_body(BCD_SOURCE, &CompilerOptions::default());
    for invalid_digit in BcdInvalidDigit::ALL {
        for overflow in BcdOverflow::ALL {
            let options = CompilerOptions {
                policy_bcd_invalid_digit: *invalid_digit,
                policy_bcd_overflow: *overflow,
                ..CompilerOptions::default()
            };
            let bytecode = program_body(BCD_SOURCE, &options);
            let decode = Conversion::BcdToInt(*invalid_digit);
            let encode = Conversion::IntToBcd(*overflow);
            let expected: Vec<u16> = [decode, encode]
                .iter()
                .flat_map(|conversion| Width::ALL.iter().map(|w| bcd::func_id(*conversion, *w)))
                .collect();
            assert_eq!(bcd_func_ids(&bytecode), expected);

            assert_eq!(bytecode.len(), baseline.len());
            let differing = bytecode
                .iter()
                .zip(&baseline)
                .filter(|(a, b)| a != b)
                .count();
            // A func_id's high byte is the block's, so a selection changes
            // one byte of each conversion whose alternative differs.
            let changed = Width::ALL.len()
                * (usize::from(*invalid_digit != BcdInvalidDigit::Trap)
                    + usize::from(*overflow != BcdOverflow::Trap));
            assert_eq!(differing, changed, "{invalid_digit:?}/{overflow:?}");
        }
    }
}

/// REQ-BP-codegen-005: a `STRING` or `WSTRING` declared without a length is
/// laid out with the selected default string length as its `max_length` in
/// the debug section's string layout.
#[spec_test(REQ_BP_codegen_005)]
fn codegen_spec_req_bp_005_unsized_string_laid_out_with_default_length() {
    let source = "PROGRAM main
VAR
    s : STRING;
    w : WSTRING;
END_VAR
END_PROGRAM";
    for length in [254u16, 80, 1000] {
        let options = CompilerOptions {
            policy_default_string_length: length,
            ..CompilerOptions::default()
        };
        let library = ironplc_parser::parse_program(source, &FileId::default(), &options).unwrap();
        let (analyzed, ctx) = ironplc_analyzer::stages::analyze(&[&library], &options).unwrap();
        let container = crate::test_support::compile_analyzed(&analyzed, &ctx).unwrap();

        let layouts = &container.debug_section.as_ref().unwrap().string_layouts;
        assert_eq!(layouts.len(), 2, "{length}");
        for layout in layouts {
            assert_eq!(layout.max_length, length);
        }
    }
}

/// REQ-BP-codegen-006: `SHR` of a signed integer compiles to the func_id of
/// the selected alternative at each width, and nothing else differs.
#[spec_test(REQ_BP_codegen_006)]
fn codegen_spec_req_bp_006_shr_of_signed_integer_selects_func_id_only() {
    let source = "PROGRAM main
VAR
    i : INT;
    l : LINT;
END_VAR
    i := SHR(i, 1);
    l := SHR(l, 1);
END_PROGRAM";
    let body = |policy_shr_negative| {
        let options = CompilerOptions {
            allow_integer_bit_shift: true,
            policy_shr_negative,
            ..CompilerOptions::default()
        };
        program_body(source, &options)
    };
    let builtin = |id: u16| {
        let [low, high] = id.to_le_bytes();
        [opcode::BUILTIN, low, high]
    };
    let trap = body(ShrNegative::Trap);
    let fill = body(ShrNegative::SignFill);
    for (bytecode, narrow, wide) in [
        (
            &trap,
            opcode::builtin::SHR_SIGNED_I32_TRAP,
            opcode::builtin::SHR_SIGNED_I64_TRAP,
        ),
        (
            &fill,
            opcode::builtin::SHR_SIGNED_I32_SIGN_FILL,
            opcode::builtin::SHR_SIGNED_I64_SIGN_FILL,
        ),
    ] {
        for id in [narrow, wide] {
            assert!(
                bytecode.windows(3).any(|window| window == builtin(id)),
                "{id:#06x} is not in {bytecode:02x?}"
            );
        }
    }
    assert_eq!(trap.len(), fill.len());
    // The two alternatives differ in the low byte of each func_id.
    let differing = trap.iter().zip(&fill).filter(|(a, b)| a != b).count();
    assert_eq!(differing, 2);
}

/// REQ-BP-codegen-007: an `LTIME` variable carries the debug type tag of the
/// storage policy it was compiled under, and a `TIME` the same tag under both.
#[spec_test(REQ_BP_codegen_007)]
fn codegen_spec_req_bp_007_ltime_debug_tag_follows_storage_policy() {
    use ironplc_container::debug_section::iec_type_tag;
    use ironplc_container::policy::LtimeStorage;

    let source = "PROGRAM main
VAR
    t : TIME;
    lt : LTIME;
END_VAR
END_PROGRAM";
    for (storage, ltime_tag) in [
        (LtimeStorage::SignedNanoseconds, iec_type_tag::LTIME),
        (
            LtimeStorage::UnsignedNanoseconds,
            iec_type_tag::LTIME_UNSIGNED,
        ),
    ] {
        let options = CompilerOptions {
            allow_long_time_types: true,
            policy_ltime_storage: storage,
            ..CompilerOptions::default()
        };
        let library = ironplc_parser::parse_program(source, &FileId::default(), &options).unwrap();
        let (analyzed, ctx) = ironplc_analyzer::stages::analyze(&[&library], &options).unwrap();
        let container = crate::test_support::compile_analyzed(&analyzed, &ctx).unwrap();

        let tag_of = |name: &str| {
            container
                .debug_section
                .as_ref()
                .unwrap()
                .var_names
                .iter()
                .find(|entry| entry.name == name)
                .map(|entry| entry.iec_type_tag)
        };
        assert_eq!(tag_of("t"), Some(iec_type_tag::TIME), "{storage:?}");
        assert_eq!(tag_of("lt"), Some(ltime_tag), "{storage:?}");
    }
}

/// REQ-BP-codegen-008: a `TIME` variable carries the debug type tag of the
/// storage policy it was compiled under, and a timer the `FB_CALL` type id.
#[spec_test(REQ_BP_codegen_008)]
fn codegen_spec_req_bp_008_time_debug_tag_and_timer_type_id_follow_storage_policy() {
    use ironplc_container::debug_section::iec_type_tag;
    use ironplc_container::policy::TimeStorage;

    let source = "PROGRAM main
VAR
    t : TIME;
    on_delay : TON;
    off_delay : TOF;
    pulse : TP;
END_VAR
    on_delay(IN := TRUE, PT := t);
    off_delay(IN := TRUE, PT := t);
    pulse(IN := TRUE, PT := t);
END_PROGRAM";
    for (storage, time_tag) in [
        (TimeStorage::SignedMilliseconds, iec_type_tag::TIME),
        (
            TimeStorage::UnsignedMilliseconds,
            iec_type_tag::TIME_UNSIGNED,
        ),
    ] {
        let options = CompilerOptions {
            policy_time_storage: storage,
            ..CompilerOptions::default()
        };
        let library = ironplc_parser::parse_program(source, &FileId::default(), &options).unwrap();
        let (analyzed, ctx) = ironplc_analyzer::stages::analyze(&[&library], &options).unwrap();
        let container = crate::test_support::compile_analyzed(&analyzed, &ctx).unwrap();

        let tag = container
            .debug_section
            .as_ref()
            .unwrap()
            .var_names
            .iter()
            .find(|entry| entry.name == "t")
            .map(|entry| entry.iec_type_tag);
        assert_eq!(tag, Some(time_tag), "{storage:?}");

        let code = container
            .code
            .get_function_bytecode(FunctionId::new(1))
            .unwrap();
        for type_id in opcode::fb_type::timers(storage) {
            let operand = type_id.to_le_bytes();
            assert!(
                code.windows(3)
                    .any(|w| w == [opcode::FB_CALL, operand[0], operand[1]]),
                "{storage:?}: no FB_CALL of {type_id:#06x}"
            );
        }
    }
}

use core::fmt;

use ironplc_container::builtin::{bcd, str_to_num};
use ironplc_container::{ConstantIndex, FbTypeId, FunctionId, ObjectTableDefect, TaskId, VarIndex};

/// Runtime traps that halt VM execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trap {
    DivideByZero,
    StackOverflow,
    StackUnderflow,
    InvalidInstruction(u8),
    InvalidConstantIndex(ConstantIndex),
    InvalidVariableIndex(VarIndex),
    InvalidFunctionId(FunctionId),
    WatchdogTimeout(TaskId),
    NegativeExponent,
    /// `SHR` was given a negative integer, whose result the targets leave to
    /// the processor (ADR-0082).
    NegativeShiftRight,
    NullDereference,
    InvalidBuiltinFunction(FunctionId),
    DataRegionOutOfBounds(u32),
    TempBufferExhausted,
    InvalidFbTypeId(FbTypeId),
    ArrayIndexOutOfBounds {
        var_index: VarIndex,
        index: i32,
        total_elements: u32,
    },
    /// An array subscript of a type wider than `DINT` held a value outside
    /// the range of `DINT`, so it names no element.
    SubscriptOutOfRange {
        value: i128,
    },
    UnexpectedEndOfBytecode,
    CallStackOverflow,
    /// The dispatch loop needed the topmost call frame -- to store the
    /// program counter back into it, or to pop it on a return -- and the
    /// frame stack was empty. The loop only runs while a frame is live, so
    /// this is a VM defect; it is a trap rather than a panic so that a
    /// broken invariant halts the VM through the fault path.
    CallStackUnderflow,
    InvalidCmpOp(u8),
    /// A string opcode encountered an operand whose `char_width` did not
    /// match the expected encoding. Per ADR-0034 the analyzer rejects
    /// cross-encoding operations statically; this trap is defense-in-depth
    /// against compiler bugs or tampered bytecode.
    EncodingMismatch {
        expected: u8,
        actual: u8,
    },
    /// A `char_width` byte read from a data-region header, temp buffer slot,
    /// constant-pool entry, or bytecode operand was neither `1` (STRING) nor
    /// `2` (WSTRING). The bytecode is malformed or has been tampered with.
    InvalidCharWidth(u8),
    /// The container's `header.max_call_depth` exceeds the frame-stack
    /// buffer provided by the embedder. The container was rejected by
    /// `Vm::load` before any code executed.
    ///
    /// `required` is the depth codegen declared the program needs;
    /// `capacity` is the size of the embedder's frame buffer. The
    /// embedder either grows the buffer or the program is recompiled
    /// with a shallower call chain.
    ProgramExceedsCallDepth {
        required: u16,
        capacity: u16,
    },
    /// The container's `header.max_call_depth` is zero. Every program needs
    /// at least one call frame for its entry function, so codegen always
    /// declares a depth of one or more; a zero means the field was never
    /// computed (a hand-built or legacy container). `Vm::load` rejects it
    /// before any code runs.
    ZeroCallDepth,
    /// The variable table has fewer slots than the container requires.
    /// `Vm::load` rejects the container before any code runs.
    ///
    /// `required` is the number of slots the container needs; `available` is
    /// the smaller of the variable count the container declares and the size
    /// of the embedder's variable buffer. For example, a container that sets
    /// `FLAG_HAS_SYSTEM_UPTIME` requires two slots, because every scan writes
    /// `__SYSTEM_UP_TIME` and `__SYSTEM_UP_LTIME` to slots 0 and 1.
    VariableTableTooSmall {
        required: u16,
        available: u16,
    },
    /// The container's object table, the record of the variables a
    /// reference can name (ADR-0089), does not describe storage the
    /// container has. `Vm::load` rejects the container before any code
    /// runs. Codegen writes a table that fits, so the container was built
    /// by hand or changed after it was compiled.
    InvalidObjectTable(ObjectTableDefect),
    /// A reference that is not null names no variable on the object table:
    /// its value is the number of no slot, and the offset of no byte, that
    /// a reference can name (ADR-0089). The value is the reference's.
    InvalidReference(u64),
    /// An access through a reference does not fit the variable the
    /// reference names (ADR-0089): at the byte `offset` of that variable
    /// there is no value held the way the access states, or the access
    /// reaches past the variable. `reference` is the reference's value.
    AccessDoesNotFit {
        reference: u64,
        offset: u32,
    },
    /// An instruction that follows a reference states the form of the value
    /// it reads or writes with a byte that states none.
    InvalidValueForm(u8),
    /// A `COPY_REGION` named a destination and a source whose array
    /// descriptors describe spans of different byte sizes.
    ///
    /// The copy length is derived from the descriptors rather than carried as
    /// an operand, so this is the check that a whole-aggregate assignment is
    /// moving like for like. Today the analyzer proves the two declared types
    /// are identical before codegen emits the instruction, so reaching this
    /// trap indicates a compiler defect. It is defined as a size disagreement
    /// rather than as an internal error because a future variable-length array
    /// (`ARRAY[*]`) has extents the analyzer cannot compare statically, at
    /// which point a correct compiler can produce this from a correct program.
    RegionSizeMismatch {
        dst_bytes: u32,
        src_bytes: u32,
    },
    /// A `STRING_TO_<numeric>` conversion compiled under the `trap` failure
    /// policy (ADR-0049) was given a string that is not convertible to its
    /// target: not a literal under the selected non-numeric policy, or a
    /// literal whose value does not fit the target type.
    ///
    /// `value` is the offending string, so the message names what was
    /// converted rather than only where.
    StringNotConvertible {
        target: str_to_num::Target,
        value: StringPreview,
    },
    /// A `BCD_TO_INT` conversion compiled under the `trap` alternative of the
    /// invalid-digit policy (ADR-0049) was given a bit string with a nibble
    /// above 9, so the bit string is not BCD.
    ///
    /// `bits` is the bit string, at `width`.
    BcdInvalidDigit {
        width: bcd::Width,
        bits: u64,
    },
    /// An `INT_TO_BCD` conversion compiled under the `trap` alternative of the
    /// overflow policy (ADR-0049) was given a value with more decimal digits
    /// than a bit string of `width` holds.
    ///
    /// `value` is the value read as unsigned, so a negative value appears as
    /// its bits read at its own width (`-1` as a `SINT` is 255).
    BcdOverflow {
        width: bcd::Width,
        value: u64,
    },
    /// A value stored into a `STRING` or `WSTRING` from outside the program
    /// ([`VmRunning::write_string`](crate::VmRunning::write_string)) has
    /// more code units than the string's `max_length`.
    ///
    /// An assignment in the program cuts an over-long value to fit; a value
    /// from outside is refused instead, and its caller checks the length
    /// before storing it. Reaching this trap means that check was missed,
    /// so it is a defect in the caller.
    StringCapacityExceeded {
        capacity: u16,
        length: usize,
    },
    /// The fuel the host set ran out: the program was about to take a jump
    /// or make a call and no fuel was left, so the VM trapped instead (see
    /// `specs/design/vm-instruction-budget.md`).
    ///
    /// This is the host's limit rather than a fault in the program; a host
    /// that set a limit tells the two apart by this variant.
    OutOfFuel,
}

/// The start of a `STRING` value, carried in a [`Trap`] so a message can
/// show the offending text.
///
/// A trap cannot own the string -- the VM is `no_std` and the value lives in
/// the data region -- so this keeps a bounded copy of its first bytes and
/// remembers whether more followed. Latin-1 bytes render as their characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StringPreview {
    bytes: [u8; StringPreview::CAPACITY],
    len: u8,
    truncated: bool,
}

impl StringPreview {
    /// How many bytes a preview keeps.
    pub const CAPACITY: usize = 16;

    /// A preview of `value`, keeping its first [`CAPACITY`](Self::CAPACITY)
    /// bytes.
    pub fn of(value: &[u8]) -> Self {
        let len = value.len().min(Self::CAPACITY);
        let mut bytes = [0u8; Self::CAPACITY];
        bytes[..len].copy_from_slice(&value[..len]);
        StringPreview {
            bytes,
            len: len as u8,
            truncated: value.len() > len,
        }
    }
}

impl fmt::Display for StringPreview {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("'")?;
        for &b in &self.bytes[..self.len as usize] {
            // Latin-1 maps byte-for-byte onto the first 256 code points.
            write!(f, "{}", b as char)?;
        }
        f.write_str("'")?;
        if self.truncated {
            f.write_str("...")?;
        }
        Ok(())
    }
}

/// The IEC 61131-3 type name a `STRING_TO_<numeric>` target converts to.
///
/// A bit-string function (`STRING_TO_BYTE`, `STRING_TO_WORD`,
/// `STRING_TO_DWORD`) shares the unsigned target of its width, so its trap
/// names the unsigned integer type; the encoding does not say which of the
/// two functions was called.
fn target_type_name(target: str_to_num::Target) -> &'static str {
    match target {
        str_to_num::Target::U32 => "UDINT",
        str_to_num::Target::I32 => "DINT",
        str_to_num::Target::U8 => "USINT",
        str_to_num::Target::I8 => "SINT",
        str_to_num::Target::U16 => "UINT",
        str_to_num::Target::I16 => "INT",
        str_to_num::Target::U64 => "ULINT",
        str_to_num::Target::I64 => "LINT",
        str_to_num::Target::F32 => "REAL",
        str_to_num::Target::F64 => "LREAL",
    }
}

/// The IEC 61131-3 bit-string type a BCD conversion reads or writes.
fn bit_string_type_name(width: bcd::Width) -> &'static str {
    match width {
        bcd::Width::B8 => "BYTE",
        bcd::Width::B16 => "WORD",
        bcd::Width::B32 => "DWORD",
        bcd::Width::B64 => "LWORD",
    }
}

// v_code() and exit_code() are generated from resources/problem-codes.csv
include!(concat!(env!("OUT_DIR"), "/trap_codes.rs"));

impl fmt::Display for Trap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Trap::DivideByZero => write!(f, "divide by zero"),
            Trap::StackOverflow => write!(f, "stack overflow"),
            Trap::StackUnderflow => write!(f, "stack underflow"),
            Trap::InvalidInstruction(op) => write!(f, "invalid instruction: 0x{op:02X}"),
            Trap::InvalidConstantIndex(i) => write!(f, "invalid constant index: {i}"),
            Trap::InvalidVariableIndex(i) => write!(f, "invalid variable index: {i}"),
            Trap::InvalidFunctionId(id) => write!(f, "invalid function ID: {id}"),
            Trap::WatchdogTimeout(id) => write!(f, "watchdog timeout on task {id}"),
            Trap::NegativeExponent => write!(f, "negative exponent"),
            Trap::NegativeShiftRight => write!(f, "right shift of a negative integer"),
            Trap::NullDereference => write!(f, "null reference dereference"),
            Trap::InvalidBuiltinFunction(id) => {
                write!(f, "invalid built-in function: 0x{:04X}", id.raw())
            }
            Trap::DataRegionOutOfBounds(offset) => {
                write!(f, "data region access out of bounds at offset {offset}")
            }
            Trap::TempBufferExhausted => write!(f, "temporary buffer pool exhausted"),
            Trap::InvalidFbTypeId(id) => {
                write!(f, "invalid FB type ID: 0x{:04X}", id.raw())
            }
            Trap::ArrayIndexOutOfBounds {
                var_index,
                index,
                total_elements,
            } => {
                write!(
                    f,
                    "array index out of bounds: index {index} for array variable {var_index} with {total_elements} elements"
                )
            }
            Trap::SubscriptOutOfRange { value } => {
                write!(f, "array subscript {value} is outside the range of DINT")
            }
            Trap::UnexpectedEndOfBytecode => write!(f, "bytecode ended mid-instruction"),
            Trap::CallStackOverflow => write!(f, "call stack overflow"),
            Trap::CallStackUnderflow => write!(f, "call stack underflow"),
            Trap::InvalidCmpOp(code) => write!(f, "invalid comparison operator code: 0x{code:02X}"),
            Trap::EncodingMismatch { expected, actual } => write!(
                f,
                "string encoding mismatch: expected char_width {expected}, got {actual}"
            ),
            Trap::InvalidCharWidth(value) => {
                write!(f, "invalid char_width byte: {value} (expected 1 or 2)")
            }
            Trap::ProgramExceedsCallDepth { required, capacity } => {
                write!(
                    f,
                    "program declares call depth {required} but VM frame buffer holds at most {capacity}"
                )
            }
            Trap::ZeroCallDepth => {
                write!(f, "container declares a maximum call depth of zero")
            }
            Trap::VariableTableTooSmall {
                required,
                available,
            } => {
                write!(
                    f,
                    "variable table too small: container requires {required} slots but {available} are available"
                )
            }
            Trap::InvalidObjectTable(defect) => {
                write!(f, "invalid object table: {defect}")
            }
            Trap::InvalidReference(reference) => {
                write!(f, "reference {reference:#x} names no variable")
            }
            Trap::AccessDoesNotFit { reference, offset } => {
                write!(
                    f,
                    "access at byte {offset} through reference {reference:#x} does not fit the variable it names"
                )
            }
            Trap::InvalidValueForm(value) => {
                write!(f, "invalid value form byte: {value}")
            }
            Trap::RegionSizeMismatch {
                dst_bytes,
                src_bytes,
            } => {
                write!(
                    f,
                    "region copy size mismatch: destination is {dst_bytes} bytes, source is {src_bytes} bytes"
                )
            }
            Trap::StringNotConvertible { target, value } => {
                write!(
                    f,
                    "string {value} is not convertible to {}",
                    target_type_name(*target)
                )
            }
            Trap::StringCapacityExceeded { capacity, length } => {
                write!(
                    f,
                    "string value of {length} code units exceeds its capacity of {capacity}"
                )
            }
            Trap::OutOfFuel => {
                write!(f, "out of fuel")
            }
            Trap::BcdInvalidDigit { width, bits } => {
                // One hex digit per nibble, so every BCD digit shows.
                let nibbles = width.digits() as usize;
                write!(
                    f,
                    "{}#16#{bits:0nibbles$X} is not BCD: a digit is above 9",
                    bit_string_type_name(*width)
                )
            }
            Trap::BcdOverflow { width, value } => {
                write!(
                    f,
                    "{value} does not fit in {} BCD digits ({})",
                    width.digits(),
                    bit_string_type_name(*width)
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;
    use spec_test_macro::spec_test;

    #[rstest]
    #[case(Trap::DivideByZero, "divide by zero")]
    #[case(Trap::StackOverflow, "stack overflow")]
    #[case(Trap::StackUnderflow, "stack underflow")]
    #[case(Trap::CallStackUnderflow, "call stack underflow")]
    #[case(Trap::InvalidInstruction(0xAB), "invalid instruction: 0xAB")]
    #[case(
        Trap::InvalidConstantIndex(ConstantIndex::new(5)),
        "invalid constant index: 5"
    )]
    #[case(
        Trap::InvalidVariableIndex(VarIndex::new(7)),
        "invalid variable index: 7"
    )]
    #[case(Trap::InvalidFunctionId(FunctionId::new(3)), "invalid function ID: 3")]
    #[case(Trap::WatchdogTimeout(TaskId::new(3)), "watchdog timeout on task 3")]
    #[case(Trap::NegativeExponent, "negative exponent")]
    #[case(Trap::NegativeShiftRight, "right shift of a negative integer")]
    #[case(Trap::NullDereference, "null reference dereference")]
    #[case(
        Trap::InvalidBuiltinFunction(FunctionId::new(0x0101)),
        "invalid built-in function: 0x0101"
    )]
    #[case(
        Trap::DataRegionOutOfBounds(42),
        "data region access out of bounds at offset 42"
    )]
    #[case(Trap::TempBufferExhausted, "temporary buffer pool exhausted")]
    #[case(
        Trap::InvalidFbTypeId(FbTypeId::new(0x0010)),
        "invalid FB type ID: 0x0010"
    )]
    #[case(
        Trap::ArrayIndexOutOfBounds {
            var_index: VarIndex::new(2),
            index: 10,
            total_elements: 5,
        },
        "array index out of bounds: index 10 for array variable 2 with 5 elements"
    )]
    #[case(
        Trap::SubscriptOutOfRange { value: 4294967295 },
        "array subscript 4294967295 is outside the range of DINT"
    )]
    #[case(Trap::UnexpectedEndOfBytecode, "bytecode ended mid-instruction")]
    #[case(Trap::CallStackOverflow, "call stack overflow")]
    #[case(
        Trap::StringNotConvertible {
            target: str_to_num::Target::U32,
            value: StringPreview::of(b"12abc"),
        },
        "string '12abc' is not convertible to UDINT"
    )]
    #[case(
        Trap::StringNotConvertible {
            target: str_to_num::Target::U32,
            value: StringPreview::of(b"0123456789abcdefghij"),
        },
        "string '0123456789abcdef'... is not convertible to UDINT"
    )]
    #[case(
        Trap::StringNotConvertible {
            target: str_to_num::Target::I8,
            value: StringPreview::of(b"300"),
        },
        "string '300' is not convertible to SINT"
    )]
    #[case(
        Trap::StringNotConvertible {
            target: str_to_num::Target::U8,
            value: StringPreview::of(b"-1"),
        },
        "string '-1' is not convertible to USINT"
    )]
    #[case(
        Trap::StringNotConvertible {
            target: str_to_num::Target::I16,
            value: StringPreview::of(b"32768"),
        },
        "string '32768' is not convertible to INT"
    )]
    #[case(
        Trap::StringNotConvertible {
            target: str_to_num::Target::U16,
            value: StringPreview::of(b"65536"),
        },
        "string '65536' is not convertible to UINT"
    )]
    #[case(
        Trap::StringNotConvertible {
            target: str_to_num::Target::I32,
            value: StringPreview::of(b"2147483648"),
        },
        "string '2147483648' is not convertible to DINT"
    )]
    #[case(
        Trap::StringNotConvertible {
            target: str_to_num::Target::I64,
            value: StringPreview::of(b"-1x"),
        },
        "string '-1x' is not convertible to LINT"
    )]
    #[case(
        Trap::StringNotConvertible {
            target: str_to_num::Target::U64,
            value: StringPreview::of(b"18446744073709551616"),
        },
        "string '1844674407370955'... is not convertible to ULINT"
    )]
    #[case(
        Trap::StringNotConvertible {
            target: str_to_num::Target::F32,
            value: StringPreview::of(b"1e39"),
        },
        "string '1e39' is not convertible to REAL"
    )]
    #[case(
        Trap::StringNotConvertible {
            target: str_to_num::Target::F64,
            value: StringPreview::of(b"NaN"),
        },
        "string 'NaN' is not convertible to LREAL"
    )]
    #[case(Trap::InvalidCmpOp(0x07), "invalid comparison operator code: 0x07")]
    #[case(
        Trap::EncodingMismatch { expected: 1, actual: 2 },
        "string encoding mismatch: expected char_width 1, got 2"
    )]
    #[case(
        Trap::InvalidCharWidth(7),
        "invalid char_width byte: 7 (expected 1 or 2)"
    )]
    #[case(
        Trap::ProgramExceedsCallDepth { required: 64, capacity: 32 },
        "program declares call depth 64 but VM frame buffer holds at most 32"
    )]
    #[case(Trap::ZeroCallDepth, "container declares a maximum call depth of zero")]
    #[case(
        Trap::VariableTableTooSmall { required: 2, available: 1 },
        "variable table too small: container requires 2 slots but 1 are available"
    )]
    #[case(
        Trap::InvalidObjectTable(ObjectTableDefect::RunOutOfRange { data_offset: 8 }),
        "invalid object table: the run at byte 8 ends outside the data region"
    )]
    #[case(Trap::InvalidReference(70000), "reference 0x11170 names no variable")]
    #[case(
        Trap::AccessDoesNotFit { reference: 3, offset: 16 },
        "access at byte 16 through reference 0x3 does not fit the variable it names"
    )]
    #[case(Trap::InvalidValueForm(9), "invalid value form byte: 9")]
    #[case(
        Trap::StringCapacityExceeded { capacity: 4, length: 5 },
        "string value of 5 code units exceeds its capacity of 4"
    )]
    #[case(
        Trap::BcdInvalidDigit { width: bcd::Width::B8, bits: 0x1A },
        "BYTE#16#1A is not BCD: a digit is above 9"
    )]
    #[case(
        Trap::BcdInvalidDigit { width: bcd::Width::B16, bits: 0xA },
        "WORD#16#000A is not BCD: a digit is above 9"
    )]
    #[case(
        Trap::BcdInvalidDigit { width: bcd::Width::B64, bits: 0xF000_0000_0000_0000 },
        "LWORD#16#F000000000000000 is not BCD: a digit is above 9"
    )]
    #[case(
        Trap::BcdOverflow { width: bcd::Width::B8, value: 123 },
        "123 does not fit in 2 BCD digits (BYTE)"
    )]
    #[case(
        Trap::BcdOverflow { width: bcd::Width::B32, value: 100_000_000 },
        "100000000 does not fit in 8 BCD digits (DWORD)"
    )]
    fn trap_display_when_variant_then_expected(#[case] trap: Trap, #[case] expected: &str) {
        assert_eq!(format!("{trap}"), expected);
    }

    #[rstest]
    #[case(Trap::DivideByZero, "V4001")]
    #[case(Trap::NegativeExponent, "V4002")]
    #[case(Trap::WatchdogTimeout(TaskId::new(0)), "V4003")]
    #[case(Trap::NullDereference, "V4004")]
    #[case(
        Trap::ArrayIndexOutOfBounds {
            var_index: VarIndex::new(0),
            index: 10,
            total_elements: 5,
        },
        "V4005"
    )]
    #[case(
        Trap::StringNotConvertible {
            target: str_to_num::Target::U32,
            value: StringPreview::of(b""),
        },
        "V4006"
    )]
    #[case(Trap::SubscriptOutOfRange { value: -2147483649 }, "V4007")]
    #[case(Trap::BcdInvalidDigit { width: bcd::Width::B8, bits: 0x1A }, "V4008")]
    #[case(Trap::BcdOverflow { width: bcd::Width::B8, value: 100 }, "V4009")]
    #[case(Trap::OutOfFuel, "V4010")]
    #[case(Trap::NegativeShiftRight, "V4011")]
    #[case(Trap::StackOverflow, "V9001")]
    #[case(Trap::StackUnderflow, "V9002")]
    #[case(Trap::InvalidInstruction(0xFF), "V9003")]
    #[case(Trap::InvalidConstantIndex(ConstantIndex::new(42)), "V9004")]
    #[case(Trap::InvalidVariableIndex(VarIndex::new(7)), "V9005")]
    #[case(Trap::InvalidFunctionId(FunctionId::new(3)), "V9006")]
    #[case(Trap::InvalidBuiltinFunction(FunctionId::new(0x0101)), "V9007")]
    #[case(Trap::InvalidFbTypeId(FbTypeId::new(0x0010)), "V9010")]
    #[case(Trap::UnexpectedEndOfBytecode, "V9011")]
    #[case(Trap::InvalidCmpOp(0xFF), "V9013")]
    #[case(Trap::EncodingMismatch { expected: 1, actual: 2 }, "V9014")]
    #[case(Trap::InvalidCharWidth(7), "V9015")]
    #[case(
        Trap::ProgramExceedsCallDepth { required: 64, capacity: 32 },
        "V9016"
    )]
    #[case(Trap::ZeroCallDepth, "V9017")]
    #[case(Trap::VariableTableTooSmall { required: 2, available: 1 }, "V9019")]
    #[case(Trap::CallStackUnderflow, "V9020")]
    #[case(Trap::StringCapacityExceeded { capacity: 4, length: 5 }, "V9021")]
    #[case(
        Trap::InvalidObjectTable(ObjectTableDefect::RunOutOfRange { data_offset: 8 }),
        "V9022"
    )]
    #[case(Trap::InvalidReference(70000), "V4012")]
    #[case(Trap::AccessDoesNotFit { reference: 3, offset: 16 }, "V4013")]
    #[case(Trap::InvalidValueForm(9), "V9023")]
    fn v_code_when_variant_then_expected(#[case] trap: Trap, #[case] expected: &str) {
        assert_eq!(trap.v_code(), expected);
    }

    #[test]
    fn exit_code_when_user_error_then_1() {
        assert_eq!(Trap::DivideByZero.exit_code(), 1);
        assert_eq!(Trap::NegativeExponent.exit_code(), 1);
        assert_eq!(Trap::NegativeShiftRight.exit_code(), 1);
        assert_eq!(Trap::NullDereference.exit_code(), 1);
        assert_eq!(Trap::InvalidReference(70000).exit_code(), 1);
        assert_eq!(
            Trap::AccessDoesNotFit {
                reference: 3,
                offset: 16
            }
            .exit_code(),
            1
        );
        assert_eq!(Trap::WatchdogTimeout(TaskId::new(0)).exit_code(), 1);
        assert_eq!(
            Trap::ArrayIndexOutOfBounds {
                var_index: VarIndex::new(0),
                index: 0,
                total_elements: 0,
            }
            .exit_code(),
            1
        );
        assert_eq!(Trap::SubscriptOutOfRange { value: 0 }.exit_code(), 1);
        assert_eq!(
            Trap::BcdInvalidDigit {
                width: bcd::Width::B8,
                bits: 0x1A
            }
            .exit_code(),
            1
        );
        assert_eq!(
            Trap::BcdOverflow {
                width: bcd::Width::B8,
                value: 100
            }
            .exit_code(),
            1
        );
    }

    #[spec_test(REQ_FU_vm_023)]
    fn out_of_fuel_when_coded_then_v4010_exit_1() {
        let trap = Trap::OutOfFuel;
        assert_eq!(trap.v_code(), "V4010");
        assert_eq!(trap.exit_code(), 1);
        assert_eq!(format!("{trap}"), "out of fuel");
    }

    #[test]
    fn exit_code_when_internal_error_then_3() {
        assert_eq!(Trap::StackOverflow.exit_code(), 3);
        assert_eq!(Trap::StackUnderflow.exit_code(), 3);
        assert_eq!(Trap::InvalidInstruction(0).exit_code(), 3);
        assert_eq!(
            Trap::InvalidConstantIndex(ConstantIndex::new(0)).exit_code(),
            3
        );
        assert_eq!(Trap::InvalidVariableIndex(VarIndex::new(0)).exit_code(), 3);
        assert_eq!(Trap::InvalidFunctionId(FunctionId::new(0)).exit_code(), 3);
        assert_eq!(
            Trap::InvalidBuiltinFunction(FunctionId::new(0)).exit_code(),
            3
        );
        assert_eq!(Trap::InvalidFbTypeId(FbTypeId::new(0)).exit_code(), 3);
        assert_eq!(Trap::UnexpectedEndOfBytecode.exit_code(), 3);
        assert_eq!(Trap::InvalidCmpOp(0).exit_code(), 3);
        assert_eq!(
            Trap::EncodingMismatch {
                expected: 1,
                actual: 2,
            }
            .exit_code(),
            3
        );
        assert_eq!(Trap::InvalidCharWidth(7).exit_code(), 3);
        assert_eq!(
            Trap::ProgramExceedsCallDepth {
                required: 64,
                capacity: 32,
            }
            .exit_code(),
            3
        );
        assert_eq!(Trap::ZeroCallDepth.exit_code(), 3);
        assert_eq!(
            Trap::VariableTableTooSmall {
                required: 2,
                available: 1,
            }
            .exit_code(),
            3
        );
        assert_eq!(Trap::CallStackUnderflow.exit_code(), 3);
        assert_eq!(
            Trap::StringCapacityExceeded {
                capacity: 4,
                length: 5,
            }
            .exit_code(),
            3
        );
        assert_eq!(
            Trap::InvalidObjectTable(ObjectTableDefect::RunOutOfRange { data_offset: 8 })
                .exit_code(),
            3
        );
        assert_eq!(Trap::InvalidValueForm(9).exit_code(), 3);
    }
}

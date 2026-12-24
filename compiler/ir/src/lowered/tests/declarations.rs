//! Tests of what a variable's and a field's declaration says of it: its
//! section, its direct address, its retention and whether it is `CONSTANT`.

use super::*;

/// `%IX0.1`.
fn input_bit() -> DirectAddress {
    DirectAddress {
        area: AddressArea::Input,
        size: AddressSize::Bit,
        path: vec![0, 1],
    }
}

/// REQ-LOW-lowering-006, REQ-LOW-lowering-023, REQ-LOW-lowering-024: a
/// variable keeps the section, direct address and retention it is declared
/// with.
#[test]
fn push_declared_variable_when_declared_then_variable_keeps_its_declaration() {
    let mut f = fixture();
    let ty = f.ty(f.dint);
    let declared = Declared {
        section: Section::Global,
        location: Some(input_bit()),
        retention: Retention::Retain,
        constant: false,
    };

    let var =
        f.b.push_declared_variable(name("g"), Owner::Global, declared, ty)
            .unwrap();

    let variable = f.b.variables().get(var).unwrap();
    assert_eq!(variable.section(), Section::Global);
    assert_eq!(variable.location(), Some(&input_bit()));
    assert_eq!(variable.retention(), Retention::Retain);
}

/// A temporary lowering makes is declared by no one: it is a `Temporary`,
/// with no direct address and no retention.
#[test]
fn push_variable_when_temporary_then_temporary_without_address_or_retention() {
    let mut f = fixture();
    let ty = f.ty(f.dint);

    let var = f.b.push_variable(name("t"), Owner::Global, ty).unwrap();

    let variable = f.b.variables().get(var).unwrap();
    assert_eq!(variable.section(), Section::Temporary);
    assert_eq!(variable.location(), None);
    assert_eq!(variable.retention(), Retention::None);
    assert!(!variable.is_constant());
}

/// REQ-LOW-lowering-214: a variable keeps whether it is `CONSTANT`.
#[test]
fn push_declared_variable_when_constant_then_variable_is_constant() {
    let mut f = fixture();
    let ty = f.ty(f.dint);
    let declared = Declared {
        constant: true,
        ..Declared::in_section(Section::Global)
    };

    let var =
        f.b.push_declared_variable(name("g"), Owner::Global, declared, ty)
            .unwrap();

    assert!(f.b.variables().get(var).unwrap().is_constant());
}

/// A declared variable is refused an owner that is not a POU of the program,
/// as a temporary is.
#[test]
fn push_declared_variable_when_owner_not_a_pou_then_p9998() {
    let mut f = fixture();
    let ty = f.ty(f.dint);
    let foreign = ProgramBuilder::new().push_pou(name("other"));

    let result = f.b.push_declared_variable(
        name("x"),
        Owner::Pou(foreign),
        Declared::in_section(Section::Local),
        ty,
    );

    assert!(is_internal_error_naming(
        result,
        "ProgramBuilder::push_variable"
    ));
}

/// REQ-LOW-lowering-023, REQ-LOW-lowering-024: a field keeps the direct
/// address and retention it is declared with, as a program's located or
/// retained variable is a field of its instance; one declared with neither
/// has neither.
#[test]
fn field_declared_when_address_and_retention_then_field_keeps_them() {
    let f = fixture();
    let ty = f.ty(f.dint);

    let plain = Field::new("x", span(), Some(Section::Local), ty);
    let located = plain
        .clone()
        .declared(Some(input_bit()), Retention::Persistent, false);

    assert_eq!(plain.location, None);
    assert_eq!(plain.retention, Retention::None);
    assert_eq!(located.location, Some(input_bit()));
    assert_eq!(located.retention, Retention::Persistent);
}

/// REQ-LOW-lowering-214: a field keeps whether it is `CONSTANT`; one made
/// with no declaration is not.
#[test]
fn field_declared_when_constant_then_field_is_constant() {
    let f = fixture();
    let ty = f.ty(f.dint);

    let plain = Field::new("x", span(), Some(Section::Local), ty);
    let constant = plain.clone().declared(None, Retention::None, true);

    assert!(!plain.constant);
    assert!(constant.constant);
}

#[test]
fn direct_address_to_string_when_bit_then_writes_area_x_and_path() {
    assert_eq!(input_bit().to_string(), "%IX0.1");
}

#[test]
fn direct_address_to_string_when_sized_then_writes_area_size_letter_and_path() {
    let cases = [
        (AddressArea::Memory, AddressSize::Byte, "%MB4"),
        (AddressArea::Output, AddressSize::Word, "%QW4"),
        (AddressArea::Memory, AddressSize::DoubleWord, "%MD4"),
        (AddressArea::Input, AddressSize::LongWord, "%IL4"),
    ];

    for (area, size, expected) in cases {
        let path = vec![4];
        assert_eq!(DirectAddress { area, size, path }.to_string(), expected);
    }
}

/// An address of unspecified size is written without its path, even when it
/// has one.
#[test]
fn direct_address_to_string_when_size_unspecified_then_writes_area_and_star() {
    for path in [vec![], vec![4]] {
        let address = DirectAddress {
            area: AddressArea::Memory,
            size: AddressSize::Unspecified,
            path,
        };

        assert_eq!(address.to_string(), "%M*");
    }
}

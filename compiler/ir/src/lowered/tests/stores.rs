//! Tests of the `Store` expression's constructor and text form.

use super::*;

/// REQ-LOW-ir-208: a value stored in a whole variable is the value stored,
/// of its type.
#[test]
fn store_when_whole_variable_then_value_of_its_type() {
    let f = fixture();
    let stored = f.b.store(f.place(f.dint), int(5), span()).unwrap();
    assert_eq!(stored.ty(), DINT);
    assert_eq!(stored.to_string(), "(store i32s v0 (const i32s 5))");
}

/// REQ-LOW-ir-208: a `Store` is the value its place then holds, so it fits
/// a place whose range holds the stored place's range, as a `Read` of that
/// place does (REQ-LOW-lowering-046).
#[test]
fn store_when_stored_in_narrow_place_then_fits_as_read_of_its_place() {
    let f = fixture();
    let stored = f.b.store(f.place(f.sint), int(5), span()).unwrap();
    assert!(f.b.assign(f.place(f.int), stored, span()).is_ok());
    let stored = f.b.store(f.place(f.dint), int(5), span()).unwrap();
    assert!(f.b.assign(f.place(f.int), stored, span()).is_err());
}

/// REQ-LOW-ir-208: a value is kept only in a whole variable, so storing it
/// evaluates no subscript that reading it back would evaluate again.
#[test]
fn store_when_place_has_path_then_internal_error() {
    let f = fixture();
    let truncated = Expr::truncate(NarrowWidth::B16, int(1), span()).unwrap();
    assert!(is_internal_error_naming(
        f.b.store(f.field(), truncated, span()),
        "Expr::store"
    ));
}

/// REQ-LOW-ir-208: a `Store` stores what an `Assign` stores
/// (REQ-LOW-lowering-060, REQ-LOW-lowering-046, REQ-LOW-lowering-036).
#[test]
fn store_when_value_an_assign_refuses_then_internal_error() {
    let f = fixture();
    let other = fixture();
    let sum = Expr::binary(BinaryOp::Add, int(1), int(2), span()).unwrap();
    let refused = [
        (f.place(f.lreal), int(1)),
        (f.place(f.int), sum.clone()),
        (f.place(f.this), f.read(f.reference)),
        (f.place(f.dint), other.read(other.dint)),
    ];
    for (place, value) in refused {
        assert!(is_internal_error_naming(
            f.b.store(place, value, span()),
            "Expr::store"
        ));
    }
    let truncated = Expr::truncate(NarrowWidth::B16, sum, span()).unwrap();
    assert!(f.b.store(f.place(f.int), truncated, span()).is_ok());
}

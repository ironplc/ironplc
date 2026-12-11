//! Tests of the types lowering gives the program's variables.
//!
//! Each test that checks a requirement of `specs/design/lowered-program.md`
//! names it.

use ironplc_ir::lowered::{IntWidth, TypeKind};

use crate::test_support::lower;

/// REQ-LOW-lowering-190: an enumeration's underlying type is the integer
/// or bit string type its declaration names, and `INT` when it names none.
#[test]
fn lower_statement_when_enumeration_then_underlying_type_declared_or_int() {
    let outcome = lower(
        "TYPE SMALL : (A, B) WORD; END_TYPE
         TYPE PLAIN : (C, D); END_TYPE
         TYPE RENAMED : SMALL; END_TYPE
         FUNCTION F : DINT
           VAR s : SMALL; p : PLAIN; r : RENAMED; e : (X, Y); END_VAR
           s := A;
           p := C;
           r := B;
           e := Y;
           F := 0;
         END_FUNCTION",
        "F",
    );
    let underlying = |name: &str| {
        let variable = outcome
            .variables
            .iter()
            .find(|variable| variable.name().to_string() == name)
            .unwrap();
        let Some(TypeKind::Enumeration { underlying, .. }) = outcome.types.kind(variable.ty())
        else {
            panic!("{name} is not an enumeration");
        };
        outcome.types.kind(*underlying).cloned()
    };
    let word = |kind: Option<TypeKind>| {
        matches!(
            kind,
            Some(TypeKind::BitString {
                width: IntWidth::B16
            })
        )
    };
    let int = |kind: Option<TypeKind>| {
        matches!(
            kind,
            Some(TypeKind::Integer {
                width: IntWidth::B16,
                signed: true
            })
        )
    };
    assert!(word(underlying("s")));
    assert!(int(underlying("p")));
    assert!(word(underlying("r")));
    assert!(int(underlying("e")));
}

/// REQ-LOW-lowering-170, REQ-LOW-ir-176: the type of a function block that
/// `EXTENDS` another records it as its base and begins with its fields, those
/// the base inherits first, then has its own.
#[test]
fn lower_statement_when_block_extends_chain_then_type_begins_with_inherited_fields() {
    let outcome = lower(
        "FUNCTION_BLOCK Root VAR x : DINT; END_VAR END_FUNCTION_BLOCK
         FUNCTION_BLOCK Middle EXTENDS Root VAR_INPUT y : INT; END_VAR END_FUNCTION_BLOCK
         FUNCTION_BLOCK Leaf EXTENDS Middle VAR_OUTPUT z : BOOL; END_VAR END_FUNCTION_BLOCK
         PROGRAM main VAR l : Leaf; END_VAR l(); END_PROGRAM",
        "main",
    );
    let block = |name: &str| {
        outcome
            .types
            .iter()
            .find(|(_, entry)| entry.name.as_ref().is_some_and(|n| n.to_string() == name))
            .map(|(id, entry)| (id, entry.kind.clone()))
            .unwrap()
    };
    let field_names = |kind: &TypeKind| {
        let TypeKind::FunctionBlock { fields, .. } = kind else {
            panic!("not a function block");
        };
        fields
            .iter()
            .map(|field| field.name.to_string())
            .collect::<Vec<_>>()
    };
    let base = |kind: &TypeKind| {
        let TypeKind::FunctionBlock { base, .. } = kind else {
            panic!("not a function block");
        };
        *base
    };
    let (root, root_kind) = block("Root");
    let (middle, middle_kind) = block("Middle");
    let (_, leaf_kind) = block("Leaf");

    assert_eq!(field_names(&root_kind), ["x"]);
    assert_eq!(field_names(&middle_kind), ["x", "y"]);
    assert_eq!(field_names(&leaf_kind), ["x", "y", "z"]);
    assert_eq!(base(&root_kind), None);
    assert_eq!(base(&middle_kind), Some(root));
    assert_eq!(base(&leaf_kind), Some(middle));
}

/// REQ-LOW-lowering-195: a block that a reference in a block it extends
/// reaches is declared then, and defined once that block is, with it as its
/// base.
#[test]
fn lower_statement_when_base_refers_to_derived_then_derived_defined_after_base() {
    let outcome = lower(
        "FUNCTION_BLOCK Base VAR other : REF_TO Derived; n : DINT; END_VAR END_FUNCTION_BLOCK
         FUNCTION_BLOCK Derived EXTENDS Base VAR m : DINT; END_VAR END_FUNCTION_BLOCK
         PROGRAM main VAR b : Base; d : Derived; END_VAR b(); d(); END_PROGRAM",
        "main",
    );
    let block = |name: &str| {
        outcome
            .types
            .iter()
            .find(|(_, entry)| entry.name.as_ref().is_some_and(|n| n.to_string() == name))
            .map(|(id, entry)| (id, entry.kind.clone()))
            .unwrap()
    };
    let (base, base_kind) = block("Base");
    let (derived, derived_kind) = block("Derived");
    let TypeKind::FunctionBlock { fields, .. } = base_kind else {
        panic!("Base is not a function block");
    };
    let Some(TypeKind::Reference { target, .. }) = outcome.types.kind(fields[0].ty) else {
        panic!("other is not a reference");
    };
    let TypeKind::FunctionBlock {
        fields: derived_fields,
        base: derived_base,
        ..
    } = derived_kind
    else {
        panic!("Derived is not a function block");
    };

    assert_eq!(*target, derived);
    assert_eq!(derived_base, Some(base));
    assert_eq!(derived_fields.len(), 3);
}

//! Transforms the methods and properties CODESYS stores on a POU (see
//! `position/members.rs`) into the declarations the ST parser builds for
//! `METHOD ... END_METHOD` and `PROPERTY ... END_PROPERTY`.
//!
//! Whether the dialect allows them is not decided here: the analyzer's
//! `rule_pou_member_allowed` reports a member the options do not allow, as
//! it would for one written in text.

use ironplc_dsl::{
    common::{FunctionReturnType, MethodDeclaration, PropertyDeclaration},
    core::{Id, Located, SourceSpan},
    diagnostic::{Diagnostic, Label},
    member_qualifier::{AccessSpecifier, MemberQualifier, MemberQualifierKind, MemberQualifiers},
    textual::StmtKind,
};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;
use std::ops::Range;

use super::super::schema::{AccessModifier, Body, Interface, Pou, PouMethod, PouProperty};
use super::{make_id, parse_st_body, transform_data_type, transform_interface};

/// The methods of `pou`, in document order.
pub(super) fn transform_methods(
    pou: &Pou,
    file_id: &ironplc_dsl::core::FileId,
    options: &CompilerOptions,
) -> Result<Vec<MethodDeclaration>, Diagnostic> {
    pou.methods
        .iter()
        .map(|method| transform_method(method, file_id, options))
        .collect()
}

/// The properties of `pou`, in document order.
pub(super) fn transform_properties(
    pou: &Pou,
    file_id: &ironplc_dsl::core::FileId,
    options: &CompilerOptions,
) -> Result<Vec<PropertyDeclaration>, Diagnostic> {
    pou.properties
        .iter()
        .map(|property| transform_property(property, file_id, options))
        .collect()
}

fn transform_method(
    method: &PouMethod,
    file_id: &ironplc_dsl::core::FileId,
    options: &CompilerOptions,
) -> Result<MethodDeclaration, Diagnostic> {
    let name = make_id(&method.name, file_id);
    if method.is_abstract {
        return Err(abstract_member("method", &name));
    }
    Ok(MethodDeclaration {
        qualifiers: qualifiers(method.access, &name),
        accessor: None,
        return_type: return_type(method.interface.as_ref(), file_id)?,
        implicit_variables: vec![],
        variables: transform_interface(method.interface.as_ref(), file_id)?,
        edge_variables: vec![],
        body: statements(method.body.as_ref(), file_id, options)?,
        span: element_span(&method.range, file_id),
        result: Default::default(),
        name,
    })
}

/// The qualifiers an access modifier stands for. CODESYS writes no keyword
/// for it, so the qualifier points at the method's name.
fn qualifiers(access: Option<AccessModifier>, name: &Id) -> MemberQualifiers {
    let Some(access) = access else {
        return MemberQualifiers::default();
    };
    let specifier = match access {
        AccessModifier::Public => AccessSpecifier::Public,
        AccessModifier::Private => AccessSpecifier::Private,
        AccessModifier::Protected => AccessSpecifier::Protected,
        AccessModifier::Internal => AccessSpecifier::Internal,
    };
    MemberQualifiers::new(vec![MemberQualifier {
        kind: MemberQualifierKind::Access(specifier),
        span: name.span(),
    }])
}

fn transform_property(
    property: &PouProperty,
    file_id: &ironplc_dsl::core::FileId,
    options: &CompilerOptions,
) -> Result<PropertyDeclaration, Diagnostic> {
    let name = make_id(&property.name, file_id);
    if property.is_abstract {
        return Err(abstract_member("property", &name));
    }
    let span = element_span(&property.range, file_id);
    let Some(property_type) = return_type(property.interface.as_ref(), file_id)? else {
        return Err(Diagnostic::problem(
            Problem::XmlSchemaViolation,
            Label::span(
                span,
                format!("Property '{}' is missing a return type", property.name),
            ),
        ));
    };

    let get = match &property.get {
        Some(accessor) => Some(PropertyDeclaration::get_accessor(
            &name,
            &property_type,
            transform_interface(accessor.interface.as_ref(), file_id)?,
            vec![],
            statements(accessor.body.as_ref(), file_id, options)?,
            element_span(&accessor.range, file_id),
        )),
        None => None,
    };
    let set = match &property.set {
        Some(accessor) => Some(PropertyDeclaration::set_accessor(
            &name,
            &property_type,
            transform_interface(accessor.interface.as_ref(), file_id)?,
            vec![],
            statements(accessor.body.as_ref(), file_id, options)?,
            element_span(&accessor.range, file_id),
        )),
        None => None,
    };

    Ok(PropertyDeclaration {
        name,
        property_type,
        get,
        set,
        span,
    })
}

/// Builds the P9999 for an ABSTRACT member. Reading it as a concrete member
/// would give the block a member that does nothing, so it is reported
/// instead.
#[track_caller]
fn abstract_member(kind: &str, name: &Id) -> Diagnostic {
    Diagnostic::not_implemented(Label::span(
        name.span(),
        format!("ABSTRACT {kind} '{name}' in PLCopen XML"),
    ))
}

/// The `<returnType>` of an interface, if it has one.
fn return_type(
    interface: Option<&Interface>,
    file_id: &ironplc_dsl::core::FileId,
) -> Result<Option<FunctionReturnType>, Diagnostic> {
    interface
        .and_then(|interface| interface.return_type.as_ref())
        .map(|data_type| transform_data_type(data_type, file_id).map(FunctionReturnType::Named))
        .transpose()
}

/// The statements of a member's ST body. The parser has already rejected a
/// body in another language (`xml_parser::parse`).
fn statements(
    body: Option<&Body>,
    file_id: &ironplc_dsl::core::FileId,
    options: &CompilerOptions,
) -> Result<Vec<StmtKind>, Diagnostic> {
    match body.and_then(Body::st_body) {
        Some(st) => parse_st_body(&st.text, file_id, st.line_offset, st.col_offset, options),
        None => Ok(vec![]),
    }
}

fn element_span(range: &Range<usize>, file_id: &ironplc_dsl::core::FileId) -> SourceSpan {
    SourceSpan::range(range.start, range.end).with_file_id(file_id)
}

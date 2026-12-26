//! The shape of an expression that names a constant.
//!
//! An expression names a constant when it is exactly a bare name (`C`) or
//! a variable of a named global variable list (`GVL.C`, a TwinCAT
//! `.TcGVL`). Any other expression, `C + 1` included, names none.
//!
//! `xform_resolve_list_variables` runs before every pass that asks, so a
//! list's variable is a `ListVariable` here, whichever way the source writes
//! it, and a bare name or a field is no list's. Whether the name is a known
//! constant is for the pass that looks it up: each pass keeps its own table
//! of the constants it knows.

use std::fmt;

use ironplc_dsl::common::ConstantRef;
use ironplc_dsl::core::Id;
use ironplc_dsl::textual::*;

/// A reference to a named constant.
#[derive(Debug, PartialEq)]
pub(crate) enum ConstantReference<'a> {
    /// A bare name (`C`).
    Bare(&'a Id),
    /// The variable of a named global variable list (`GVL.C`).
    InList { list: &'a Id, name: &'a Id },
    /// The field of a variable (`v.C`). It is written as a list's constant
    /// is, but a field is no constant.
    Field { record: &'a Id, name: &'a Id },
}

impl<'a> ConstantReference<'a> {
    /// What `kind` names, when it is exactly a name, a list's variable or a
    /// field of either.
    ///
    /// A `LateBound` name is usually already resolved to a `Variable` by
    /// `xform_resolve_late_bound_expr_kind`, but a pass that runs before
    /// it sees the `LateBound` form, so both are accepted.
    pub(crate) fn of(kind: &'a ExprKind) -> Option<Self> {
        let variable = match kind {
            ExprKind::LateBound(late_bound) => {
                return Some(ConstantReference::Bare(&late_bound.value))
            }
            ExprKind::Variable(Variable::Symbolic(variable)) => variable,
            _ => return None,
        };
        match variable {
            SymbolicVariableKind::Named(named) => Some(ConstantReference::Bare(&named.name)),
            SymbolicVariableKind::InList(in_list) => Some(ConstantReference::InList {
                list: &in_list.list,
                name: &in_list.name,
            }),
            SymbolicVariableKind::Structured(structured) => {
                let record = match structured.record.as_ref() {
                    SymbolicVariableKind::Named(record) => &record.name,
                    SymbolicVariableKind::InList(in_list) => &in_list.name,
                    _ => return None,
                };
                let name = &structured.field;
                Some(ConstantReference::Field { record, name })
            }
            _ => None,
        }
    }
}

impl<'a> From<&'a ConstantRef> for ConstantReference<'a> {
    fn from(constant: &'a ConstantRef) -> Self {
        let name = &constant.name;
        match &constant.list {
            Some(list) => ConstantReference::InList { list, name },
            None => ConstantReference::Bare(name),
        }
    }
}

impl fmt::Display for ConstantReference<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConstantReference::Bare(name) => write!(f, "{name}"),
            ConstantReference::InList { list: first, name }
            | ConstantReference::Field {
                record: first,
                name,
            } => write!(f, "{first}.{name}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constant_folding::make_integer_constant;
    use ironplc_dsl::core::SourceSpan;

    fn one() -> ExprKind {
        ExprKind::Const(make_integer_constant(1, SourceSpan::default()))
    }

    #[test]
    fn of_when_late_bound_name_then_bare() {
        let kind = ExprKind::late_bound("C");
        assert_eq!(
            ConstantReference::of(&kind),
            Some(ConstantReference::Bare(&Id::from("C")))
        );
    }

    #[test]
    fn of_when_named_variable_then_bare() {
        let kind = ExprKind::named_variable("C");
        assert_eq!(
            ConstantReference::of(&kind),
            Some(ConstantReference::Bare(&Id::from("C")))
        );
    }

    #[test]
    fn of_when_list_variable_then_in_list() {
        let in_list = ListVariable {
            list: Id::from("GVL"),
            name: Id::from("C"),
        };
        let kind = ExprKind::Variable(Variable::Symbolic(SymbolicVariableKind::InList(Box::new(
            in_list,
        ))));
        assert_eq!(
            ConstantReference::of(&kind),
            Some(ConstantReference::InList {
                list: &Id::from("GVL"),
                name: &Id::from("C"),
            })
        );
    }

    /// A list's constant is no field by the time a pass asks.
    #[test]
    fn of_when_structured_on_named_record_then_field() {
        let kind = ExprKind::Variable(Variable::structured("v", "C"));
        assert_eq!(
            ConstantReference::of(&kind),
            Some(ConstantReference::Field {
                record: &Id::from("v"),
                name: &Id::from("C"),
            })
        );
    }

    #[test]
    fn from_when_type_parameter_constant_then_same_reference_as_expression() {
        let bare = ConstantRef::bare(Id::from("C"));
        let in_list = ConstantRef {
            list: Some(Id::from("GVL")),
            ..bare.clone()
        };

        let bare = ConstantReference::from(&bare);
        let in_list = ConstantReference::from(&in_list);

        assert_eq!(
            Some(&bare),
            ConstantReference::of(&ExprKind::named_variable("C")).as_ref()
        );
        assert_eq!(bare.to_string(), "C");
        assert_eq!(in_list.to_string(), "GVL.C");
    }

    #[test]
    fn of_when_structured_on_structured_record_then_none() {
        let kind = ExprKind::Variable(Variable::Symbolic(SymbolicVariableKind::Structured(
            StructuredVariable {
                record: Box::new(SymbolicVariableKind::Structured(StructuredVariable {
                    record: Box::new(SymbolicVariableKind::Named(NamedVariable {
                        name: Id::from("Lib"),
                    })),
                    field: Id::from("GVL"),
                })),
                field: Id::from("C"),
            },
        )));
        assert_eq!(ConstantReference::of(&kind), None);
    }

    #[test]
    fn of_when_binary_expression_then_none() {
        let kind = ExprKind::binary(Operator::Add, ExprKind::named_variable("C"), one());
        assert_eq!(ConstantReference::of(&kind), None);
    }

    #[test]
    fn of_when_literal_then_none() {
        let kind = one();
        assert_eq!(ConstantReference::of(&kind), None);
    }
}

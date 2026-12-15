//! The receiver of a method call: the variable reference a call such as
//! `axis.drive.M()` or `ps[i]^.M()` invokes the method on.
use std::fmt;

use dsl_macro_derive::Recurse;

use super::{
    ArrayVariable, DerefVariable, Expr, NamedVariable, SelfRefVariable, StructuredVariable,
    SymbolicVariableKind,
};
use crate::core::{Id, Located, SourceSpan};
use crate::fold::Fold;
use crate::visitor::Visitor;

/// The instance a [`MethodCall`](super::MethodCall) is invoked on: a variable reference that
/// starts at a name or at `THIS^`/`SUPER^` and follows fields, subscripts
/// and dereferences from there, such as `axis.drive` or `ps[i]^`.
///
/// It is a restricted [`SymbolicVariableKind`]: a bit or partial access
/// cannot be a receiver, so it cannot be written here.
/// [`MethodReceiver::to_variable`] gives the variable reference it is.
#[derive(Debug, PartialEq, Clone, Recurse)]
pub struct MethodReceiver {
    /// Where the reference starts.
    pub head: ReceiverHead,
    /// What the reference follows from the head, in source order. Empty for
    /// `instance.M()`, `THIS^.M()` and `SUPER^.M()`.
    pub steps: Vec<ReceiverStep>,
}

/// Where a [`MethodReceiver`] starts.
#[derive(Debug, PartialEq, Clone, Recurse)]
pub enum ReceiverHead {
    /// A variable named by an identifier: `instance` in `instance.M()`.
    Named(Id),
    /// The enclosing instance itself: `THIS^` or `SUPER^`.
    SelfRef(SelfRefVariable),
}

/// One step a [`MethodReceiver`] follows from its head.
#[derive(Debug, PartialEq, Clone, Recurse)]
pub enum ReceiverStep {
    /// A field: `.drive` in `axis.drive.M()`.
    Field(Id),
    /// A subscript list: `[i]` in `motors[i].M()`.
    Subscript(Vec<Expr>),
    /// A dereference: `^` in `p^.M()`.
    #[recurse(ignore)]
    Deref,
}

impl MethodReceiver {
    /// The receiver `name`, a variable named by an identifier.
    pub fn named(name: Id) -> Self {
        Self {
            head: ReceiverHead::Named(name),
            steps: vec![],
        }
    }

    /// The receiver `self_ref`, `THIS^` or `SUPER^`.
    pub fn self_ref(self_ref: SelfRefVariable) -> Self {
        Self {
            head: ReceiverHead::SelfRef(self_ref),
            steps: vec![],
        }
    }

    /// The name of the variable this receiver is, when it is a name alone:
    /// `instance` in `instance.M()`. `None` for a self reference and for a
    /// receiver that follows any step.
    pub fn as_named(&self) -> Option<&Id> {
        match (&self.head, self.steps.as_slice()) {
            (ReceiverHead::Named(name), []) => Some(name),
            _ => None,
        }
    }

    /// The self reference this receiver is, when it is `THIS^` or `SUPER^`
    /// alone. `None` for a name and for a receiver that follows any step.
    pub fn as_self_ref(&self) -> Option<&SelfRefVariable> {
        match (&self.head, self.steps.as_slice()) {
            (ReceiverHead::SelfRef(self_ref), []) => Some(self_ref),
            _ => None,
        }
    }

    /// The variable reference this receiver is: `axis.drive` is the
    /// structured variable `axis.drive`, and `ps[i]^` the dereference of the
    /// element `ps[i]`.
    pub fn to_variable(&self) -> SymbolicVariableKind {
        let head = match &self.head {
            ReceiverHead::Named(name) => {
                SymbolicVariableKind::Named(NamedVariable { name: name.clone() })
            }
            ReceiverHead::SelfRef(self_ref) => SymbolicVariableKind::SelfRef(self_ref.clone()),
        };
        self.steps.iter().fold(head, |variable, step| match step {
            ReceiverStep::Field(field) => SymbolicVariableKind::Structured(StructuredVariable {
                record: Box::new(variable),
                field: field.clone(),
            }),
            ReceiverStep::Subscript(subscripts) => SymbolicVariableKind::Array(ArrayVariable {
                subscripted_variable: Box::new(variable),
                subscripts: subscripts.clone(),
            }),
            ReceiverStep::Deref => SymbolicVariableKind::Deref(DerefVariable {
                variable: Box::new(variable),
            }),
        })
    }
}

/// Written as the variable reference it is.
impl fmt::Display for MethodReceiver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_variable())
    }
}

/// Spans the variable reference it is.
impl Located for MethodReceiver {
    fn span(&self) -> SourceSpan {
        self.to_variable().span()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::textual::{ExprKind, LateBound, SelfRefKind};

    fn id_at(name: &str, start: usize, end: usize) -> Id {
        Id::from(name).with_position(SourceSpan::range(start, end))
    }

    /// `ps[i]^.drive`, a field of what an element of `ps` refers to.
    fn chain() -> MethodReceiver {
        MethodReceiver {
            head: ReceiverHead::Named(id_at("ps", 0, 2)),
            steps: vec![
                ReceiverStep::Subscript(vec![Expr::new(ExprKind::LateBound(LateBound {
                    value: id_at("i", 3, 4),
                }))]),
                ReceiverStep::Deref,
                ReceiverStep::Field(id_at("drive", 7, 12)),
            ],
        }
    }

    fn this() -> SelfRefVariable {
        SelfRefVariable {
            kind: SelfRefKind::This,
            position: SourceSpan::range(0, 5),
        }
    }

    #[test]
    fn as_named_when_name_alone_then_name() {
        let receiver = MethodReceiver::named(Id::from("m"));

        assert_eq!(Some(&Id::from("m")), receiver.as_named());
        assert_eq!(None, receiver.as_self_ref());
    }

    #[test]
    fn as_self_ref_when_this_alone_then_self_ref() {
        let receiver = MethodReceiver::self_ref(this());

        assert_eq!(Some(&this()), receiver.as_self_ref());
        assert_eq!(None, receiver.as_named());
    }

    #[test]
    fn as_named_when_steps_follow_then_none() {
        let receiver = chain();

        assert_eq!(None, receiver.as_named());
        assert_eq!(None, receiver.as_self_ref());
    }

    #[test]
    fn as_self_ref_when_steps_follow_then_none() {
        let receiver = MethodReceiver {
            head: ReceiverHead::SelfRef(this()),
            steps: vec![ReceiverStep::Field(Id::from("axis"))],
        };

        assert_eq!(None, receiver.as_self_ref());
    }

    #[test]
    fn to_variable_when_name_alone_then_named_variable() {
        let variable = MethodReceiver::named(Id::from("m")).to_variable();

        assert_eq!(
            SymbolicVariableKind::Named(NamedVariable {
                name: Id::from("m")
            }),
            variable
        );
    }

    #[test]
    fn to_variable_when_this_alone_then_self_ref_variable() {
        let variable = MethodReceiver::self_ref(this()).to_variable();

        assert_eq!(SymbolicVariableKind::SelfRef(this()), variable);
    }

    #[test]
    fn to_variable_when_steps_then_applies_them_in_order() {
        let variable = chain().to_variable();

        let element = SymbolicVariableKind::Array(ArrayVariable {
            subscripted_variable: Box::new(SymbolicVariableKind::Named(NamedVariable {
                name: id_at("ps", 0, 2),
            })),
            subscripts: vec![Expr::new(ExprKind::LateBound(LateBound {
                value: id_at("i", 3, 4),
            }))],
        });
        let referenced = SymbolicVariableKind::Deref(DerefVariable {
            variable: Box::new(element),
        });
        assert_eq!(
            SymbolicVariableKind::Structured(StructuredVariable {
                record: Box::new(referenced),
                field: id_at("drive", 7, 12),
            }),
            variable
        );
    }

    #[test]
    fn display_when_this_alone_then_keyword_and_caret() {
        assert_eq!("THIS^", MethodReceiver::self_ref(this()).to_string());
    }

    #[test]
    fn display_when_steps_then_written_as_variable() {
        assert_eq!(chain().to_variable().to_string(), chain().to_string());
    }

    #[test]
    fn span_when_name_alone_then_name_span() {
        let receiver = MethodReceiver::named(id_at("m", 4, 5));

        assert_eq!(SourceSpan::range(4, 5), receiver.span());
    }

    #[test]
    fn span_when_steps_then_head_through_last_field() {
        assert_eq!(SourceSpan::range(0, 12), chain().span());
    }
}

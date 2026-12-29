//! The instance a call runs on: the variable reference a function block
//! call such as `f(...)` calls, or a method call such as `axis.drive.M()` or
//! `ps[i]^.M()` invokes the method on.
use std::fmt;

use dsl_macro_derive::Recurse;

use super::{
    ArrayVariable, DerefVariable, Expr, ListVariable, NamedVariable, SelfRefVariable,
    StructuredVariable, SymbolicVariableKind,
};
use crate::core::{Id, Located, SourceSpan};
use crate::fold::Fold;
use crate::visitor::Visitor;

/// The instance a call runs on: the instance an [`FbCall`](super::FbCall)
/// calls, or the receiver a [`MethodCall`](super::MethodCall) is invoked on.
/// It is a variable reference that starts at a name or at `THIS^`/`SUPER^`
/// and follows fields, subscripts and dereferences from there, such as
/// `axis.drive` or `ps[i]^`.
///
/// It is a restricted [`SymbolicVariableKind`]: a bit or partial access
/// cannot be an instance, so it cannot be written here.
/// [`InstancePath::to_variable`] gives the variable reference it is.
#[derive(Debug, PartialEq, Clone, Recurse)]
pub struct InstancePath {
    /// Where the reference starts.
    pub head: PathHead,
    /// What the reference follows from the head, in source order. Empty for
    /// `instance.M()`, `THIS^.M()` and `SUPER^.M()`.
    pub steps: Vec<PathStep>,
}

/// Where a [`InstancePath`] starts.
#[derive(Debug, PartialEq, Clone, Recurse)]
pub enum PathHead {
    /// A variable named by an identifier: `instance` in `instance.M()`.
    Named(Id),
    /// The enclosing instance itself: `THIS^` or `SUPER^`.
    SelfRef(SelfRefVariable),
    /// A variable of a named global variable list, reached through the
    /// list's name: `GVL.queue` in `GVL.queue.M()` (extension).
    InList(Box<ListVariable>),
}

/// One step a [`InstancePath`] follows from its head.
#[derive(Debug, PartialEq, Clone, Recurse)]
pub enum PathStep {
    /// A field: `.drive` in `axis.drive.M()`.
    Field(Id),
    /// A subscript list: `[i]` in `motors[i].M()`.
    Subscript(Vec<Expr>),
    /// A dereference: `^` in `p^.M()`.
    #[recurse(ignore)]
    Deref,
}

impl InstancePath {
    /// The path `name`, a variable named by an identifier.
    pub fn named(name: Id) -> Self {
        Self {
            head: PathHead::Named(name),
            steps: vec![],
        }
    }

    /// The path `self_ref`, `THIS^` or `SUPER^`.
    pub fn self_ref(self_ref: SelfRefVariable) -> Self {
        Self {
            head: PathHead::SelfRef(self_ref),
            steps: vec![],
        }
    }

    /// The name of the variable this path is, when it is a name alone:
    /// `instance` in `instance.M()`. `None` for a self reference and for a
    /// path that follows any step.
    pub fn as_named(&self) -> Option<&Id> {
        match (&self.head, self.steps.as_slice()) {
            (PathHead::Named(name), []) => Some(name),
            _ => None,
        }
    }

    /// The self reference this path is, when it is `THIS^` or `SUPER^`
    /// alone. `None` for a name and for a path that follows any step.
    pub fn as_self_ref(&self) -> Option<&SelfRefVariable> {
        match (&self.head, self.steps.as_slice()) {
            (PathHead::SelfRef(self_ref), []) => Some(self_ref),
            _ => None,
        }
    }

    /// The path `variable` is, when it can be one: `None` for a bit or
    /// partial access anywhere in it.
    pub fn from_variable(variable: SymbolicVariableKind) -> Option<Self> {
        let mut steps = vec![];
        let mut current = variable;
        let head = loop {
            match current {
                SymbolicVariableKind::Named(named) => break PathHead::Named(named.name),
                SymbolicVariableKind::SelfRef(self_ref) => break PathHead::SelfRef(self_ref),
                SymbolicVariableKind::InList(in_list) => break PathHead::InList(in_list),
                SymbolicVariableKind::Structured(structured) => {
                    steps.push(PathStep::Field(structured.field));
                    current = *structured.record;
                }
                SymbolicVariableKind::Array(array) => {
                    steps.push(PathStep::Subscript(array.subscripts));
                    current = *array.subscripted_variable;
                }
                SymbolicVariableKind::Deref(deref) => {
                    steps.push(PathStep::Deref);
                    current = *deref.variable;
                }
                SymbolicVariableKind::BitAccess(_) | SymbolicVariableKind::PartialAccess(_) => {
                    return None
                }
            }
        };
        steps.reverse();
        Some(Self { head, steps })
    }

    /// Whether the path reaches its instance through a dereference, so
    /// that the instance may be of a block that extends the type of the path.
    pub fn is_through_deref(&self) -> bool {
        self.steps
            .iter()
            .any(|step| matches!(step, PathStep::Deref))
    }

    /// Visits the path. A name or self reference alone is visited by its
    /// parts, as an identifier or a self reference. A path that follows
    /// steps is visited as the variable reference it is, so that what checks
    /// a variable reference (its subscripts, fields and declaration) checks
    /// it too.
    pub fn recurse_visit_as_reference<V: Visitor<E> + ?Sized, E>(
        &self,
        v: &mut V,
    ) -> Result<V::Value, E> {
        if self.steps.is_empty() {
            return self.recurse_visit(v);
        }
        v.visit_symbolic_variable_kind(&self.to_variable())
    }

    /// The variable reference this path is: `axis.drive` is the
    /// structured variable `axis.drive`, and `ps[i]^` the dereference of the
    /// element `ps[i]`.
    pub fn to_variable(&self) -> SymbolicVariableKind {
        let head = match &self.head {
            PathHead::Named(name) => {
                SymbolicVariableKind::Named(NamedVariable { name: name.clone() })
            }
            PathHead::SelfRef(self_ref) => SymbolicVariableKind::SelfRef(self_ref.clone()),
            PathHead::InList(in_list) => SymbolicVariableKind::InList(in_list.clone()),
        };
        self.steps.iter().fold(head, |variable, step| match step {
            PathStep::Field(field) => SymbolicVariableKind::Structured(StructuredVariable {
                record: Box::new(variable),
                field: field.clone(),
            }),
            PathStep::Subscript(subscripts) => SymbolicVariableKind::Array(ArrayVariable {
                subscripted_variable: Box::new(variable),
                subscripts: subscripts.clone(),
            }),
            PathStep::Deref => SymbolicVariableKind::Deref(DerefVariable {
                variable: Box::new(variable),
            }),
        })
    }
}

/// Written as the variable reference it is.
impl fmt::Display for InstancePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_variable())
    }
}

/// Spans the variable reference it is.
impl Located for InstancePath {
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
    fn chain() -> InstancePath {
        InstancePath {
            head: PathHead::Named(id_at("ps", 0, 2)),
            steps: vec![
                PathStep::Subscript(vec![Expr::new(ExprKind::LateBound(LateBound {
                    value: id_at("i", 3, 4),
                }))]),
                PathStep::Deref,
                PathStep::Field(id_at("drive", 7, 12)),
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
        let receiver = InstancePath::named(Id::from("m"));

        assert_eq!(Some(&Id::from("m")), receiver.as_named());
        assert_eq!(None, receiver.as_self_ref());
    }

    #[test]
    fn as_self_ref_when_this_alone_then_self_ref() {
        let receiver = InstancePath::self_ref(this());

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
        let receiver = InstancePath {
            head: PathHead::SelfRef(this()),
            steps: vec![PathStep::Field(Id::from("axis"))],
        };

        assert_eq!(None, receiver.as_self_ref());
    }

    #[test]
    fn to_variable_when_name_alone_then_named_variable() {
        let variable = InstancePath::named(Id::from("m")).to_variable();

        assert_eq!(
            SymbolicVariableKind::Named(NamedVariable {
                name: Id::from("m")
            }),
            variable
        );
    }

    #[test]
    fn to_variable_when_this_alone_then_self_ref_variable() {
        let variable = InstancePath::self_ref(this()).to_variable();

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
        assert_eq!("THIS^", InstancePath::self_ref(this()).to_string());
    }

    #[test]
    fn display_when_steps_then_written_as_variable() {
        assert_eq!(chain().to_variable().to_string(), chain().to_string());
    }

    #[test]
    fn span_when_name_alone_then_name_span() {
        let receiver = InstancePath::named(id_at("m", 4, 5));

        assert_eq!(SourceSpan::range(4, 5), receiver.span());
    }

    #[test]
    fn span_when_steps_then_head_through_last_field() {
        assert_eq!(SourceSpan::range(0, 12), chain().span());
    }

    #[test]
    fn from_variable_when_chain_then_inverse_of_to_variable() {
        let variable = chain().to_variable();

        assert_eq!(Some(chain()), InstancePath::from_variable(variable));
    }

    #[test]
    fn from_variable_when_name_then_named_receiver() {
        let variable = SymbolicVariableKind::Named(NamedVariable {
            name: Id::from("m"),
        });

        assert_eq!(
            Some(InstancePath::named(Id::from("m"))),
            InstancePath::from_variable(variable)
        );
    }

    #[test]
    fn from_variable_when_bit_access_inside_then_none() {
        let bit = SymbolicVariableKind::BitAccess(crate::textual::BitAccessVariable {
            variable: Box::new(SymbolicVariableKind::Named(NamedVariable {
                name: Id::from("x"),
            })),
            index: crate::common::Integer::new("3", SourceSpan::default()).unwrap(),
        });
        let variable = SymbolicVariableKind::Structured(StructuredVariable {
            record: Box::new(bit),
            field: Id::from("f"),
        });

        assert_eq!(None, InstancePath::from_variable(variable));
    }

    #[test]
    fn is_through_deref_when_deref_step_then_true() {
        assert!(chain().is_through_deref());
    }

    #[test]
    fn is_through_deref_when_fields_only_then_false() {
        let receiver = InstancePath {
            head: PathHead::Named(Id::from("axis")),
            steps: vec![PathStep::Field(Id::from("drive"))],
        };

        assert!(!receiver.is_through_deref());
    }

    /// Records what a visit of a receiver reaches: each identifier, and each
    /// variable reference visited as one.
    #[derive(Default)]
    struct Reached {
        ids: Vec<String>,
        variables: usize,
    }

    impl Visitor<()> for Reached {
        type Value = ();

        fn visit_id(&mut self, node: &Id) -> Result<(), ()> {
            self.ids.push(node.to_string());
            Ok(())
        }

        fn visit_symbolic_variable_kind(&mut self, node: &SymbolicVariableKind) -> Result<(), ()> {
            self.variables += 1;
            node.recurse_visit(self)
        }
    }

    #[test]
    fn visit_instance_path_when_name_alone_then_visits_identifier() {
        let mut reached = Reached::default();

        reached
            .visit_instance_path(&InstancePath::named(Id::from("m")))
            .unwrap();

        assert_eq!(vec!["m".to_string()], reached.ids);
        assert_eq!(0, reached.variables);
    }

    #[test]
    fn visit_instance_path_when_steps_then_visits_variable_reference() {
        let mut reached = Reached::default();

        reached.visit_instance_path(&chain()).unwrap();

        assert_eq!(
            vec!["ps".to_string(), "i".to_string(), "drive".to_string()],
            reached.ids
        );
        assert!(reached.variables > 0);
    }
}

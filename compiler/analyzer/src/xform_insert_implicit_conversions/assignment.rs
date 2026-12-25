//! Recording the conversion of an assigned value to the type of its target.
//!
//! `l := d` on an `LINT` and a `DINT` stores the `DINT` widened to `LINT`.
//! This module records that conversion on the value, as an
//! [`ExprKind::ImplicitConversion`] to the declared type of the target, as
//! the elementary type it is operated as: its own, or its base type for a
//! subrange. The target of a dereference is the variable the reference
//! refers to. The bounds and step of a `FOR` loop are converted to the type
//! of its control variable the same way, and an array subscript to `DINT`,
//! the type a subscript is compiled at. The conversion of a subscript whose
//! type holds values a `DINT` does not is checked
//! ([`ConversionKind::Checked`]): it traps on such a value rather than
//! wrapping it to the position of another element.
//!
//! It records a conversion where the value has a type of its own, which a
//! number literal does not. A value converts to its context when it is a
//! variable, an operation that computes at its own result type, a literal
//! whose prefix names its type, or a parenthesized one of those, and its
//! operation type differs from the target's: its width, or the signedness of
//! an integer, so a `USINT` stored in a `DINT` is converted although both
//! are operated on in 32 bits. An operation computes at its own type when it
//! is arithmetic, a negation or `NOT`, a bitwise operator
//! ([`CompareOp::is_bitwise`]), or a standard function on one value or of
//! several inputs of one type ([`BuiltinFunction::computes_at_own_type`]);
//! the function form of an arithmetic operator on a pair with a typed
//! overload computes as the typed time or date function the pair resolves to
//! (`ADD(dt, t)` is `ADD_DT_TIME`), at that routine's type. A call to a
//! user-defined function or a method, a standard function whose signature
//! fixes its result type ([`BuiltinFunction::result_has_fixed_type`]), and a
//! dereference, have the type the function returns or the referenced
//! variable has, and convert to their context too. A time or date literal
//! and a bit string literal have the type their prefix names (`T#5s` is a
//! `TIME`, `LDT#2020-01-01-00:00:00` an `LDT`, `DWORD#16#FF` a `DWORD`) and
//! are compiled at it, so they convert as a variable of that type does. Any
//! other value -- a number literal, a call to `TRUNC` -- is compiled at the
//! target's width rather than converted to it, so there is no conversion to
//! record.
//!
//! An output assignment of a call (`f(q => v)`) stores the value the binding
//! pass recorded on it, the output the call leaves, and converts it as an
//! assigned value is converted.
//!
//! A directly represented target is not recorded yet.
//!
//! [`CompareOp::is_bitwise`]: ironplc_dsl::textual::CompareOp::is_bitwise

use ironplc_dsl::common::{ConstantKind, FunctionReturnType, GenericTypeName};
use ironplc_dsl::textual::{
    Assignment, ConversionKind, Expr, ExprKind, For, Function, ParamAssignmentKind,
    PartialAccessSize, SymbolicVariableKind, Variable,
};
use ironplc_dsl::type_id::TypeId;

use super::arithmetic::arithmetic_operator;
use super::ImplicitConversions;
use crate::builtin_function::BuiltinFunction;
use crate::intermediates::conversion_target::concrete;
use crate::intermediates::numeric_operation::{
    numeric_operation_width, operation_type_of, OperationType, OperationWidth,
};
use crate::semantic_type::{ByteSized, SemanticType};
use crate::variable_type;

impl ImplicitConversions<'_> {
    /// Records the conversion of the value of `node` to the type of its
    /// target.
    pub(super) fn record_assignment_value(&self, node: &mut Assignment) {
        // The bind operators are not compiled yet.
        if node.ref_bind || node.set_bind || node.reset_bind {
            return;
        }
        if let Some(target) = self.assigned_at(&node.target, node.deref) {
            self.record_conversion_to(&mut node.value, target);
        }
    }

    /// Records the conversion of the value each output assignment of
    /// `params`, the arguments of a call, stores to the type of its target,
    /// as an assigned value's.
    pub(super) fn record_call_outputs(&self, params: &mut [ParamAssignmentKind]) {
        for param in params {
            let ParamAssignmentKind::Output(output) = param else {
                continue;
            };
            // The binding pass records the value of an output of a call
            // whose arguments bind; the rules reject any other call.
            let Some(value) = &mut output.value else {
                continue;
            };
            if let Some(target) = self.assigned_at(&output.tgt, false) {
                self.record_conversion_to(value, target);
            }
        }
    }

    /// Records the conversion of the bounds and step of `node` to the type
    /// of its control variable.
    pub(super) fn record_for_bounds(&self, node: &mut For) {
        let Some(control) = self.control_at(node) else {
            return;
        };
        self.record_conversion_to(&mut node.from, control);
        self.record_conversion_to(&mut node.to, control);
        if let Some(step) = &mut node.step {
            self.record_conversion_to(step, control);
        }
    }

    /// Records the conversion of `value` to `target`, the type its context
    /// stores it at, where the code generator converts it: `value` converts
    /// to its context and its operation type differs from the target's.
    pub(super) fn record_conversion_to(&self, value: &mut Expr, target: TypeId) {
        let Some(at) = self.stored_type(target) else {
            return;
        };
        let own = concrete(value).and_then(|own| self.stored_type(own));
        if self.converts_to_its_context(value) && own.is_some_and(|own| own != at) {
            self.convert(value, target);
        }
    }

    /// The operation type of a value of type `id` when it is a number, a bit
    /// string or a time or date, the types a value is converted between when
    /// stored, and of a subrange's base type.
    ///
    /// A time or date is converted as a number is: `ld := d` on an `LDATE`
    /// and a `DATE` widens the unsigned seconds of the `DATE`. The code
    /// generator used to read the `DATE` at the target's 64 bits, which
    /// sign-extended a date after 2038.
    fn stored_type(&self, id: TypeId) -> Option<OperationType> {
        let representation = self
            .context
            .types()
            .get_by_id(id)?
            .representation
            .operated_as();
        match representation {
            SemanticType::Int { .. }
            | SemanticType::UInt { .. }
            | SemanticType::Real { .. }
            | SemanticType::Bytes { .. }
            | SemanticType::Time { .. }
            | SemanticType::Date { .. }
            | SemanticType::TimeOfDay { .. }
            | SemanticType::DateAndTime { .. } => operation_type_of(representation),
            // A `BOOL` or an enumeration is one width, a reference is stored as
            // the reference it is, and anything else is not a single value.
            SemanticType::Bool
            | SemanticType::Enumeration { .. }
            | SemanticType::Reference { .. }
            | SemanticType::Subrange { .. }
            | SemanticType::String { .. }
            | SemanticType::Structure { .. }
            | SemanticType::Array { .. }
            | SemanticType::VariableLengthArray { .. }
            | SemanticType::FunctionBlock { .. }
            | SemanticType::Interface { .. } => None,
        }
    }

    /// Records the conversion of each of `subscripts` to `DINT`, the
    /// type a subscript is compiled at. An unsigned subscript is converted to
    /// it whatever its width, and a 64-bit subscript is narrowed to it: no
    /// backend indexes at 64 bits. The conversion of a subscript whose type
    /// holds values a `DINT` does not, such as a `UDINT` or an `LINT`, is
    /// checked (REQ-LOW-analyzer-162), so that a subscript of 4294967297
    /// selects no element rather than the element at 1.
    pub(super) fn record_subscript_conversions(&self, subscripts: &mut [Expr]) {
        let Some(dint) = self.dint() else {
            return;
        };
        for subscript in subscripts {
            self.record_conversion_to(subscript, dint);
            if let ExprKind::ImplicitConversion(conversion) = &mut subscript.kind {
                if !self.holds_only_dint_values(&conversion.value) {
                    conversion.kind = ConversionKind::Checked;
                }
            }
        }
    }

    /// Whether every value of the type of `expr` is a value of a `DINT`. A
    /// subrange holds what its base type does, so that the check does not
    /// depend on a bound no operation enforces.
    fn holds_only_dint_values(&self, expr: &Expr) -> bool {
        let Some(representation) = concrete(expr)
            .and_then(|id| self.context.types().get_by_id(id))
            .map(|attributes| attributes.representation.operated_as())
        else {
            return false;
        };
        match representation {
            SemanticType::Int { size } | SemanticType::Time { size } => size.bits() <= 32,
            SemanticType::UInt { size }
            | SemanticType::Bytes { size }
            | SemanticType::Date { size }
            | SemanticType::TimeOfDay { size }
            | SemanticType::DateAndTime { size } => size.bits() < 32,
            SemanticType::Bool | SemanticType::Enumeration { .. } => true,
            SemanticType::Real { .. }
            | SemanticType::Reference { .. }
            | SemanticType::Subrange { .. }
            | SemanticType::String { .. }
            | SemanticType::Structure { .. }
            | SemanticType::Array { .. }
            | SemanticType::VariableLengthArray { .. }
            | SemanticType::FunctionBlock { .. }
            | SemanticType::Interface { .. } => false,
        }
    }

    /// The elementary type the target `target` is stored as, and its
    /// operation width, when it is numeric.
    pub(super) fn stored_as(&self, target: &Variable) -> Option<(TypeId, OperationWidth)> {
        let Variable::Symbolic(kind) = target else {
            return None;
        };
        let representation = match kind {
            SymbolicVariableKind::BitAccess(_) => SemanticType::Bool,
            SymbolicVariableKind::PartialAccess(partial) => SemanticType::Bytes {
                size: match partial.size {
                    PartialAccessSize::Byte => ByteSized::B8,
                    PartialAccessSize::Word => ByteSized::B16,
                    PartialAccessSize::DWord => ByteSized::B32,
                    PartialAccessSize::LWord => ByteSized::B64,
                },
            },
            SymbolicVariableKind::Structured(structured)
                if matches!(
                    self.type_of(&structured.record),
                    Some(SemanticType::FunctionBlock { .. })
                ) =>
            {
                return None
            }
            SymbolicVariableKind::Named(_)
            | SymbolicVariableKind::Array(_)
            | SymbolicVariableKind::Structured(_)
            | SymbolicVariableKind::Deref(_)
            | SymbolicVariableKind::SelfRef(_)
            | SymbolicVariableKind::InList(_) => self.type_of(kind)?,
        };
        let types = self.context.types();
        let id = types.id_of(&types.elementary_type_name_for(representation.operated_as())?)?;
        Some((id, self.stored_type(id)?.width))
    }

    pub(super) fn type_of(&self, kind: &SymbolicVariableKind) -> Option<SemanticType> {
        variable_type::of(kind, self.context, &self.scope.current()).cloned()
    }

    /// The operation width of the numeric type of `expr`.
    pub(super) fn width_of(&self, expr: &Expr) -> Option<OperationWidth> {
        numeric_operation_width(&self.conversions.operand_name(expr)?)
    }

    /// The operation width of the numeric type `id`.
    pub(super) fn width_of_type(&self, id: TypeId) -> Option<OperationWidth> {
        numeric_operation_width(&self.conversions.name_of(id)?)
    }

    /// Returns `true` when `expr` is computed at its own type and converted
    /// to the type of its context, rather than computed at the context's.
    ///
    /// The match names every kind of expression, so that a kind added to
    /// [`ExprKind`] is decided here rather than falling through unconverted.
    fn converts_to_its_context(&self, expr: &Expr) -> bool {
        match &expr.kind {
            // A variable is read at its own type, and an arithmetic
            // operation, a negation or `NOT` computes at its own.
            ExprKind::Variable(_) | ExprKind::BinaryOp(_) | ExprKind::UnaryOp(_) => true,
            // A recorded conversion compiles to the type it records, then to
            // its context's, and a call's output is read at its declared type.
            ExprKind::ImplicitConversion(_) | ExprKind::CallOutput(_) => true,
            ExprKind::Expression(inner) => self.converts_to_its_context(inner),
            // A user-defined function returns its declared type, and so does a
            // standard function whose signature fixes its result type (a type
            // conversion, a typed time function). The function form of an
            // arithmetic operator, on a numeric pair or on a pair with a typed
            // overload (`ADD(dt, t)` computes as `ADD_DT_TIME`), an operation
            // on one value and a function of several inputs of one type
            // compute at their own type, and any other standard function at
            // its context's.
            ExprKind::Function(func) => match self.builtin_function_of(func) {
                None => true,
                Some(builtin) => {
                    self.is_numeric_pair(func, expr)
                        || self.is_typed_pair(func)
                        || builtin.computes_at_own_type()
                        || builtin.result_has_fixed_type()
                        || self.declares_result_type(func)
                }
            },
            // A method returns its declared type, and a dereference reads the
            // referenced variable at its own.
            ExprKind::MethodCall(_) | ExprKind::Deref(_) => true,
            // A bitwise operator computes at its own type, as an arithmetic
            // operation does; a comparison is a `BOOL`.
            ExprKind::Compare(compare) => compare.op.is_bitwise(),
            ExprKind::Const(constant) => match constant {
                // A time or date literal and a bit string literal have the
                // type their prefix names, and compile at it:
                // `DT#2020-01-01-00:00:00` is a `DATE_AND_TIME` and
                // `DWORD#16#FF` a `DWORD` wherever they are stored.
                ConstantKind::Duration(_)
                | ConstantKind::TimeOfDay(_)
                | ConstantKind::Date(_)
                | ConstantKind::DateAndTime(_)
                | ConstantKind::BitStringLiteral(_) => true,
                // A number literal compiles at the type the literal pass
                // gives it; a `BOOL` or a string is not a number.
                ConstantKind::IntegerLiteral(_)
                | ConstantKind::RealLiteral(_)
                | ConstantKind::Boolean(_)
                | ConstantKind::CharacterString(_) => false,
            },
            // A late-bound name is read at its context's type, and an input
            // a call omits is the value of the type the call passes it as.
            ExprKind::LateBound(_) | ExprKind::OmittedInput(_) => false,
            // Not a number: an enumeration's ordinal, a reference, or the
            // name of a type.
            ExprKind::EnumeratedValue(_)
            | ExprKind::Ref(_)
            | ExprKind::Null(_)
            | ExprKind::This(_)
            | ExprKind::TypeName(_) => false,
        }
    }

    /// The operation the standard function `func` calls, or `None` for a
    /// user-defined function.
    pub(super) fn builtin_function_of(&self, func: &Function) -> Option<BuiltinFunction> {
        self.context
            .functions()
            .get(&func.name)?
            .builtin_function
            .clone()
    }

    /// Returns `true` when the signature of `func`, a standard function,
    /// declares an elementary result type rather than a generic category:
    /// an entry of a library definition or a base set, which declares the
    /// vendor's types. Its result is converted to its context's type, as an
    /// assignment of a value of that type would be (REQ-BSD-codegen-001):
    /// `TRUNC` declared to return `DINT`, stored at an `LINT`, truncates to
    /// a `DINT` that is widened.
    pub(super) fn declares_result_type(&self, func: &Function) -> bool {
        let Some(signature) = self.context.functions().get(&func.name) else {
            return false;
        };
        match &signature.return_type {
            Some(FunctionReturnType::Named(name)) => GenericTypeName::try_from(&name.id).is_err(),
            Some(FunctionReturnType::String(_) | FunctionReturnType::WString(_)) => true,
            _ => false,
        }
    }

    /// Returns `true` when `func`, the call `expr`, is the function form of
    /// an arithmetic operator on two inputs at the width of its result: the
    /// shape the arithmetic pass records a numeric operation in.
    pub(super) fn is_numeric_pair(&self, func: &Function, expr: &Expr) -> bool {
        if arithmetic_operator(func).is_none() {
            return false;
        }
        let Some(natural) = self.width_of(expr) else {
            return false;
        };
        let at_natural = |input: &ParamAssignmentKind| {
            input
                .input_expr()
                .is_some_and(|input| self.width_of(input) == Some(natural))
        };
        matches!(func.param_assignment.as_slice(), [left, right] if at_natural(left) && at_natural(right))
    }
}

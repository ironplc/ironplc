//! The type of an input a call of a standard function omits.
//!
//! The binding pass lists every input a formal call of a standard function
//! omits in the call, as an [`ExprKind::OmittedInput`]
//! (`specs/design/call-binding.md`). Such an input takes the default of the
//! type it has in the call (IEC 61131-3:2003 2.5.1.1, table 19 a)), so the
//! resolver gives it that type, before it types the call:
//!
//! 1. an input of a named type has that type: `SEL`'s `G` is a `BOOL`;
//! 2. an input of a generic category has the type the inputs the call
//!    supplies with it have, the type every one of them widens to: the
//!    inputs of a function of several inputs of one type, the inputs of the
//!    function form of an operator, and otherwise the inputs of the same
//!    category, so `LIMIT(IN := i, MX := 5)` on an `INT` gives `MN` the type
//!    `INT`, and `FIND(IN1 := s)` gives `IN2` the type of `s`;
//! 3. with no such input supplied, an input the call's own type is not
//!    computed from, of a numeric category, is an untyped literal of the
//!    category, which takes the type its context gives it as a `0` written
//!    there does: `MUX`'s selector `K`, the `N` of `SHL`, the `L` of `LEFT`;
//! 4. any other input has no type: no input the call supplies says which
//!    type its default is of, as in `MAX()` or `SEL(G := TRUE)`, and
//!    `rule_function_call_declared` reports the call (P4018).

use ironplc_dsl::common::GenericTypeName;
use ironplc_dsl::textual::{Expr, ExprType, Function};

use super::ExprTypeResolver;
use crate::builtin_function::{BuiltinFunction, InputsOfOneType, OneTypeResult};
use crate::function_environment::FunctionSignature;
use crate::intermediates::numeric_operation::literal_default_type;
use crate::semantic_type::ParameterType;

impl ExprTypeResolver<'_> {
    /// Gives each input the call `f` of a standard function omits the type
    /// it has in the call, from the inputs the call supplies.
    pub(super) fn type_omitted_inputs(&self, f: &mut Function) {
        if !f.inputs().any(Expr::is_omitted_input) {
            return;
        }
        let Some(signature) = self.function_environment.get(&f.name) else {
            return;
        };
        let Some(builtin) = &signature.builtin_function else {
            return;
        };
        // The binding pass wrote the call in normal form, one input for each
        // parameter in order, so an input's position is its parameter's.
        let parameters: Vec<ParameterType> = signature
            .parameters_of(&f.param_assignment)
            .map(|(_, parameter)| {
                parameter.map_or(ParameterType::Generic(GenericTypeName::Any), |parameter| {
                    parameter.param_type
                })
            })
            .collect();
        let shape = Shape::of(builtin, signature);
        let inputs: Vec<&Expr> = f.inputs().collect();
        let types: Vec<Option<ExprType>> = inputs
            .iter()
            .enumerate()
            .map(|(at, input)| {
                if !input.is_omitted_input() {
                    return input.expr_type.clone();
                }
                self.omitted_input_type(&shape, &parameters, &inputs, at)
            })
            .collect();
        for (input, expr_type) in f.inputs_mut().zip(types) {
            if input.is_omitted_input() {
                input.expr_type = expr_type;
            }
        }
    }

    /// The type of the omitted input at `at` of the call whose `inputs` are
    /// passed to parameters of the types `parameters`.
    fn omitted_input_type(
        &self,
        shape: &Shape,
        parameters: &[ParameterType],
        inputs: &[&Expr],
        at: usize,
    ) -> Option<ExprType> {
        let generic = match &parameters[at] {
            ParameterType::Type(id) => return Some(ExprType::Concrete(*id)),
            ParameterType::Unresolved(_) => return None,
            ParameterType::Generic(generic) => generic,
        };
        let supplied: Vec<&Expr> = inputs
            .iter()
            .enumerate()
            .filter(|(other, input)| {
                !input.is_omitted_input() && shape.tied(parameters, at, *other)
            })
            .map(|(_, input)| *input)
            .collect();
        if !supplied.is_empty() {
            let common = InputsOfOneType {
                first: 0,
                result: OneTypeResult::Common,
            };
            return self.inputs_of_one_type_result(&supplied, common);
        }
        if shape.settles_call(parameters, at) || literal_default_type(generic).is_none() {
            return None;
        }
        Some(ExprType::Literal(generic.clone()))
    }
}

/// Which inputs of a call of a standard function have one type between
/// them, and which ones the call's own type is computed from.
enum Shape {
    /// Every input: the function form of an operator, which operates on its
    /// inputs at one type, and `INT_TO_BCD`, whose result is as wide as its
    /// one input.
    All,
    /// The inputs from this position on: those of a function of several
    /// inputs of one type ([`BuiltinFunction::inputs_of_one_type`]).
    From(usize),
    /// The inputs of one generic category; those of the category the
    /// function returns, if any, give the call its type.
    Category(Option<GenericTypeName>),
}

impl Shape {
    fn of(builtin: &BuiltinFunction, signature: &FunctionSignature) -> Self {
        if matches!(
            builtin,
            BuiltinFunction::Operator(_) | BuiltinFunction::IntToBcd
        ) {
            return Shape::All;
        }
        if let Some(shape) = builtin.inputs_of_one_type() {
            return Shape::From(shape.first);
        }
        let result = signature
            .return_type
            .as_ref()
            .and_then(|return_type| GenericTypeName::try_from(&return_type.to_type_name().id).ok());
        Shape::Category(result)
    }

    /// Whether the inputs at `at` and `other` have one type in the call.
    fn tied(&self, parameters: &[ParameterType], at: usize, other: usize) -> bool {
        match self {
            Shape::All => true,
            Shape::From(first) => at >= *first && other >= *first,
            Shape::Category(_) => parameters[at] == parameters[other],
        }
    }

    /// Whether the call's own type is computed from the input at `at`.
    fn settles_call(&self, parameters: &[ParameterType], at: usize) -> bool {
        match self {
            Shape::All => true,
            Shape::From(first) => at >= *first,
            Shape::Category(result) => {
                matches!((&parameters[at], result), (ParameterType::Generic(own), Some(result)) if own == result)
            }
        }
    }
}

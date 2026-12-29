//! Function environment for tracking function signatures.
//!
//! This module provides the FunctionEnvironment struct which maintains a registry
//! of function signatures (both standard library functions and user-defined functions).
//! Unlike TypeEnvironment which tracks types, this tracks callable functions and
//! their signatures.
//!
//! Function signatures store type names (not resolved types) to allow building
//! complete signatures even when type resolution fails. Types can be resolved
//! on-demand via `TypeEnvironment` when needed for validation.

use std::collections::HashMap;

use ironplc_dsl::common::{FunctionReturnType, TypeName};
use ironplc_dsl::core::{Id, SourceSpan};
use ironplc_dsl::diagnostic::Diagnostic;
use ironplc_dsl::textual::{Expr, ParamAssignmentKind};
use ironplc_problems::Problem;

use crate::builtin_function::BuiltinFunction;
use crate::intermediates::stdlib_function::get_all_stdlib_functions;
use crate::semantic_type::SemanticFunctionParameter;
use crate::symbol_environment::duplicate_declaration;

/// Represents a function signature in the function environment.
///
/// Stores type names (not resolved types) to allow building complete signatures
/// even when type resolution fails. Use `resolve_return_type()` and
/// `resolve_param_type()` to get the actual types via TypeEnvironment.
#[derive(Debug, Clone)]
pub struct FunctionSignature {
    /// Name of the function
    pub name: Id,
    /// Return type of the function (None for procedures)
    pub return_type: Option<FunctionReturnType>,
    /// List of function parameters
    pub parameters: Vec<SemanticFunctionParameter>,
    /// Source location (builtin for stdlib functions)
    pub span: SourceSpan,
    /// Whether this function accepts additional positional arguments beyond
    /// the declared parameters (e.g., MUX which takes a variable number of inputs).
    pub is_extensible: bool,
    /// Maximum number of input arguments for extensible functions.
    /// Only meaningful when `is_extensible` is true. None means no upper limit.
    pub max_inputs: Option<usize>,
    /// The operation a standard function stands for, which code generation
    /// compiles a call to it as. `None` for a user-defined function, and for
    /// an entry of a library definition or a base set that names no
    /// operation ([`Self::is_declared_only`]).
    pub builtin_function: Option<BuiltinFunction>,
    /// For an entry whose vendor lists its inputs in another order than its
    /// operation's, the index in `parameters` of each input in the vendor's
    /// order: the order a positional call supplies them in. `parameters`
    /// are in the operation's order, which normal form and every later stage
    /// read them in (REQ-BSD-analyzer-010). `None` when the two orders are
    /// one.
    pub positional_order: Option<Vec<usize>>,
}

impl FunctionSignature {
    /// Creates a new function signature.
    pub fn new(
        name: Id,
        return_type: Option<FunctionReturnType>,
        parameters: Vec<SemanticFunctionParameter>,
        span: SourceSpan,
    ) -> Self {
        Self {
            name,
            return_type,
            parameters,
            span,
            is_extensible: false,
            max_inputs: None,
            builtin_function: None,
            positional_order: None,
        }
    }

    /// Creates a stdlib function signature with a builtin span, standing for
    /// the operation `builtin_function`.
    pub fn stdlib(
        name: &str,
        builtin_function: BuiltinFunction,
        return_type: TypeName,
        parameters: Vec<SemanticFunctionParameter>,
    ) -> Self {
        Self {
            name: Id::from(name),
            return_type: Some(FunctionReturnType::Named(return_type)),
            parameters,
            span: SourceSpan::builtin(),
            is_extensible: false,
            max_inputs: None,
            builtin_function: Some(builtin_function),
            positional_order: None,
        }
    }

    /// Creates an extensible stdlib function signature with a builtin span.
    ///
    /// Extensible functions accept additional positional arguments beyond the
    /// declared parameters. The declared parameters define the minimum required
    /// arguments (e.g., MUX requires at least K + 2 IN values).
    /// `max_inputs` bounds the total number of input arguments; `None` leaves
    /// it unbounded.
    pub fn stdlib_extensible(
        name: &str,
        builtin_function: BuiltinFunction,
        return_type: TypeName,
        parameters: Vec<SemanticFunctionParameter>,
        max_inputs: Option<usize>,
    ) -> Self {
        Self {
            name: Id::from(name),
            return_type: Some(FunctionReturnType::Named(return_type)),
            parameters,
            span: SourceSpan::builtin(),
            is_extensible: true,
            max_inputs,
            builtin_function: Some(builtin_function),
            positional_order: None,
        }
    }

    /// Returns true if this is a standard library function.
    pub fn is_stdlib(&self) -> bool {
        self.span.is_builtin()
    }

    /// Returns true for an entry of a library definition or a base set that
    /// names no operation: IronPLC declares it, so a call of it is told why
    /// it does not compile, but cannot run it (REQ-BSD-analyzer-011).
    pub fn is_declared_only(&self) -> bool {
        self.is_stdlib() && self.builtin_function.is_none()
    }

    /// Returns the number of declared parameters a call passes an argument
    /// to: `VAR_INPUT` and `VAR_IN_OUT`.
    pub fn input_parameter_count(&self) -> usize {
        self.parameters
            .iter()
            .filter(|p| p.is_input_compatible())
            .count()
    }

    /// Pairs each input argument of a call with the parameter it is passed
    /// to, in argument order, leaving out an argument that is passed to no
    /// parameter (see [`Self::parameters_of`]).
    pub fn inputs_of<'a>(
        &'a self,
        params: &'a [ParamAssignmentKind],
    ) -> impl Iterator<Item = (SemanticFunctionParameter, &'a Expr)> + 'a {
        self.parameters_of(params)
            .filter_map(|(param, parameter)| Some((parameter?, param.input_expr()?)))
    }

    /// Pairs each input argument of a call with the parameter it is passed
    /// to, if any, in argument order.
    ///
    /// The binding pass writes a call whose arguments bind in normal form, so
    /// each input names its parameter, and an extensible function's further
    /// inputs name theirs by counting on (see [`Self::input_parameters`]). A
    /// positional input is left only in a call that does not bind, which is
    /// reported; it is paired with the parameter at its position. One past
    /// the parameter list, or a name that is no parameter, is paired with
    /// nothing. An output assignment passes nothing in and is left out.
    pub fn parameters_of<'a>(
        &'a self,
        params: &'a [ParamAssignmentKind],
    ) -> impl Iterator<Item = (&'a ParamAssignmentKind, Option<SemanticFunctionParameter>)> + 'a
    {
        let count = params
            .iter()
            .filter(|param| param.input_expr().is_some())
            .count()
            .max(self.input_parameter_count());
        let mut parameters: Vec<SemanticFunctionParameter> =
            self.input_parameters().take(count).collect();
        // A positional input binds in the vendor's order, where an entry
        // lists its inputs in another order than its operation's.
        if let Some(order) = &self.positional_order {
            parameters = order
                .iter()
                .filter_map(|index| parameters.get(*index).cloned())
                .collect();
        }
        let mut position = 0;
        params.iter().filter_map(move |param| match param {
            ParamAssignmentKind::PositionalInput(_) => {
                let parameter = parameters.get(position).cloned();
                position += 1;
                Some((param, parameter))
            }
            ParamAssignmentKind::NamedInput(input) => {
                let parameter = parameters
                    .iter()
                    .find(|parameter| parameter.name == input.name)
                    .cloned();
                Some((param, parameter))
            }
            ParamAssignmentKind::Output(_) => None,
        })
    }

    /// Returns the input parameters in argument order, continuing past the
    /// declared ones for an extensible signature.
    ///
    /// An input parameter is one a call passes an argument to: a `VAR_INPUT`
    /// or a `VAR_IN_OUT`, in declaration order, the parameters a positional
    /// argument binds to in that order.
    ///
    /// IEC 61131-3 names the inputs of an extensible function `IN1`, `IN2`,
    /// ..., `INn`, so the parameters beyond the declared list are the last
    /// declared input with its number counted on: `IN1`, `IN2` continue as
    /// `IN3`, `IN4`, ...; `MUX`'s `K`, `IN0`, `IN1` continue as `IN2`, .... Each
    /// has that parameter's type. The extension stops at `max_inputs`, or
    /// never when there is none, so a caller with no argument list to zip
    /// against must bound what it takes.
    pub fn input_parameters(&self) -> impl Iterator<Item = SemanticFunctionParameter> + '_ {
        let declared = self.parameters.iter().filter(|p| p.is_input_compatible());
        let extension = self
            .is_extensible
            .then(|| declared.clone().next_back())
            .flatten()
            .map(|last| {
                let name = last.name.original();
                let digits_at = name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
                let (prefix, digits) = name.split_at(digits_at);
                let number: usize = digits.parse().unwrap_or(0);
                let room = self.max_inputs.map_or(usize::MAX, |max| {
                    max.saturating_sub(declared.clone().count())
                });
                (1..)
                    .take(room)
                    .map(move |offset| SemanticFunctionParameter {
                        name: Id::from(&format!("{prefix}{}", number + offset)),
                        ..last.clone()
                    })
            });
        declared.cloned().chain(extension.into_iter().flatten())
    }
}

/// The function environment tracks all function signatures.
#[derive(Debug)]
pub struct FunctionEnvironment {
    /// Map from lowercase function name to signature
    table: HashMap<String, FunctionSignature>,
    /// Map from the lowercase name of a base set's overload to the functions
    /// it stands for (ADR-0094). Each overload also has a signature in
    /// `table`, so that its name is declared.
    overloads: HashMap<String, Vec<Id>>,
}

impl FunctionEnvironment {
    /// Creates a new empty function environment.
    pub fn new() -> Self {
        Self {
            table: HashMap::new(),
            overloads: HashMap::new(),
        }
    }

    /// Declares the overload `signature` names, which stands for the
    /// functions `implementations`: `signature` declares the name, and a call
    /// of it is a call of the implementation its argument's type selects
    /// (ADR-0094).
    ///
    /// Returns an error if a function already exists with the same name.
    pub fn insert_overload(
        &mut self,
        signature: FunctionSignature,
        implementations: Vec<Id>,
    ) -> Result<(), Diagnostic> {
        let key = signature.name.lower_case().to_string();
        self.insert(signature)?;
        self.overloads.insert(key, implementations);
        Ok(())
    }

    /// The functions the overload `name` stands for, or `None` when `name`
    /// is no overload. Uses case-insensitive lookup.
    pub fn overload(&self, name: &Id) -> Option<&[Id]> {
        self.overloads
            .get(&name.lower_case().to_string())
            .map(Vec::as_slice)
    }

    /// Returns an iterator over every overload's signature and the functions
    /// it stands for.
    pub fn overloads(&self) -> impl Iterator<Item = (&FunctionSignature, &[Id])> {
        self.overloads.iter().filter_map(|(key, implementations)| {
            Some((self.table.get(key)?, implementations.as_slice()))
        })
    }

    /// Inserts a function signature into the environment.
    ///
    /// Uses case-insensitive lookup (stores lowercase key).
    ///
    /// Returns an error if a function already exists with the same name.
    pub fn insert(&mut self, signature: FunctionSignature) -> Result<(), Diagnostic> {
        let key = signature.name.lower_case().to_string();

        if let Some(existing) = self.table.get(&key) {
            return Err(duplicate_declaration(
                Problem::FunctionDeclNameDuplicated,
                &signature.name,
                existing.span.clone(),
            ));
        }
        self.table.insert(key, signature);
        Ok(())
    }

    /// Replaces the signature of the function `signature` names with
    /// `signature`, returning the one it replaces, or inserts it where there
    /// is none. The analyzer narrows a standard function to the signature
    /// the selected dialect declares this way, before any program is
    /// analyzed.
    ///
    /// Uses case-insensitive lookup (stores lowercase key).
    pub fn replace(&mut self, signature: FunctionSignature) -> Option<FunctionSignature> {
        let key = signature.name.lower_case().to_string();
        self.table.insert(key, signature)
    }

    /// Gets a function signature by name.
    ///
    /// Uses case-insensitive lookup.
    pub fn get(&self, name: &Id) -> Option<&FunctionSignature> {
        self.table.get(&name.lower_case().to_string())
    }

    /// Returns true if the function exists in the environment.
    pub fn contains(&self, name: &Id) -> bool {
        self.table.contains_key(&name.lower_case().to_string())
    }

    /// Returns an iterator over all function signatures.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &FunctionSignature)> {
        self.table.iter()
    }

    /// Returns an iterator over user-defined (non-stdlib) function signatures.
    pub fn iter_user_defined(&self) -> impl Iterator<Item = (&String, &FunctionSignature)> {
        self.table.iter().filter(|(_, sig)| !sig.is_stdlib())
    }
}

impl Default for FunctionEnvironment {
    fn default() -> Self {
        Self::new()
    }
}

/// Builder for constructing a FunctionEnvironment.
pub struct FunctionEnvironmentBuilder {
    has_stdlib_functions: bool,
}

impl FunctionEnvironmentBuilder {
    /// Creates a new builder.
    pub fn new() -> Self {
        Self {
            has_stdlib_functions: false,
        }
    }

    /// Adds standard library functions to the environment.
    ///
    /// This will include type conversion functions like INT_TO_REAL,
    /// REAL_TO_INT, etc. when implemented.
    pub fn with_stdlib_functions(mut self) -> Self {
        self.has_stdlib_functions = true;
        self
    }

    /// Builds the function environment.
    pub fn build(self) -> FunctionEnvironment {
        let mut env = FunctionEnvironment::new();

        if self.has_stdlib_functions {
            for sig in get_all_stdlib_functions() {
                // Stdlib functions should never have duplicates, so unwrap is safe here
                env.insert(sig)
                    .expect("Stdlib function names should be unique");
            }
        }

        env
    }
}

impl Default for FunctionEnvironmentBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intermediates::operator_function_form::FormOf;
    use crate::intermediates::stdlib_function::stdlib_parameter_type;
    use crate::semantic_type::ParameterType;
    use ironplc_dsl::common::ElementaryTypeName;
    use ironplc_dsl::common::GenericTypeName;
    use ironplc_dsl::textual::Operator;

    fn create_test_signature(name: &str, return_type_name: &str) -> FunctionSignature {
        FunctionSignature::stdlib(
            name,
            BuiltinFunction::Move,
            TypeName::from(return_type_name),
            vec![],
        )
    }

    fn int_to_real() -> BuiltinFunction {
        BuiltinFunction::Conversion {
            source: ElementaryTypeName::INT,
            target: ElementaryTypeName::REAL,
        }
    }

    #[test]
    fn function_environment_new_when_created_then_empty() {
        let env = FunctionEnvironment::new();
        assert!(env.iter().next().is_none());
        assert_eq!(env.iter().count(), 0);
    }

    #[test]
    fn function_environment_insert_when_function_added_then_can_retrieve() {
        let mut env = FunctionEnvironment::new();
        let sig = create_test_signature("INT_TO_REAL", "REAL");

        assert!(env.insert(sig).is_ok());

        assert!(env.iter().next().is_some());
        assert_eq!(env.iter().count(), 1);
        assert!(env.contains(&Id::from("INT_TO_REAL")));
    }

    #[test]
    fn function_environment_insert_when_duplicate_then_error() {
        let mut env = FunctionEnvironment::new();
        let sig1 = create_test_signature("INT_TO_REAL", "REAL");
        let sig2 = create_test_signature("INT_TO_REAL", "REAL");

        assert!(env.insert(sig1).is_ok());
        assert!(env.insert(sig2).is_err());

        // Should still only have one entry
        assert_eq!(env.iter().count(), 1);
    }

    #[test]
    fn function_environment_replace_when_exists_then_returns_replaced_signature() {
        let mut env = FunctionEnvironment::new();
        env.insert(create_test_signature("INT_TO_REAL", "REAL"))
            .unwrap();

        let replaced = env.replace(create_test_signature("int_to_real", "LREAL"));

        assert_eq!(
            replaced.and_then(|sig| sig.return_type),
            create_test_signature("INT_TO_REAL", "REAL").return_type
        );
        assert_eq!(env.iter().count(), 1);
        assert_eq!(
            env.get(&Id::from("INT_TO_REAL")).unwrap().return_type,
            create_test_signature("INT_TO_REAL", "LREAL").return_type
        );
    }

    #[test]
    fn function_environment_get_when_case_insensitive_then_finds_function() {
        let mut env = FunctionEnvironment::new();
        let sig = create_test_signature("INT_TO_REAL", "REAL");

        env.insert(sig).unwrap();

        // Should find with different cases
        assert!(env.get(&Id::from("INT_TO_REAL")).is_some());
        assert!(env.get(&Id::from("int_to_real")).is_some());
        assert!(env.get(&Id::from("Int_To_Real")).is_some());
    }

    #[test]
    fn function_environment_get_when_not_found_then_returns_none() {
        let env = FunctionEnvironment::new();
        assert!(env.get(&Id::from("NONEXISTENT")).is_none());
    }

    #[test]
    fn function_signature_is_stdlib_when_builtin_span_then_true() {
        let sig =
            FunctionSignature::stdlib("INT_TO_REAL", int_to_real(), TypeName::from("REAL"), vec![]);
        assert!(sig.is_stdlib());
    }

    #[test]
    fn function_signature_stdlib_when_created_then_names_its_builtin_function() {
        let sig =
            FunctionSignature::stdlib("INT_TO_REAL", int_to_real(), TypeName::from("REAL"), vec![]);
        assert_eq!(sig.builtin_function, Some(int_to_real()));
    }

    #[test]
    fn function_signature_new_when_user_defined_then_no_builtin_function() {
        let sig = FunctionSignature::new(
            Id::from("MY_FUNC"),
            Some(FunctionReturnType::Named(TypeName::from("BOOL"))),
            vec![],
            SourceSpan::default(),
        );
        assert_eq!(sig.builtin_function, None);
    }

    #[test]
    fn function_signature_is_stdlib_when_user_defined_then_false() {
        let sig = FunctionSignature::new(
            Id::from("MY_FUNC"),
            Some(FunctionReturnType::Named(TypeName::from("BOOL"))),
            vec![],
            SourceSpan::default(),
        );
        assert!(!sig.is_stdlib());
    }

    #[test]
    fn function_signature_input_parameter_count_when_mixed_params_then_counts_inputs() {
        let params = vec![
            SemanticFunctionParameter {
                name: Id::from("IN1"),
                param_type: stdlib_parameter_type("INT"),
                is_input: true,
                is_output: false,
                is_inout: false,
                is_reference: false,
                is_read_only: false,
            },
            SemanticFunctionParameter {
                name: Id::from("IN2"),
                param_type: stdlib_parameter_type("INT"),
                is_input: true,
                is_output: false,
                is_inout: false,
                is_reference: false,
                is_read_only: false,
            },
            SemanticFunctionParameter {
                name: Id::from("OUT1"),
                param_type: stdlib_parameter_type("INT"),
                is_input: false,
                is_output: true,
                is_inout: false,
                is_reference: false,
                is_read_only: false,
            },
        ];

        let sig = FunctionSignature::new(
            Id::from("MY_FUNC"),
            Some(FunctionReturnType::Named(TypeName::from("BOOL"))),
            params,
            SourceSpan::default(),
        );

        assert_eq!(sig.input_parameter_count(), 2);
    }

    fn input(name: &str, type_name: &str) -> SemanticFunctionParameter {
        SemanticFunctionParameter {
            name: Id::from(name),
            param_type: stdlib_parameter_type(type_name),
            is_input: true,
            is_output: false,
            is_inout: false,
            is_reference: false,
            is_read_only: false,
        }
    }

    fn in_out(name: &str, type_name: &str) -> SemanticFunctionParameter {
        SemanticFunctionParameter {
            is_input: false,
            is_inout: true,
            ..input(name, type_name)
        }
    }

    fn user_function(params: Vec<SemanticFunctionParameter>) -> FunctionSignature {
        FunctionSignature::new(
            Id::from("MY_FUNC"),
            Some(FunctionReturnType::Named(TypeName::from("BOOL"))),
            params,
            SourceSpan::default(),
        )
    }

    #[test]
    fn function_signature_input_parameter_count_when_in_out_then_counts_in_out() {
        let sig = user_function(vec![input("N", "DINT"), in_out("DATA", "DINT")]);
        assert_eq!(sig.input_parameter_count(), 2);
    }

    #[test]
    fn function_signature_input_parameters_when_in_out_first_then_declaration_order() {
        let sig = user_function(vec![in_out("ACC", "INT"), input("FACTOR", "STRING")]);
        assert_eq!(names(sig.input_parameters()), vec!["ACC", "FACTOR"]);
    }

    fn names(params: impl Iterator<Item = SemanticFunctionParameter>) -> Vec<String> {
        params.map(|p| p.name.original().clone()).collect()
    }

    #[test]
    fn function_signature_input_parameters_when_not_extensible_then_declared_inputs_only() {
        let sig = FunctionSignature::stdlib(
            "SUB",
            BuiltinFunction::Operator(FormOf::Arithmetic(Operator::Sub)),
            TypeName::from("ANY_NUM"),
            vec![input("IN1", "ANY_NUM"), input("IN2", "ANY_NUM")],
        );
        assert_eq!(names(sig.input_parameters()), vec!["IN1", "IN2"]);
    }

    #[test]
    fn function_signature_input_parameters_when_unbounded_then_numbering_continues() {
        let sig = FunctionSignature::stdlib_extensible(
            "ADD",
            BuiltinFunction::Operator(FormOf::Arithmetic(Operator::Add)),
            TypeName::from("ANY_NUM"),
            vec![input("IN1", "ANY_NUM"), input("IN2", "ANY_NUM")],
            None,
        );
        let params: Vec<_> = sig.input_parameters().take(5).collect();
        assert_eq!(
            names(params.iter().cloned()),
            vec!["IN1", "IN2", "IN3", "IN4", "IN5"]
        );
        assert!(params.iter().all(|p| p.param_type
            == ParameterType::Generic(GenericTypeName::AnyNum)
            && p.is_input));
    }

    #[test]
    fn function_signature_input_parameters_when_bounded_then_stops_at_max_inputs() {
        let sig = FunctionSignature::stdlib_extensible(
            "MUX",
            BuiltinFunction::Mux,
            TypeName::from("ANY_NUM"),
            vec![
                input("K", "ANY_INT"),
                input("IN0", "ANY_NUM"),
                input("IN1", "ANY_NUM"),
            ],
            Some(5),
        );
        assert_eq!(
            names(sig.input_parameters()),
            vec!["K", "IN0", "IN1", "IN2", "IN3"]
        );
    }

    #[test]
    fn function_signature_input_parameters_when_extensible_without_inputs_then_empty() {
        let sig = FunctionSignature::stdlib_extensible(
            "F",
            BuiltinFunction::Move,
            TypeName::from("INT"),
            vec![],
            None,
        );
        assert_eq!(sig.input_parameters().count(), 0);
    }

    #[test]
    fn function_environment_builder_when_default_then_empty() {
        let env = FunctionEnvironmentBuilder::new().build();
        assert!(env.iter().next().is_none());
    }

    #[test]
    fn function_environment_builder_when_with_stdlib_functions_then_builds() {
        let env = FunctionEnvironmentBuilder::new()
            .with_stdlib_functions()
            .build();
        // Exact count is tested in stdlib_function::tests; here just verify integration.
        assert!(env.iter().next().is_some());
        // Should be able to find conversion functions
        assert!(env.contains(&Id::from("INT_TO_REAL")));
        assert!(env.contains(&Id::from("REAL_TO_INT")));
        assert!(env.contains(&Id::from("DINT_TO_LINT")));
    }

    #[test]
    fn function_environment_iter_when_functions_added_then_iterates_all() {
        let mut env = FunctionEnvironment::new();
        env.insert(create_test_signature("FUNC1", "BOOL")).unwrap();
        env.insert(create_test_signature("FUNC2", "INT")).unwrap();

        let names: Vec<_> = env.iter().map(|(name, _)| name.clone()).collect();
        assert_eq!(names.len(), 2);
        assert!(names.contains(&"func1".to_string()));
        assert!(names.contains(&"func2".to_string()));
    }
}

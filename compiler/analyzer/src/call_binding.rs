//! Binds the arguments of a function, function block or method call to the
//! callee's parameters, and writes the call in normal form.
//!
//! How each argument binds is a language rule, so the analyzer decides it
//! once, here, and every later stage reads the answer
//! (`specs/design/call-binding.md`):
//!
//! - A **named input** (`x := e`) binds to the `VAR_INPUT` or `VAR_IN_OUT` of
//!   that name, and an **output assignment** (`q => v`) to the `VAR_OUTPUT`.
//! - **Positional inputs** bind in declaration order to the `VAR_INPUT`
//!   parameters of a function block or method, and to the `VAR_INPUT` and
//!   `VAR_IN_OUT` parameters of a function
//!   ([`CallParameters::positional`]), and there must be one for each.
//! - Named and positional inputs may not be mixed, except that with
//!   `allow_positional_prefix_call`, as CODESYS and TwinCAT do, positional
//!   inputs may come before the named ones: they bind as a positional call's
//!   first inputs do, and the named ones bind by name. With
//!   `allow_positional_after_named_call`, as TwinCAT does, named inputs that
//!   name the first inputs, in order, may come before positional ones, which
//!   bind to the inputs after them ([`mix_problem`]). No parameter may be
//!   named twice.
//!
//! A call that binds is written in **normal form**: one named input for each
//! input or `VAR_IN_OUT` it supplies, in the order the callee declares them,
//! then its output assignments in the order the callee declares those. That
//! order is the order the arguments are evaluated in. A parameter the call
//! does not supply is absent: an omitted function block input keeps its value
//! from the previous call, an omitted input of a user-defined function starts
//! from its initial value, and a method call must supply every input
//! ([`Binding::omitted`]). A standard function's inputs are read by position,
//! so its normal form lists every input it declares, one the call omits as an
//! [`ExprKind::OmittedInput`](ironplc_dsl::textual::ExprKind::OmittedInput)
//! ([`CallParameters::writes_omitted_inputs`]),
//! which takes the default of the type it has in the call.

use ironplc_dsl::core::{Id, SourceSpan};
use ironplc_dsl::textual::{Expr, NamedInput, Output, ParamAssignmentKind};
use ironplc_parser::options::CompilerOptions;

use crate::callee_resolution::{CallParameter, CallParameters, ParameterSection};

/// Why the arguments of a call do not bind to its callee's parameters.
#[derive(Debug, PartialEq)]
pub(crate) enum BindProblem<'a> {
    /// The call mixes named and positional inputs. When it does, it is the
    /// only problem reported: with the call's shape in doubt, any other would
    /// be noise derived from a misreading of the arguments.
    Mixed,
    /// The call names its first inputs, in order, and passes the rest by
    /// position, which needs `allow_positional_after_named_call`. Like
    /// [`BindProblem::Mixed`], it is the only problem reported.
    PositionalAfterNamed,
    /// A named input names no `VAR_INPUT` or `VAR_IN_OUT`.
    UnknownInput(&'a Id),
    /// A positional call does not supply exactly one argument for each
    /// `VAR_INPUT`, or a call's positional inputs before its named ones are
    /// more than its inputs.
    PositionalCount { required: usize, actual: usize },
    /// An output assignment names no `VAR_OUTPUT`.
    UnknownOutput(&'a Output),
    /// A parameter is named twice, here the second time.
    Duplicate(&'a Id),
}

/// Which argument binds to which parameter: for each parameter the call was
/// bound to, in declaration order, the index in the call of the argument that
/// binds to it, if one does.
pub(crate) struct Binding {
    bound: Vec<Option<usize>>,
}

impl Binding {
    /// The inputs and `VAR_IN_OUT` parameters of `parameters`, the parameters
    /// the call was bound to, that no argument binds to, in declaration
    /// order.
    pub(crate) fn omitted<'p>(&self, parameters: &'p CallParameters) -> Vec<&'p CallParameter> {
        parameters
            .iter()
            .zip(&self.bound)
            .filter(|(parameter, at)| parameter.section != ParameterSection::Output && at.is_none())
            .map(|(parameter, _)| parameter)
            .collect()
    }
}

/// Why `args`, the arguments of a call to a callee with `parameters`, mix
/// named and positional inputs in a way `options` does not accept, if they
/// do. Output assignments may come anywhere. A mix is accepted:
///
/// - with `allow_positional_prefix_call`, when every positional input comes
///   before the named ones;
/// - with `allow_positional_after_named_call`, when the named inputs come
///   first and name the callee's first inputs, in the order positional
///   inputs bind to them, as in `FIND(STR1 := s, '.')`
///   ([`named_first_inputs`]). Without the flag, that call is
///   [`BindProblem::PositionalAfterNamed`].
///
/// Any other mix is [`BindProblem::Mixed`].
pub(crate) fn mix_problem<'a>(
    parameters: &CallParameters,
    args: &[ParamAssignmentKind],
    options: &CompilerOptions,
) -> Option<BindProblem<'a>> {
    let first_named = args
        .iter()
        .position(|arg| matches!(arg, ParamAssignmentKind::NamedInput(_)))?;
    let positional =
        |arg: &ParamAssignmentKind| matches!(arg, ParamAssignmentKind::PositionalInput(_));
    if !args.iter().any(positional) {
        return None;
    }
    if options.allow_positional_prefix_call && !args[first_named..].iter().any(positional) {
        return None;
    }
    if named_first_inputs(parameters, args) {
        if options.allow_positional_after_named_call {
            return None;
        }
        return Some(BindProblem::PositionalAfterNamed);
    }
    Some(BindProblem::Mixed)
}

/// The number of named inputs in `args` before its first positional input.
/// Output assignments do not count.
fn named_before_positional(args: &[ParamAssignmentKind]) -> usize {
    args.iter()
        .filter(|arg| !matches!(arg, ParamAssignmentKind::Output(_)))
        .take_while(|arg| matches!(arg, ParamAssignmentKind::NamedInput(_)))
        .count()
}

/// Whether the inputs of `args` are one or more named inputs, then one or
/// more positional ones, and the named inputs name the first inputs of
/// `parameters`, in the order positional inputs bind to them. This is the
/// shape TcUnit, built by TwinCAT, writes: `FIND(STR1 := s, '.')` and
/// `File.Write(BufferPointer := ADR(Buffer), Xml.Length)`. Every reading of
/// where a positional input after a named one binds agrees on this shape:
/// the input after the named ones.
fn named_first_inputs(parameters: &CallParameters, args: &[ParamAssignmentKind]) -> bool {
    let inputs: Vec<&ParamAssignmentKind> = args
        .iter()
        .filter(|arg| !matches!(arg, ParamAssignmentKind::Output(_)))
        .collect();
    let named = named_before_positional(args);
    if named == 0 || named == inputs.len() {
        return false;
    }
    let rest_positional = inputs[named..]
        .iter()
        .all(|arg| matches!(arg, ParamAssignmentKind::PositionalInput(_)));
    let order: Vec<&CallParameter> = parameters.positional().collect();
    rest_positional
        && named <= order.len()
        && inputs[..named]
            .iter()
            .zip(order)
            .all(|(arg, parameter)| {
                matches!(arg, ParamAssignmentKind::NamedInput(input) if input.name == parameter.name)
            })
}

/// Binds `args` to `parameters` with the call forms `options` accepts, or
/// returns every problem found, in argument order except that a positional
/// count comes after the named inputs and before the outputs.
pub(crate) fn bind<'a>(
    parameters: &CallParameters,
    args: &'a [ParamAssignmentKind],
    options: &CompilerOptions,
) -> Result<Binding, Vec<BindProblem<'a>>> {
    if let Some(problem) = mix_problem(parameters, args, options) {
        return Err(vec![problem]);
    }
    let has_named = args
        .iter()
        .any(|arg| matches!(arg, ParamAssignmentKind::NamedInput(_)));
    let has_positional = args
        .iter()
        .any(|arg| matches!(arg, ParamAssignmentKind::PositionalInput(_)));

    let declared: Vec<_> = parameters.iter().collect();
    // The argument bound to each parameter, by the parameter's position.
    let mut bound: Vec<Option<usize>> = vec![None; declared.len()];
    let mut problems = Vec::new();

    // The positional inputs bind first, to the inputs after the named ones
    // before them, if any: to the first inputs, so a named input after them
    // that names one of those is named twice. A positional call supplies
    // every input; a call that also names inputs, no more than there are.
    let mut count_problem = None;
    if has_positional {
        let inputs = parameters.positional_indices();
        let skipped = named_before_positional(args);
        let positional: Vec<usize> = args
            .iter()
            .enumerate()
            .filter(|(_, arg)| matches!(arg, ParamAssignmentKind::PositionalInput(_)))
            .map(|(at, _)| at)
            .collect();
        let supplied = skipped + positional.len();
        let binds = if has_named {
            supplied <= inputs.len()
        } else {
            supplied == inputs.len()
        };
        if binds {
            for (position, at) in inputs.into_iter().skip(skipped).zip(positional) {
                bound[position] = Some(at);
            }
        } else {
            count_problem = Some(BindProblem::PositionalCount {
                required: inputs.len(),
                actual: supplied,
            });
        }
    }

    for (at, arg) in args.iter().enumerate() {
        if let ParamAssignmentKind::NamedInput(named) = arg {
            let position = declared.iter().position(|parameter| {
                parameter.name == named.name && parameter.section != ParameterSection::Output
            });
            match position {
                None => problems.push(BindProblem::UnknownInput(&named.name)),
                Some(position) if bound[position].is_some() => {
                    problems.push(BindProblem::Duplicate(&named.name))
                }
                Some(position) => bound[position] = Some(at),
            }
        }
    }
    problems.extend(count_problem);

    for (at, arg) in args.iter().enumerate() {
        if let ParamAssignmentKind::Output(output) = arg {
            let position = declared.iter().position(|parameter| {
                parameter.name == output.src && parameter.section == ParameterSection::Output
            });
            match position {
                None => problems.push(BindProblem::UnknownOutput(output)),
                Some(position) if bound[position].is_some() => {
                    problems.push(BindProblem::Duplicate(&output.src))
                }
                Some(position) => bound[position] = Some(at),
            }
        }
    }

    if !problems.is_empty() {
        return Err(problems);
    }
    Ok(Binding { bound })
}

/// `args`, the arguments of a call to a callee with `parameters`, in normal
/// form; or `args` unchanged when they do not bind with the call forms
/// `options` accepts, for the rules to report.
pub(crate) fn normal_form(
    parameters: &CallParameters,
    args: Vec<ParamAssignmentKind>,
    options: &CompilerOptions,
) -> Result<Vec<ParamAssignmentKind>, Vec<ParamAssignmentKind>> {
    let Ok(binding) = bind(parameters, &args, options) else {
        return Err(args);
    };
    let inputs: Vec<&Id> = parameters
        .positional()
        .map(|parameter| &parameter.name)
        .collect();
    // A positional argument binds to the input at its position among the
    // positional arguments, counted on from the named inputs before them;
    // name it after that input.
    let mut positional = named_before_positional(&args);
    let mut named_args: Vec<Option<ParamAssignmentKind>> = Vec::with_capacity(args.len());
    for arg in args {
        named_args.push(Some(match arg {
            ParamAssignmentKind::PositionalInput(input) => {
                let mut name = inputs[positional].clone();
                positional += 1;
                name.span = input.expr.span.clone();
                ParamAssignmentKind::NamedInput(NamedInput {
                    name,
                    expr: input.expr,
                })
            }
            other => other,
        }));
    }
    // The inputs and in-outs in declaration order, then the outputs.
    let mut normal = Vec::with_capacity(binding.bound.len());
    for outputs in [false, true] {
        for (parameter, at) in parameters.iter().zip(&binding.bound) {
            if (parameter.section == ParameterSection::Output) != outputs {
                continue;
            }
            match at {
                Some(at) => normal.extend(named_args[*at].take()),
                None if parameter.section == ParameterSection::Input
                    && parameters.writes_omitted_inputs() =>
                {
                    normal.push(omitted_input(&parameter.name));
                }
                None => {}
            }
        }
    }
    Ok(normal)
}

/// The named input that stands for the input `name` a call omits: the
/// program wrote neither the name nor the value.
fn omitted_input(name: &Id) -> ParamAssignmentKind {
    ParamAssignmentKind::NamedInput(NamedInput {
        name: name.clone().with_position(SourceSpan::synthesized()),
        expr: Expr::omitted_input(),
    })
}

#[cfg(test)]
mod tests {
    use ironplc_dsl::common::{FunctionBlockDeclaration, Library, LibraryElementKind};
    use ironplc_dsl::core::FileId;
    use ironplc_dsl::textual::{FbCall, StmtKind};
    use ironplc_dsl::visitor::Visitor;
    use ironplc_parser::parse_program;
    use spec_test_macro::spec_test;

    use super::*;

    /// A block whose parameters are declared out of section order: an
    /// output, an input, an in-out, another input, another output.
    const BLOCK: &str = "
FUNCTION_BLOCK FB
VAR_OUTPUT done : BOOL; END_VAR
VAR_INPUT a : INT; END_VAR
VAR_IN_OUT io : INT; END_VAR
VAR_INPUT b : INT; END_VAR
VAR_OUTPUT q : INT; END_VAR
END_FUNCTION_BLOCK";

    /// The parameters of `FB`, and the arguments of the call `call`.
    fn parse_call(call: &str) -> (CallParameters, Vec<ParamAssignmentKind>) {
        let source = format!(
            "{BLOCK}
PROGRAM main
VAR inst : FB; x : INT; y : INT; z : INT; d : BOOL; r : INT; END_VAR
{call}
END_PROGRAM"
        );
        let lib = parse_program(&source, &FileId::default(), &CompilerOptions::default()).unwrap();
        let block = lib
            .elements
            .iter()
            .find_map(|element| match element {
                LibraryElementKind::FunctionBlockDeclaration(block) => Some(block),
                _ => None,
            })
            .unwrap();
        let parameters = CallParameters::of_declaration(block as &FunctionBlockDeclaration);
        (parameters, fb_call(&lib).params)
    }

    fn fb_call(lib: &Library) -> FbCall {
        struct Find(Option<FbCall>);
        impl Visitor<()> for Find {
            type Value = ();
            fn visit_stmt_kind(&mut self, node: &StmtKind) -> Result<(), ()> {
                if let StmtKind::FbCall(call) = node {
                    self.0 = Some(call.clone());
                }
                node.recurse_visit(self)
            }
        }
        let mut find = Find(None);
        let _ = find.walk(lib);
        find.0.unwrap()
    }

    /// The options that bind positional inputs before named ones.
    fn positional_prefix() -> CompilerOptions {
        CompilerOptions {
            allow_positional_prefix_call: true,
            ..CompilerOptions::default()
        }
    }

    /// The normal form of `call`, as `name := value` and `name => target`.
    fn normalized(call: &str) -> Vec<String> {
        normalized_with(call, &CompilerOptions::default())
    }

    /// The normal form of `call` with `options`.
    fn normalized_with(call: &str, options: &CompilerOptions) -> Vec<String> {
        let (parameters, args) = parse_call(call);
        normal_form(&parameters, args, options)
            .unwrap()
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    /// The problems binding `call` finds, as debug text.
    fn problems(call: &str) -> Vec<String> {
        problems_with(call, &CompilerOptions::default())
    }

    /// The problems binding `call` with `options` finds, as debug text.
    fn problems_with(call: &str, options: &CompilerOptions) -> Vec<String> {
        let (parameters, args) = parse_call(call);
        match bind(&parameters, &args, options) {
            Ok(_) => vec![],
            Err(problems) => problems.iter().map(|p| format!("{p:?}")).collect(),
        }
    }

    #[test]
    fn normal_form_when_named_out_of_order_then_inputs_then_outputs_in_declaration_order() {
        assert_eq!(
            vec!["a := x", "io := z", "b := y", "done => d", "q => r"],
            normalized("inst(q => r, b := y, done => d, io := z, a := x);")
        );
    }

    #[test]
    fn normal_form_when_positional_then_named_after_inputs_in_declaration_order() {
        assert_eq!(vec!["a := x", "b := y"], normalized("inst(x, y);"));
    }

    #[test]
    fn normal_form_when_positional_then_names_take_spans_of_arguments() {
        let (parameters, args) = parse_call("inst(x, y);");
        let spans: Vec<_> = args
            .iter()
            .filter_map(|arg| arg.input_expr().map(|expr| expr.span.clone()))
            .collect();
        let normal = normal_form(&parameters, args, &CompilerOptions::default()).unwrap();
        let names: Vec<_> = normal
            .iter()
            .map(|arg| match arg {
                ParamAssignmentKind::NamedInput(named) => named.name.span.clone(),
                _ => panic!("expected a named input"),
            })
            .collect();
        assert_eq!(spans, names);
    }

    #[test]
    fn normal_form_when_positional_with_outputs_then_outputs_after_inputs() {
        assert_eq!(
            vec!["a := x", "b := y", "q => r"],
            normalized("inst(x, y, q => r);")
        );
    }

    #[spec_test(REQ_CB_analyzer_050)]
    fn normal_form_when_input_omitted_then_absent() {
        assert_eq!(vec!["b := y"], normalized("inst(b := y);"));
    }

    #[spec_test(REQ_CB_analyzer_027)]
    fn normal_form_when_negated_output_then_keeps_negation() {
        assert_eq!(vec!["NOT done => d"], normalized("inst(NOT done => d);"));
    }

    #[test]
    fn normal_form_when_no_arguments_then_empty() {
        assert_eq!(Vec::<String>::new(), normalized("inst();"));
    }

    #[test]
    fn normal_form_when_arguments_do_not_bind_then_returns_them_unchanged() {
        let (parameters, args) = parse_call("inst(a := x, nope := y);");
        assert_eq!(
            Err(args.clone()),
            normal_form(&parameters, args, &CompilerOptions::default())
        );
    }

    /// The names of the inputs and in-outs `call` omits.
    fn omitted(call: &str) -> Vec<String> {
        let (parameters, args) = parse_call(call);
        let binding = bind(&parameters, &args, &CompilerOptions::default()).unwrap();
        binding
            .omitted(&parameters)
            .iter()
            .map(|parameter| parameter.name.to_string())
            .collect()
    }

    #[test]
    fn omitted_when_inputs_and_in_out_omitted_then_each_in_declaration_order() {
        assert_eq!(vec!["a", "io"], omitted("inst(b := y, q => r);"));
    }

    #[test]
    fn omitted_when_positional_then_in_out_omitted() {
        assert_eq!(vec!["io"], omitted("inst(x, y);"));
    }

    #[test]
    fn omitted_when_every_input_supplied_then_none() {
        assert!(omitted("inst(io := z, b := y, a := x);").is_empty());
    }

    #[spec_test(REQ_CB_analyzer_023)]
    fn bind_when_mixed_then_only_mixed() {
        assert_eq!(vec!["Mixed"], problems("inst(x, b := y, nope => d);"));
    }

    #[spec_test(REQ_CB_analyzer_022)]
    fn bind_when_named_input_unknown_then_unknown_input() {
        assert_eq!(1, problems("inst(nope := x);").len());
        assert!(problems("inst(nope := x);")[0].starts_with("UnknownInput"));
    }

    #[test]
    fn bind_when_named_input_is_output_then_unknown_input() {
        assert!(problems("inst(done := d);")[0].starts_with("UnknownInput"));
    }

    #[test]
    fn bind_when_positional_count_differs_then_positional_count() {
        assert_eq!(
            vec!["PositionalCount { required: 2, actual: 3 }"],
            problems("inst(x, y, z);")
        );
    }

    #[spec_test(REQ_CB_analyzer_022)]
    fn bind_when_output_unknown_then_unknown_output() {
        assert!(problems("inst(a := x, a2 => d);")[0].starts_with("UnknownOutput"));
    }

    #[test]
    fn bind_when_in_out_assigned_as_output_then_unknown_output() {
        assert!(problems("inst(io => r);")[0].starts_with("UnknownOutput"));
    }

    #[test]
    fn bind_when_input_named_twice_then_duplicate() {
        let found = problems("inst(a := x, A := y);");
        assert_eq!(1, found.len());
        assert!(found[0].starts_with("Duplicate"));
    }

    #[test]
    fn bind_when_output_named_twice_then_duplicate() {
        let found = problems("inst(q => r, q => z);");
        assert_eq!(1, found.len());
        assert!(found[0].starts_with("Duplicate"));
    }

    #[test]
    fn bind_when_several_problems_then_named_then_count_then_outputs() {
        let found = problems("inst(nope := x, a := y, a := z, gone => d);");
        assert_eq!(3, found.len());
        assert!(found[0].starts_with("UnknownInput"));
        assert!(found[1].starts_with("Duplicate"));
        assert!(found[2].starts_with("UnknownOutput"));
    }

    #[spec_test(REQ_CB_analyzer_063)]
    fn normal_form_when_positional_prefix_allowed_then_prefix_binds_first_inputs() {
        assert_eq!(
            vec!["a := x", "b := y", "q => r"],
            normalized_with("inst(x, q => r, b := y);", &positional_prefix())
        );
    }

    #[spec_test(REQ_CB_analyzer_063)]
    fn omitted_when_positional_prefix_allowed_then_unsupplied_inputs_omitted() {
        let (parameters, args) = parse_call("inst(x, io := z);");
        let binding = bind(&parameters, &args, &positional_prefix()).unwrap();
        let omitted: Vec<_> = binding
            .omitted(&parameters)
            .iter()
            .map(|parameter| parameter.name.to_string())
            .collect();
        assert_eq!(vec!["b"], omitted);
    }

    #[spec_test(REQ_CB_analyzer_023)]
    fn bind_when_positional_prefix_not_allowed_then_mixed() {
        assert_eq!(vec!["Mixed"], problems("inst(x, b := y);"));
    }

    #[spec_test(REQ_CB_analyzer_064)]
    fn bind_when_positional_prefix_allowed_and_positional_after_named_then_only_mixed() {
        assert_eq!(
            vec!["Mixed"],
            problems_with("inst(b := y, x, nope => d);", &positional_prefix())
        );
    }

    #[spec_test(REQ_CB_analyzer_065)]
    fn bind_when_positional_prefix_allowed_and_named_input_bound_by_position_then_duplicate() {
        let found = problems_with("inst(x, a := y);", &positional_prefix());
        assert_eq!(1, found.len());
        assert!(found[0].starts_with("Duplicate"), "{found:?}");
    }

    #[spec_test(REQ_CB_analyzer_066)]
    fn bind_when_positional_prefix_allowed_and_more_than_inputs_then_positional_count() {
        assert_eq!(
            vec!["PositionalCount { required: 2, actual: 3 }"],
            problems_with("inst(x, y, z, io := r);", &positional_prefix())
        );
    }

    /// The options that bind named first inputs before positional ones.
    fn positional_after_named() -> CompilerOptions {
        CompilerOptions {
            allow_positional_after_named_call: true,
            ..CompilerOptions::default()
        }
    }

    #[spec_test(REQ_CB_analyzer_075)]
    fn normal_form_when_positional_after_named_allowed_then_positional_binds_after_named() {
        assert_eq!(
            vec!["a := x", "b := y", "q => r"],
            normalized_with("inst(a := x, q => r, y);", &positional_after_named())
        );
    }

    #[spec_test(REQ_CB_analyzer_076)]
    fn bind_when_positional_after_named_not_allowed_then_positional_after_named() {
        assert_eq!(vec!["PositionalAfterNamed"], problems("inst(a := x, y);"));
        assert_eq!(
            vec!["PositionalAfterNamed"],
            problems_with("inst(a := x, y);", &positional_prefix())
        );
    }

    #[spec_test(REQ_CB_analyzer_077)]
    fn bind_when_positional_after_named_allowed_and_named_not_first_inputs_then_only_mixed() {
        for call in [
            "inst(b := y, x);",
            "inst(io := z, x);",
            "inst(a := x, y, b := y);",
            "inst(a := x, y, io := z, d => z);",
        ] {
            assert_eq!(
                vec!["Mixed"],
                problems_with(call, &positional_after_named()),
                "{call}"
            );
        }
    }

    #[spec_test(REQ_CB_analyzer_078)]
    fn bind_when_positional_after_named_allowed_and_more_than_inputs_then_positional_count() {
        assert_eq!(
            vec!["PositionalCount { required: 2, actual: 3 }"],
            problems_with("inst(a := x, y, z);", &positional_after_named())
        );
    }

    #[test]
    fn bind_when_positional_prefix_allowed_and_no_named_input_then_every_input_required() {
        assert_eq!(
            vec!["PositionalCount { required: 2, actual: 1 }"],
            problems_with("inst(x, q => r);", &positional_prefix())
        );
    }
}

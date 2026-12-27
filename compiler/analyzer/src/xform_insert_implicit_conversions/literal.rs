//! Recording the type of an untyped literal from the context it is used in.
//!
//! An untyped literal such as `1` has a generic type (`ANY_INT`) until a
//! context gives it one (ADR-0028). The context is found top-down: each
//! statement gives its expression the type it stores or tests at, and every
//! construct on the way to the literal either passes that type on
//! (parentheses), computes at a type of its own (an arithmetic operation, a
//! negation, `ABS` or `MAX` of a concrete type, a comparison, a call to a
//! user-defined function), or computes at a fixed type (a subscript, a
//! string position, a shift count). This module records the type each
//! literal reaches, so that a backend compiles the literal at it.
//!
//! A literal stored in a function block field, passed to a method parameter
//! or assigned through a dereference takes the declared type of the variable
//! it is stored in. Only a numeric literal is typed: a string literal is
//! compiled in its own encoding, and a bit-string or time literal already
//! has a type.
//!
//! An integer literal that reaches a `BOOL` stands for Boolean data
//! (ADR-0086). A backend compiles a `BOOL` from a Boolean literal, so `0` is
//! written as `FALSE` there and `1` as `TRUE`, as the resolver of initial
//! values writes them. Another number keeps the type and stays an integer
//! literal, which `rule_constant_range` reports.

use ironplc_dsl::common::{ConstantKind, ElementaryTypeName, GenericTypeName, TypeName};
use ironplc_dsl::core::Id;
use ironplc_dsl::textual::{
    Case, CompareExpr, CompareOpKind, Expr, ExprKind, ExprType, FbCall, For, Function, If,
    InstancePath, MethodCall, ParamAssignmentKind, PathStep, Repeat, SymbolicVariableKind, UnaryOp,
    Variable, While,
};
use ironplc_dsl::type_id::TypeId;

use super::declared::elementary_of;
use super::ImplicitConversions;
use crate::builtin_function::BuiltinFunction;
use crate::callee_resolution::receiver_block;
use crate::constant_value;
use crate::intermediates::conversion_target::{concrete, wrap};
use crate::intermediates::numeric_operation::{literal_default_type, OperationWidth};
use crate::intermediates::operator_function_form::FormOf;
use crate::semantic_type::SemanticType;
use crate::value_type::is_integer_literal;
use crate::variable_type;

impl ImplicitConversions<'_> {
    /// Gives the untyped numeric literals of `expr` the type they are
    /// compiled at, when `expr` is compiled at `context`.
    pub(super) fn type_literals(&self, expr: &mut Expr, context: Option<TypeId>) {
        match (&expr.expr_type, context) {
            (Some(ExprType::Literal(generic)), Some(context)) if is_numeric_category(generic) => {
                if self.is_boolean(context) && !is_integer_literal(expr) {
                    // Not a value of a `BOOL`, which a rule rejects, so it is
                    // compiled at its own type rather than given that one.
                    expr.expr_type = self.own_or_default(expr).map(ExprType::Inferred);
                } else if self.is_integer_result_in_other_context(expr, context) {
                    self.settle_integer_result(expr, context);
                } else {
                    expr.expr_type = Some(ExprType::Inferred(context));
                }
            }
            // A typed numeric literal (`DINT#5`) keeps its type and is
            // converted to its context's, which codegen compiled it at.
            (Some(ExprType::Concrete(own) | ExprType::Inferred(own)), Some(context))
                if is_numeric_literal(expr) && self.converts_numeric(*own, context) =>
            {
                wrap(expr, context);
                return;
            }
            _ => {}
        }
        self.write_as_boolean(expr);
        let own = concrete(expr);
        // An operation of a numeric result type computes at that type.
        let numeric = self.width_of(expr).and(own);
        let numeric_pair =
            matches!(&expr.kind, ExprKind::Function(func) if self.is_numeric_pair(func, expr));
        match &mut expr.kind {
            ExprKind::Const(_)
            | ExprKind::LateBound(_)
            | ExprKind::EnumeratedValue(_)
            | ExprKind::Ref(_)
            | ExprKind::CallOutput(_)
            | ExprKind::OmittedInput(_)
            | ExprKind::This(_)
            | ExprKind::TypeName(_)
            | ExprKind::Null(_) => {}
            // A negation or `NOT` computes at its own numeric type, as an
            // arithmetic operation does.
            ExprKind::UnaryOp(unary) => {
                self.type_literals(&mut unary.term, numeric.or(context).or(own))
            }
            ExprKind::Expression(inner) => self.type_literals(inner, context.or(own)),
            ExprKind::BinaryOp(binary) => {
                if self.has_typed_overload(&binary.op, &binary.left, &binary.right) {
                    self.type_own(&mut binary.left);
                    self.type_own(&mut binary.right);
                } else {
                    // An operation of a numeric type computes at it; any
                    // other at the type of its context.
                    let at = numeric.or(context);
                    self.type_literals(&mut binary.left, at);
                    self.type_literals(&mut binary.right, at);
                }
            }
            ExprKind::Compare(compare) => self.type_compare_literals(compare, own, context),
            ExprKind::Function(func) => {
                // A function of several inputs of one type converts its
                // inputs to its own type, which a context may have settled
                // only after the call was folded: `l := MAX(1, 2)`.
                if let Some(own) = own {
                    self.record_one_type_call(func, own);
                }
                self.type_call_literals(func, own, numeric, context, numeric_pair);
                self.type_output_target_literals(&mut func.param_assignment);
            }
            ExprKind::MethodCall(call) => self.type_method_call_literals(call),
            ExprKind::Variable(variable) => self.type_variable_literals(variable),
            ExprKind::Deref(inner) => self.type_own(inner),
            ExprKind::ImplicitConversion(conversion) => self.type_own(&mut conversion.value),
        }
    }

    /// Writes `expr`, when it is an integer literal recorded as a `BOOL`, as
    /// the Boolean literal it stands for.
    fn write_as_boolean(&self, expr: &mut Expr) {
        if !concrete(expr).is_some_and(|own| self.is_boolean(own)) {
            return;
        }
        if let ExprKind::Const(constant) = &mut expr.kind {
            if let Ok(value) = constant_value::of(
                constant,
                &SemanticType::Bool,
                self.context.compiler_options().temporal_policies(),
            ) {
                *constant = value;
            }
        }
    }

    /// Returns `true` for `BOOL`, an alias of it, and `BIT`.
    pub(super) fn is_boolean(&self, id: TypeId) -> bool {
        self.context
            .types()
            .get_by_id(id)
            .is_some_and(|attributes| matches!(attributes.representation, SemanticType::Bool))
    }

    /// Types the literals of `expr` at its own type, or a literal at its
    /// default type: how a construct compiles an operand it does not give a
    /// type.
    fn type_own(&self, expr: &mut Expr) {
        let own = self.own_or_default(expr);
        self.type_literals(expr, own);
    }

    /// The type `expr` is compiled at by a construct that does not give it
    /// one: its own, or the default type of an untyped literal (ADR-0028).
    fn own_or_default(&self, expr: &Expr) -> Option<TypeId> {
        match &expr.expr_type {
            Some(ExprType::Concrete(id) | ExprType::Inferred(id)) => Some(*id),
            Some(ExprType::Literal(generic)) => {
                let default: TypeName = literal_default_type(generic)?.into();
                self.context.types().id_of(&default)
            }
            Some(ExprType::Null | ExprType::Error) | None => None,
        }
    }

    /// Types the literals of the operands of `compare`, whose own type is
    /// `own`, compiled at `context`.
    fn type_compare_literals(
        &self,
        compare: &mut CompareExpr,
        own: Option<TypeId>,
        context: Option<TypeId>,
    ) {
        let at = if compare.op.is_comparison() {
            // A comparison compares at the type of its left operand, else of
            // its right one; the comparison pass gave both that type.
            self.own_or_default(&compare.left)
                .or_else(|| self.own_or_default(&compare.right))
                .or(context)
        } else {
            // A logical or bitwise operator operates at the type of a
            // concrete operand, else at its own type, which its context gave
            // it when both operands are untyped (`b := 16#0F AND 16#F0` on a
            // `BYTE` operates at `BYTE`), else at the left one's default
            // type.
            concrete(&compare.left)
                .or_else(|| concrete(&compare.right))
                .or(own)
                .or_else(|| self.own_or_default(&compare.left))
                .or(context)
        };
        self.type_literals(&mut compare.left, at);
        self.type_literals(&mut compare.right, at);
    }

    /// Gives each number among `operands`, the operands of one operator, its
    /// default type when another of them is a `BOOL`.
    ///
    /// The operator computes at `BOOL`, but a number stands for a `BOOL` only
    /// where it is stored in one (ADR-0086). `b = 1` and `b AND 1` are
    /// rejected by the types of their operands, so no operand is recorded as
    /// a `BOOL` it is not.
    pub(super) fn settle_numbers_beside_bool(&self, operands: &mut [&mut Expr]) {
        let beside_bool = operands
            .iter()
            .any(|operand| concrete(operand).is_some_and(|own| self.is_boolean(own)));
        if !beside_bool {
            return;
        }
        for operand in operands {
            if matches!(operand.expr_type, Some(ExprType::Literal(_))) {
                operand.expr_type = self.own_or_default(operand).map(ExprType::Inferred);
            }
        }
    }

    /// Types the literals of the inputs of `func`, a call whose own type is
    /// `own`, and `numeric` when that is a numeric operation type, compiled
    /// at `context`.
    fn type_call_literals(
        &self,
        func: &mut Function,
        own: Option<TypeId>,
        numeric: Option<TypeId>,
        context: Option<TypeId>,
        numeric_pair: bool,
    ) {
        let builtin = self.builtin_function_of(func);
        let one_type = builtin
            .as_ref()
            .and_then(BuiltinFunction::inputs_of_one_type);
        let typed_pair = self.is_typed_pair(func);
        let inputs: Vec<&mut Expr> = func.inputs_mut().collect();
        let dint = self.dint();
        // An operation on one value computes at its own numeric type, and any
        // other at the type of its context.
        let operated = if builtin
            .as_ref()
            .is_some_and(BuiltinFunction::computes_at_own_type)
        {
            numeric.or(context)
        } else {
            context
        };
        match builtin {
            // A user-defined function, or one the analyzer has no signature
            // for: each argument at its own type, which the argument pass
            // gave it.
            None => inputs.into_iter().for_each(|arg| self.type_own(arg)),
            Some(builtin) => match builtin {
                BuiltinFunction::Operator(FormOf::Arithmetic(_)) => {
                    let at = if typed_pair {
                        None
                    } else if numeric_pair {
                        numeric
                    } else {
                        context
                    };
                    for arg in inputs {
                        match at {
                            Some(at) => self.type_literals(arg, Some(at)),
                            None => self.type_own(arg),
                        }
                    }
                }
                // A comparison compares at the type of its first input that
                // has one; the comparison pass gave every input that type.
                BuiltinFunction::Operator(FormOf::Compare(op)) if op.is_comparison() => {
                    if inputs.len() >= 2 {
                        let at = inputs
                            .iter()
                            .find_map(|input| self.own_or_default(input))
                            .or(context);
                        for input in inputs {
                            self.type_literals(input, at);
                        }
                    }
                }
                BuiltinFunction::Operator(FormOf::Compare(_) | FormOf::Not)
                | BuiltinFunction::Move => inputs
                    .into_iter()
                    .for_each(|arg| self.type_literals(arg, operated)),
                BuiltinFunction::Numeric(_) | BuiltinFunction::Mux => match one_type {
                    // A function of several inputs of one type computes at
                    // its own type. The selector of `SEL` is a BOOL and that
                    // of `MUX` an integer, whatever the type of the inputs
                    // they select between.
                    Some(shape) => {
                        let selector = if builtin == BuiltinFunction::Mux {
                            dint
                        } else {
                            self.bool()
                        };
                        for (index, arg) in inputs.into_iter().enumerate() {
                            let at = if index < shape.first {
                                selector
                            } else {
                                own.or(context)
                            };
                            self.type_literals(arg, at);
                        }
                    }
                    None => inputs
                        .into_iter()
                        .for_each(|arg| self.type_literals(arg, operated)),
                },
                BuiltinFunction::BitShift(_) => {
                    let wide =
                        operated.and_then(|id| self.width_of_type(id)) == Some(OperationWidth::W64);
                    let count = if wide { self.lint() } else { dint };
                    for (index, arg) in inputs.into_iter().enumerate() {
                        if index == 0 {
                            self.type_literals(arg, operated);
                            continue;
                        }
                        self.type_literals(arg, count);
                        // A count of another width is converted to the type
                        // the count is compiled at, as it is narrowed or
                        // widened to it.
                        if let Some(count) = count {
                            self.record_conversion_to(arg, count);
                        }
                    }
                }
                // A position or a length is a `DINT`, and one of another
                // width is converted to it, as it is narrowed or widened to
                // it; a string is compiled in its own encoding.
                BuiltinFunction::String(_) => inputs.into_iter().for_each(|arg| {
                    if self.conversions.is_string(arg) {
                        self.type_own(arg);
                    } else {
                        self.type_literals(arg, dint);
                        if let Some(dint) = dint {
                            self.record_conversion_to(arg, dint);
                        }
                    }
                }),
                BuiltinFunction::Conversion { source, .. }
                | BuiltinFunction::BcdToUnsigned { source, .. }
                | BuiltinFunction::UnsignedToBcd { source, .. } => {
                    let source: TypeName = source.into();
                    let at = self.context.types().id_of(&source);
                    inputs
                        .into_iter()
                        .for_each(|arg| self.type_literals(arg, at));
                }
                // `BCD_TO_INT` decodes the bit string it is given, at its
                // width. An untyped integer literal stands for one
                // (ADR-0067), and is then the bit string as wide as the
                // `DINT` it defaults to (ADR-0028): `BCD_TO_INT(16#12)`
                // decodes a `DWORD`.
                BuiltinFunction::BcdToInt => inputs.into_iter().for_each(|arg| {
                    let at = match &arg.expr_type {
                        Some(ExprType::Literal(generic))
                            if literal_default_type(generic) == Some(ElementaryTypeName::DINT) =>
                        {
                            self.dword()
                        }
                        Some(_) | None => self.own_or_default(arg),
                    };
                    self.type_literals(arg, at);
                }),
                // `SIZEOF` measures its argument rather than computing it,
                // so no backend compiles the argument; the literals of its
                // subscripts are typed all the same, so that none is left
                // at a generic category.
                BuiltinFunction::Trunc
                | BuiltinFunction::IntToBcd
                | BuiltinFunction::Time { .. }
                | BuiltinFunction::DtToDate
                | BuiltinFunction::DtToTod
                | BuiltinFunction::ArrayBound(_)
                | BuiltinFunction::Sizeof => inputs.into_iter().for_each(|arg| self.type_own(arg)),
            },
        }
    }

    /// Types the literals of the arguments of a method call by the method's
    /// parameters, and those of its receiver's subscripts (`ps[1]^.M()`),
    /// which compile at `DINT`, as a variable's do.
    fn type_method_call_literals(&self, call: &mut MethodCall) {
        self.type_path_literals(&mut call.receiver);
        for (arg, at) in self.method_arguments(call) {
            match at {
                Some(at) => self.type_literals(arg, Some(at)),
                None => self.type_own(arg),
            }
        }
        self.type_output_target_literals(&mut call.params);
    }

    /// Types the literals of the subscripts of the instance a call runs
    /// (`ps[1]^.M()`, `timers[1](...)`), which compile at `DINT`, as a
    /// variable's do.
    fn type_path_literals(&self, path: &mut InstancePath) {
        for step in &mut path.steps {
            if let PathStep::Subscript(subscripts) = step {
                for subscript in subscripts {
                    self.type_literals(subscript, self.dint());
                }
            }
        }
    }

    /// Types the literals of the subscripts of each output target of a call,
    /// as those of an assignment's target are: an output assignment stores
    /// in its target as an assignment does.
    fn type_output_target_literals(&self, params: &mut [ParamAssignmentKind]) {
        for param in params {
            if let ParamAssignmentKind::Output(output) = param {
                self.type_variable_literals(&mut output.tgt);
            }
        }
    }

    /// The input arguments of the method call `call`, each with the type its
    /// parameter is passed as.
    ///
    /// The binding pass has written every call that binds in normal form, so
    /// each input names its parameter. A positional input is left only in a
    /// call that does not bind, which the rules report, and is given no type.
    pub(super) fn method_arguments<'c>(
        &self,
        call: &'c mut MethodCall,
    ) -> Vec<(&'c mut Expr, Option<TypeId>)> {
        let parameters = receiver_block(
            &call.receiver,
            &self.scope.current(),
            self.context.symbols(),
            self.context.types(),
        )
        .and_then(|block| self.declarations.method(&block, &call.method));
        let mut arguments = Vec::with_capacity(call.params.len());
        for param in &mut call.params {
            match param {
                ParamAssignmentKind::PositionalInput(input) => {
                    arguments.push((&mut input.expr, None))
                }
                ParamAssignmentKind::NamedInput(input) => {
                    let at = parameters
                        .and_then(|parameters| parameters.iter().find(|(p, _)| *p == input.name))
                        .and_then(|(_, at)| *at);
                    arguments.push((&mut input.expr, at));
                }
                ParamAssignmentKind::Output(_) => {}
            }
        }
        arguments
    }

    /// Types the literals of the subscripts of `variable`, which compile at
    /// `DINT`.
    fn type_variable_literals(&self, variable: &mut Variable) {
        if let Variable::Symbolic(kind) = variable {
            self.type_symbolic_literals(kind);
        }
    }

    fn type_symbolic_literals(&self, kind: &mut SymbolicVariableKind) {
        match kind {
            SymbolicVariableKind::Array(array) => {
                self.type_symbolic_literals(&mut array.subscripted_variable);
                for subscript in &mut array.subscripts {
                    self.type_literals(subscript, self.dint());
                }
            }
            SymbolicVariableKind::Structured(structured) => {
                self.type_symbolic_literals(&mut structured.record)
            }
            SymbolicVariableKind::BitAccess(access) => {
                self.type_symbolic_literals(&mut access.variable)
            }
            SymbolicVariableKind::PartialAccess(access) => {
                self.type_symbolic_literals(&mut access.variable)
            }
            SymbolicVariableKind::Deref(deref) => self.type_symbolic_literals(&mut deref.variable),
            SymbolicVariableKind::Named(_)
            | SymbolicVariableKind::SelfRef(_)
            | SymbolicVariableKind::InList(_) => {}
        }
    }

    /// Types the literals of an assignment's value by its target, and those
    /// of the target's subscripts.
    pub(super) fn type_assignment_literals(
        &self,
        target: &mut Variable,
        deref: bool,
        value: &mut Expr,
    ) {
        let at = self
            .assigned_at(target, deref)
            .or_else(|| self.own_or_default(value));
        self.type_literals(value, at);
        self.type_variable_literals(target);
    }

    /// The type the value assigned to `target` is compiled at, or `None` for
    /// a target that is not a single numeric or Boolean value (a string, an
    /// aggregate) or a directly represented variable, whose value compiles at
    /// its own.
    pub(super) fn assigned_at(&self, target: &Variable, deref: bool) -> Option<TypeId> {
        let Variable::Symbolic(kind) = target else {
            return None;
        };
        // A dereference stores into the variable the reference refers to.
        if deref {
            let SemanticType::Reference { target_type } = self.type_of(kind)? else {
                return None;
            };
            return elementary_of(self.context.types(), &target_type);
        }
        if let SymbolicVariableKind::Structured(structured) = kind {
            if let SymbolicVariableKind::Named(_) = structured.record.as_ref() {
                if let Some(at) =
                    self.function_block_field_at(&structured.record, &structured.field)
                {
                    return Some(at);
                }
            }
        }
        self.stored_as(target)
    }

    /// The declared type of the field `field` of the function block
    /// instance `instance`, own or inherited, as the elementary type it is
    /// operated as. `None` when `instance` is not a function block instance,
    /// or the field is not a single numeric value.
    pub(super) fn function_block_field_at(
        &self,
        instance: &SymbolicVariableKind,
        field: &Id,
    ) -> Option<TypeId> {
        let types = self.context.types();
        let block = variable_type::type_id(
            instance,
            self.context.symbols(),
            types,
            &self.scope.current(),
        )?;
        if !types.get_by_id(block)?.representation.is_function_block() {
            return None;
        }
        let field_type = types.field_type(block, field)?;
        elementary_of(types, &types.get_by_id(field_type)?.representation)
    }

    /// Types the literals of the bounds and step of `node` by its control
    /// variable, and those of the control variable's subscripts.
    pub(super) fn type_for_literals(&self, node: &mut For) {
        self.type_symbolic_literals(&mut node.control);
        let control = self.control_at(node);
        self.type_literals(&mut node.from, control);
        self.type_literals(&mut node.to, control);
        if let Some(step) = &mut node.step {
            self.type_literals(step, control);
        }
    }

    /// The type the control variable of `node` is stored and operated at:
    /// its elementary type, or `DINT` when it has none.
    pub(super) fn control_at(&self, node: &For) -> Option<TypeId> {
        variable_type::of(&node.control, self.context, &self.scope.current())
            .and_then(|representation| elementary_of(self.context.types(), representation))
            .or_else(|| self.dint())
    }

    /// Types the literals of the inputs of `node` by the fields they are
    /// stored in.
    pub(super) fn type_fb_call_literals(&self, node: &mut FbCall) {
        self.type_path_literals(&mut node.instance);
        for (input, at) in self.fb_call_inputs(node) {
            match at {
                Some(at) => self.type_literals(input, Some(at)),
                None => self.type_own(input),
            }
        }
        self.type_output_target_literals(&mut node.params);
    }

    /// The inputs of the function block call `node`, each with the type of
    /// the field it is stored in.
    ///
    /// The binding pass has written every call that binds in normal form, so
    /// each input names its field. A positional input is left only in a call
    /// that does not bind, which the rules report, and is given no type.
    pub(super) fn fb_call_inputs<'c>(
        &self,
        node: &'c mut FbCall,
    ) -> Vec<(&'c mut Expr, Option<TypeId>)> {
        let instance = node.instance.to_variable();
        let mut inputs = Vec::with_capacity(node.params.len());
        for param in &mut node.params {
            match param {
                ParamAssignmentKind::NamedInput(input) => {
                    let at = self.function_block_field_at(&instance, &input.name);
                    inputs.push((&mut input.expr, at));
                }
                ParamAssignmentKind::PositionalInput(input) => inputs.push((&mut input.expr, None)),
                // An output is stored into a variable after the call, not
                // into the block; `record_fb_call_outputs` converts it.
                ParamAssignmentKind::Output(_) => {}
            }
        }
        inputs
    }

    pub(super) fn type_if_literals(&self, node: &mut If) {
        self.type_condition_literals(&mut node.expr);
        for else_if in &mut node.else_ifs {
            self.type_condition_literals(&mut else_if.expr);
        }
    }

    pub(super) fn type_while_literals(&self, node: &mut While) {
        self.type_condition_literals(&mut node.condition);
    }

    pub(super) fn type_repeat_literals(&self, node: &mut Repeat) {
        self.type_condition_literals(&mut node.until);
    }

    pub(super) fn type_case_literals(&self, node: &mut Case) {
        self.type_own(&mut node.selector);
    }

    pub(super) fn type_method_call_statement_literals(&self, node: &mut MethodCall) {
        self.type_method_call_literals(node);
    }

    /// Types the literals of the arguments of a function called as a
    /// statement, and of the subscripts of its output targets, as those of a
    /// call in an expression are. No context uses the result, so the call
    /// has no type to compute at.
    pub(super) fn type_function_call_statement_literals(&self, node: &mut Function) {
        self.type_call_literals(node, None, None, None, false);
        self.type_output_target_literals(&mut node.param_assignment);
    }

    /// Types the literals of a condition by the type the code generator
    /// tests it at: a comparison at its left operand's, a logical operator
    /// at its left operand's condition type, and anything else at its own.
    fn type_condition_literals(&self, condition: &mut Expr) {
        let at = self.condition_type(condition);
        self.type_literals(condition, at);
    }

    fn condition_type(&self, condition: &Expr) -> Option<TypeId> {
        match &condition.kind {
            ExprKind::Compare(compare) => match compare.op.kind() {
                CompareOpKind::Bitwise => self.condition_type(&compare.left),
                CompareOpKind::Equality | CompareOpKind::Ordering => {
                    if self.conversions.is_string(&compare.left) {
                        self.dint()
                    } else {
                        self.own_or_default(&compare.left)
                    }
                }
            },
            ExprKind::UnaryOp(unary) => match unary.op {
                UnaryOp::Not => self.condition_type(&unary.term),
                UnaryOp::Neg | UnaryOp::Pos => self.own_or_default(condition),
            },
            ExprKind::Expression(inner) => self.condition_type(inner),
            ExprKind::Const(_)
            | ExprKind::BinaryOp(_)
            | ExprKind::EnumeratedValue(_)
            | ExprKind::Variable(_)
            | ExprKind::Function(_)
            | ExprKind::MethodCall(_)
            | ExprKind::LateBound(_)
            | ExprKind::Ref(_)
            | ExprKind::Deref(_)
            | ExprKind::ImplicitConversion(_)
            | ExprKind::CallOutput(_)
            | ExprKind::OmittedInput(_)
            | ExprKind::This(_)
            | ExprKind::TypeName(_)
            | ExprKind::Null(_) => self.own_or_default(condition),
        }
    }

    /// Returns `true` when a numeric value of type `own` is converted to be
    /// operated on as the numeric type `context`.
    fn converts_numeric(&self, own: TypeId, context: TypeId) -> bool {
        self.width_of_type(own).is_some()
            && self.width_of_type(context).is_some()
            && self.conversions.needs_conversion(own, context)
    }

    /// The type `BOOL`.
    fn bool(&self) -> Option<TypeId> {
        let bool: TypeName = ElementaryTypeName::BOOL.into();
        self.context.types().id_of(&bool)
    }

    /// The type `DINT`.
    pub(super) fn dint(&self) -> Option<TypeId> {
        let dint: TypeName = ElementaryTypeName::DINT.into();
        self.context.types().id_of(&dint)
    }

    fn dword(&self) -> Option<TypeId> {
        let dword: TypeName = ElementaryTypeName::DWORD.into();
        self.context.types().id_of(&dword)
    }

    fn lint(&self) -> Option<TypeId> {
        let lint: TypeName = ElementaryTypeName::LINT.into();
        self.context.types().id_of(&lint)
    }
}

/// Returns `true` when `expr` is an integer or real literal.
fn is_numeric_literal(expr: &Expr) -> bool {
    matches!(
        &expr.kind,
        ExprKind::Const(ConstantKind::IntegerLiteral(_) | ConstantKind::RealLiteral(_))
    )
}

/// Returns `true` for the category of an untyped numeric literal.
fn is_numeric_category(generic: &GenericTypeName) -> bool {
    literal_default_type(generic).is_some()
}

//! Strings: a string literal, the string at a place, the assignment of a
//! string to a string place, calls of the standard string functions,
//! conversions to and from a `STRING`, and comparisons of strings.
//!
//! A literal is in the encoding its delimiter spells: `'abc'` is a `STRING`
//! and `"abc"` a `WSTRING` (ADR-0016). The analyzer reports a literal stored
//! at a string of the other encoding (P4035), so the assignment refuses one
//! as a broken invariant (REQ-LOW-lowering-050).
//!
//! A string function's strings share an encoding, which the analyzer checks
//! (P4034), so the encoding of its first string chooses its `Intrinsic`.
//! `LEN` and `FIND` yield a number, an `Expr`; the others yield a string, a
//! `StrExpr` with room for every code unit of their strings
//! (REQ-LOW-lowering-167). `LEN` of a string no run can change, such as a
//! literal or a constant, is a `Const` of its length (REQ-LOW-lowering-205),
//! so no backend computes the string to measure it.
//!
//! A conversion from a `STRING` reads a number of the type the analyzer
//! recorded for the call, as the program's parse policy says. A conversion
//! to a `STRING` writes its number into a string of the default capacity
//! (REQ-LOW-lowering-168).
//!
//! A comparison of two strings, which share an encoding as a string
//! function's do, compares the order its `Intrinsic` gives them with zero.
//!
//! An entry of a library definition or a base set declares its strings at
//! the vendor's capacity, such as `Tc2_Standard`'s `STRING(255)`. A call of
//! one passes each string as an assignment to its input would, so a longer
//! string is cut to the input's capacity before the operation sees it, and
//! the operation's string is cut to the entry's return capacity
//! (REQ-BSD-codegen-001, REQ-BSD-codegen-003). The cut is `LEFT` of the
//! capacity, which changes nothing for a string that already fits.

use ironplc_analyzer::semantic_type::ParameterType;
use ironplc_analyzer::{BuiltinFunction, SemanticType, StringFunction};
use ironplc_dsl::common::{
    ConstantKind, ElementaryTypeName, FunctionReturnType, IntegerRef, StringType,
};
use ironplc_dsl::core::{Located, SourceSpan};
use ironplc_dsl::textual::{
    Expr as AstExpr, ExprKind as AstExprKind, Function, SymbolicVariableKind, Variable,
};
use ironplc_ir::lowered::{
    Arg, CompareOp, Encoding, Expr, Intrinsic, NarrowWidth, Param, Place, ScalarType, Signedness,
    Stmt, StrExpr, TemporalKind,
};

use crate::typed::Class;
use crate::variables::BodyFrame;
use crate::{Body, Lowered, Lowering, Unlowered};

impl Lowering<'_> {
    /// `place := value`, where `place` is a string.
    pub(crate) fn string_assignment(
        &mut self,
        frame: &BodyFrame,
        place: Place,
        value: &AstExpr,
        span: SourceSpan,
    ) -> Lowered<Stmt> {
        let value = self.str_expr(frame, value)?;
        Ok(self.program.assign_str(place, value, span)?)
    }

    /// The call `expr` of the string function `function` with `args`, where
    /// it yields a number: `LEN` and `FIND`. A string function that yields
    /// a string is a `StrExpr` ([`Self::string_call`]). `LEN` of a string
    /// whose length no run can change is that length
    /// ([`Self::constant_length`]).
    pub(crate) fn string_function_call(
        &mut self,
        frame: &BodyFrame,
        expr: &AstExpr,
        function: StringFunction,
        args: &[&AstExpr],
    ) -> Lowered<Expr> {
        let intrinsic = self.string_intrinsic(function, args)?;
        let Param::Value(ty) = intrinsic.signature().result() else {
            return Err(Unlowered::NotYet);
        };
        let declared = self.declared_strings(expr);
        if let (StringFunction::Len, [value]) = (function, args) {
            if let Some(length) = self.constant_length(frame, value)? {
                let length = declared.input(0).map_or(length, |cap| length.min(cap));
                return Ok(Expr::integer(i128::from(length), ty, expr.span())?);
            }
        }
        let args = self.intrinsic_args(frame, intrinsic, args)?;
        let args = declared.cut_inputs(args, 0, &expr.span())?;
        Ok(Expr::call(intrinsic, args, expr.span())?)
    }

    /// The capacities the signature of the call `expr` declares for its
    /// strings, where it is an entry that declares them
    /// ([`DeclaredStrings`]).
    fn declared_strings(&self, expr: &AstExpr) -> DeclaredStrings {
        let AstExprKind::Function(func) = &expr.kind else {
            return DeclaredStrings::default();
        };
        let context = self.analysis.context();
        let Some(signature) = context.functions().get(&func.name) else {
            return DeclaredStrings::default();
        };
        let capacity = |param_type: &ParameterType| {
            let ParameterType::Type(id) = param_type else {
                return None;
            };
            let SemanticType::String {
                max_len: Some(length),
                ..
            } = context.types().get_by_id(*id)?.representation
            else {
                return None;
            };
            u32::try_from(length).ok()
        };
        let inputs = signature
            .parameters
            .iter()
            .filter(|parameter| parameter.is_input)
            .map(|parameter| capacity(&parameter.param_type))
            .collect();
        let result = match &signature.return_type {
            Some(FunctionReturnType::String(spec) | FunctionReturnType::WString(spec)) => {
                match &spec.length {
                    Some(IntegerRef::Literal(length)) => u32::try_from(length.value).ok(),
                    Some(IntegerRef::Constant(_) | IntegerRef::Expression(_)) | None => None,
                }
            }
            Some(
                FunctionReturnType::Named(_)
                | FunctionReturnType::Subrange(_)
                | FunctionReturnType::Reference(_),
            )
            | None => None,
        };
        DeclaredStrings { inputs, result }
    }

    /// The length, in code units, of the string `expr` whenever it is
    /// evaluated, when no run can change it (REQ-LOW-lowering-205): a
    /// literal; a variable the analyzer recorded the value of, which it holds
    /// for the whole run (`SymbolEnvironment::constant_value`), as many code
    /// units of it as the variable's capacity holds; and `MOVE` of one, or
    /// `CONCAT` of two or more, whose result has room for them all. `None`
    /// for any other string, whose length `LEN` reads when it runs.
    ///
    /// Evaluating such a string has no effect and cannot trap, so `LEN`
    /// computes the same without evaluating it.
    fn constant_length(&mut self, frame: &BodyFrame, expr: &AstExpr) -> Lowered<Option<u32>> {
        let analysis = self.analysis;
        let length = match &expr.kind {
            AstExprKind::Expression(inner) => return self.constant_length(frame, inner),
            AstExprKind::Const(ConstantKind::CharacterString(literal)) => literal.value.len(),
            AstExprKind::Variable(Variable::Symbolic(SymbolicVariableKind::Named(named))) => {
                let Some(ConstantKind::CharacterString(value)) = analysis
                    .context()
                    .symbols()
                    .constant_value(&named.name, &frame.scope)
                else {
                    return Ok(None);
                };
                // The variable holds as much of the literal as its capacity
                // has room for.
                let capacity = self.str_expr(frame, expr)?.shape().capacity;
                value
                    .value
                    .len()
                    .min(usize::try_from(capacity).unwrap_or(usize::MAX))
            }
            AstExprKind::Function(func) => {
                let builtin = analysis
                    .context()
                    .functions()
                    .get(&func.name)
                    .and_then(|signature| signature.builtin_function.as_ref());
                let args: Vec<&AstExpr> = func.inputs().collect();
                return match (builtin, args.as_slice()) {
                    (Some(BuiltinFunction::Move), [value]) => self.constant_length(frame, value),
                    (
                        Some(BuiltinFunction::String(StringFunction::Concat)),
                        strings @ [_, _, ..],
                    ) => {
                        let declared = self.declared_strings(expr);
                        let mut total = Some(0u32);
                        for (index, value) in strings.iter().enumerate() {
                            let length = self.constant_length(frame, value)?;
                            let length = length.map(|length| {
                                declared.input(index).map_or(length, |cap| length.min(cap))
                            });
                            total = total
                                .zip(length)
                                .map(|(total, length)| total.saturating_add(length));
                        }
                        Ok(total.map(|total| declared.result.map_or(total, |cap| total.min(cap))))
                    }
                    _ => Ok(None),
                };
            }
            AstExprKind::Const(
                ConstantKind::IntegerLiteral(_)
                | ConstantKind::RealLiteral(_)
                | ConstantKind::Boolean(_)
                | ConstantKind::Duration(_)
                | ConstantKind::TimeOfDay(_)
                | ConstantKind::Date(_)
                | ConstantKind::DateAndTime(_)
                | ConstantKind::BitStringLiteral(_),
            )
            | AstExprKind::Variable(_)
            | AstExprKind::CallOutput(_)
            | AstExprKind::Deref(_)
            | AstExprKind::MethodCall(_)
            | AstExprKind::Compare(_)
            | AstExprKind::BinaryOp(_)
            | AstExprKind::UnaryOp(_)
            | AstExprKind::EnumeratedValue(_)
            | AstExprKind::LateBound(_)
            | AstExprKind::Ref(_)
            | AstExprKind::ImplicitConversion(_)
            | AstExprKind::OmittedInput(_)
            | AstExprKind::This(_)
            | AstExprKind::TypeName(_)
            | AstExprKind::Null(_) => return Ok(None),
        };
        Ok(u32::try_from(length).ok())
    }

    /// The string the call `func`, the expression `expr`, yields: a call of
    /// a standard string function that yields a string, a conversion to a
    /// `STRING`, or a call of a function whose result is a string, moved
    /// out of its statement (`string_result.rs`). A call of any other
    /// function yields a number, an `Expr` (`call.rs`), not a string.
    fn string_call(
        &mut self,
        frame: &BodyFrame,
        expr: &AstExpr,
        func: &Function,
    ) -> Lowered<StrExpr> {
        let signature = self
            .analysis
            .context()
            .functions()
            .get(&func.name)
            .ok_or(Unlowered::NotYet)?;
        let Some(builtin) = signature.builtin_function.clone() else {
            return match self.body_named(&func.name) {
                Some(Body::Function(function)) => {
                    self.string_result_call(frame, expr, func, function)
                }
                Some(Body::Program(_) | Body::FunctionBlock(_) | Body::Method { .. }) | None => {
                    Err(Unlowered::NotYet)
                }
            };
        };
        // The analyzer wrote the call in normal form: its inputs in the order
        // of the function's parameters.
        let args: Vec<&AstExpr> = func.inputs().collect();
        // `MOVE(s)` is `s` (REQ-LOW-lowering-203).
        if let (BuiltinFunction::Move, [value]) = (&builtin, args.as_slice()) {
            return self.str_expr(frame, value);
        }
        if let BuiltinFunction::String(function) = builtin {
            return self.string_function_string(frame, expr, function, &args);
        }
        if let BuiltinFunction::Conversion {
            target: ElementaryTypeName::STRING,
            ..
        } = builtin
        {
            return self.number_to_string(frame, expr, &args);
        }
        Err(Unlowered::NotYet)
    }

    /// The string the call `expr` of the string function `function` with
    /// `args` yields, where it yields one. Its capacity is the sum of its
    /// strings' (REQ-LOW-lowering-167): room for every code unit `CONCAT`,
    /// `INSERT` and `REPLACE` join, and for all `LEFT`, `RIGHT`, `MID` and
    /// `DELETE` can keep of their one string.
    ///
    /// `CONCAT` is extensible: a call of three or more inputs is the
    /// two-input intrinsic folded from the left, so `CONCAT(a, b, c)` is
    /// `CONCAT(CONCAT(a, b), c)` (REQ-LOW-lowering-209).
    fn string_function_string(
        &mut self,
        frame: &BodyFrame,
        expr: &AstExpr,
        function: StringFunction,
        args: &[&AstExpr],
    ) -> Lowered<StrExpr> {
        let intrinsic = self.string_intrinsic(function, args)?;
        let Param::Str(_) = intrinsic.signature().result() else {
            return Err(Unlowered::NotYet);
        };
        let (args, rest) = if matches!(function, StringFunction::Concat) && args.len() > 2 {
            args.split_at(2)
        } else {
            (args, &[][..])
        };
        let declared = self.declared_strings(expr);
        let span = expr.span();
        let args = self.intrinsic_args(frame, intrinsic, args)?;
        let args = declared.cut_inputs(args, 0, &span)?;
        let mut joined = sized_string_call(intrinsic, args, span.clone())?;
        for (index, arg) in rest.iter().enumerate() {
            let next = vec![Arg::Str(self.str_expr(frame, arg)?)];
            let next = declared.cut_inputs(next, 2 + index, &span)?;
            let args = std::iter::once(Arg::Str(joined)).chain(next).collect();
            joined = sized_string_call(intrinsic, args, span.clone())?;
        }
        match declared.result {
            Some(capacity) => cut(joined, capacity, span),
            None => Ok(joined),
        }
    }

    /// The conversion of `args`, one number, to a `STRING`, the expression
    /// `expr`: the intrinsic that writes a number of its operation type, into
    /// a string of the default capacity (REQ-LOW-lowering-168). A time or a
    /// date is written as a literal of its kind, not as its count
    /// (REQ-LOW-lowering-242).
    fn number_to_string(
        &mut self,
        frame: &BodyFrame,
        expr: &AstExpr,
        args: &[&AstExpr],
    ) -> Lowered<StrExpr> {
        let [value] = args else {
            return Err(Unlowered::NotYet);
        };
        let typed = self.typed(value)?;
        let operated = typed.scalar()?;
        let intrinsic = match typed.class.temporal() {
            Some(kind) => temporal_to_string(kind, operated)?,
            None => number_to_string_intrinsic(operated)?,
        };
        let args = self.intrinsic_args(frame, intrinsic, args)?;
        let capacity = u32::from(self.default_string_length());
        Ok(StrExpr::call(intrinsic, args, capacity, expr.span())?)
    }

    /// `STRING_TO_*(value)`, the expression `expr`: the intrinsic that reads
    /// a number of the type the analyzer recorded for the call, as the
    /// program's parse policy says. A bit string reads as the unsigned
    /// integer of its width.
    pub(crate) fn string_to_number(
        &mut self,
        frame: &BodyFrame,
        expr: &AstExpr,
        value: &AstExpr,
    ) -> Lowered<Expr> {
        let target = self.typed(expr)?;
        let operated = target.scalar()?;
        let parse = self.parse;
        let intrinsic = match operated {
            ScalarType::I32(signedness) => {
                let [bits_8, bits_16, bits_32] = match signedness {
                    Signedness::Signed => [
                        Intrinsic::StringToI8(parse),
                        Intrinsic::StringToI16(parse),
                        Intrinsic::StringToI32(parse),
                    ],
                    Signedness::Unsigned => [
                        Intrinsic::StringToU8(parse),
                        Intrinsic::StringToU16(parse),
                        Intrinsic::StringToU32(parse),
                    ],
                };
                match self.program.types().narrowed_storage(target.ty) {
                    Some(NarrowWidth::B8) => bits_8,
                    Some(NarrowWidth::B16) => bits_16,
                    None => bits_32,
                    Some(NarrowWidth::B32) => return Err(Unlowered::NotYet),
                }
            }
            ScalarType::I64(Signedness::Signed) => Intrinsic::StringToI64(parse),
            ScalarType::I64(Signedness::Unsigned) => Intrinsic::StringToU64(parse),
            ScalarType::F32 => Intrinsic::StringToF32(parse),
            ScalarType::F64 => Intrinsic::StringToF64(parse),
            ScalarType::Bool | ScalarType::Ref | ScalarType::Interface => {
                return Err(Unlowered::NotYet)
            }
        };
        self.intrinsic_call(frame, expr, intrinsic, &[value])
    }

    /// The comparison `op` of `left` and `right`, strings of `encoding`: the
    /// order the intrinsic of `encoding` gives them, compared with zero.
    pub(crate) fn string_compare(
        &mut self,
        frame: &BodyFrame,
        encoding: Encoding,
        op: CompareOp,
        (left, right): (&AstExpr, &AstExpr),
        span: SourceSpan,
    ) -> Lowered<Expr> {
        let intrinsic = order_intrinsic(encoding);
        let args = self.intrinsic_args(frame, intrinsic, &[left, right])?;
        compared_order(intrinsic, op, args, span)
    }

    /// The intrinsic of the string function `function` for the encoding the
    /// analyzer recorded for its first argument.
    fn string_intrinsic(
        &mut self,
        function: StringFunction,
        args: &[&AstExpr],
    ) -> Lowered<Intrinsic> {
        let [narrow, wide] = match function {
            StringFunction::Len => [Intrinsic::LenString, Intrinsic::LenWString],
            StringFunction::Find => [Intrinsic::FindString, Intrinsic::FindWString],
            StringFunction::Concat => [Intrinsic::ConcatString, Intrinsic::ConcatWString],
            StringFunction::Insert => [Intrinsic::InsertString, Intrinsic::InsertWString],
            StringFunction::Replace => [Intrinsic::ReplaceString, Intrinsic::ReplaceWString],
            StringFunction::Delete => [Intrinsic::DeleteString, Intrinsic::DeleteWString],
            StringFunction::Left => [Intrinsic::LeftString, Intrinsic::LeftWString],
            StringFunction::Right => [Intrinsic::RightString, Intrinsic::RightWString],
            StringFunction::Mid => [Intrinsic::MidString, Intrinsic::MidWString],
        };
        let first = args.first().ok_or(Unlowered::NotYet)?;
        let Class::String(encoding) = self.typed(first)?.class else {
            return Err(Unlowered::NotYet);
        };
        Ok(match encoding {
            Encoding::Narrow => narrow,
            Encoding::Wide => wide,
        })
    }

    /// The string `expr` makes. A method's string result is not lowered
    /// yet, and an expression that yields a number, a `BOOL`, a time or a
    /// date is a scalar (`expr.rs`), not a string.
    pub(crate) fn str_expr(&mut self, frame: &BodyFrame, expr: &AstExpr) -> Lowered<StrExpr> {
        let span = expr.span();
        match &expr.kind {
            AstExprKind::Expression(inner) => self.str_expr(frame, inner),
            AstExprKind::Const(constant) => match constant {
                ConstantKind::CharacterString(literal) => {
                    let encoding = match literal.width {
                        StringType::String => Encoding::Narrow,
                        StringType::WString => Encoding::Wide,
                    };
                    Ok(StrExpr::literal(literal.value.clone(), encoding, span)?)
                }
                ConstantKind::IntegerLiteral(_)
                | ConstantKind::RealLiteral(_)
                | ConstantKind::Boolean(_)
                | ConstantKind::Duration(_)
                | ConstantKind::TimeOfDay(_)
                | ConstantKind::Date(_)
                | ConstantKind::DateAndTime(_)
                | ConstantKind::BitStringLiteral(_) => Err(Unlowered::NotYet),
            },
            AstExprKind::Variable(variable) => {
                let place = self.variable_place(frame, variable)?;
                Ok(self.program.read_str(place, span)?)
            }
            AstExprKind::Function(func) => self.string_call(frame, expr, func),
            // The string output of the call whose outputs are being stored.
            AstExprKind::CallOutput(output) => {
                let place = self.call_output_place(frame, output)?;
                Ok(self.program.read_str(place, span)?)
            }
            // The string a reference variable refers to, and `REF(s)^`, a
            // read of `s` (REQ-LOW-lowering-188).
            AstExprKind::Deref(reference) => {
                let place = self.dereferenced_place(frame, reference, &span)?;
                Ok(self.program.read_str(place, span)?)
            }
            AstExprKind::MethodCall(_)
            | AstExprKind::Compare(_)
            | AstExprKind::BinaryOp(_)
            | AstExprKind::UnaryOp(_)
            | AstExprKind::EnumeratedValue(_)
            | AstExprKind::LateBound(_)
            | AstExprKind::Ref(_)
            | AstExprKind::ImplicitConversion(_)
            | AstExprKind::OmittedInput(_)
            | AstExprKind::This(_)
            | AstExprKind::TypeName(_)
            | AstExprKind::Null(_) => Err(Unlowered::NotYet),
        }
    }
}

/// The call of the string function `intrinsic` with `args`, with room for
/// every code unit of its strings (REQ-LOW-lowering-167).
fn sized_string_call(intrinsic: Intrinsic, args: Vec<Arg>, span: SourceSpan) -> Lowered<StrExpr> {
    let capacity = args.iter().fold(0u32, |sum, arg| match arg {
        Arg::Str(value) => sum.saturating_add(value.shape().capacity),
        Arg::Value(_) | Arg::Ref(_) | Arg::Copy(_) => sum,
    });
    Ok(StrExpr::call(intrinsic, args, capacity, span)?)
}

/// The capacities an entry of a library definition or a base set declares
/// for the strings of a call: each input's, by its position, and the
/// result's. `None` where the signature declares none, as a generic
/// category such as `ANY_STRING` or a number does.
#[derive(Default)]
struct DeclaredStrings {
    inputs: Vec<Option<u32>>,
    result: Option<u32>,
}

impl DeclaredStrings {
    /// The capacity of the input at `index`.
    fn input(&self, index: usize) -> Option<u32> {
        self.inputs.get(index).copied().flatten()
    }

    /// `args`, the arguments of the inputs from `first` on, each string cut
    /// to its input's capacity.
    fn cut_inputs(&self, args: Vec<Arg>, first: usize, span: &SourceSpan) -> Lowered<Vec<Arg>> {
        args.into_iter()
            .enumerate()
            .map(|(index, arg)| match (arg, self.input(first + index)) {
                (Arg::Str(value), Some(capacity)) => {
                    Ok(Arg::Str(cut(value, capacity, span.clone())?))
                }
                (arg, _) => Ok(arg),
            })
            .collect()
    }
}

/// `value` cut to at most `capacity` code units, as an assignment to a
/// string of that capacity cuts it: `LEFT(value, capacity)`. A string whose
/// capacity already fits is itself.
fn cut(value: StrExpr, capacity: u32, span: SourceSpan) -> Lowered<StrExpr> {
    if value.shape().capacity <= capacity {
        return Ok(value);
    }
    let left = match value.shape().encoding {
        Encoding::Narrow => Intrinsic::LeftString,
        Encoding::Wide => Intrinsic::LeftWString,
    };
    let count = Expr::integer(
        i128::from(capacity),
        ScalarType::I32(Signedness::Signed),
        span.clone(),
    )?;
    Ok(StrExpr::call(
        left,
        vec![Arg::Str(value), Arg::Value(count)],
        capacity,
        span,
    )?)
}

/// The intrinsic that writes a number operated at `operated` as decimal
/// text.
fn number_to_string_intrinsic(operated: ScalarType) -> Lowered<Intrinsic> {
    match operated {
        ScalarType::I32(Signedness::Signed) => Ok(Intrinsic::I32ToString),
        ScalarType::I32(Signedness::Unsigned) => Ok(Intrinsic::U32ToString),
        ScalarType::F32 => Ok(Intrinsic::F32ToString),
        ScalarType::I64(Signedness::Signed) => Ok(Intrinsic::I64ToString),
        ScalarType::I64(Signedness::Unsigned) => Ok(Intrinsic::U64ToString),
        ScalarType::F64 => Ok(Intrinsic::F64ToString),
        ScalarType::Bool | ScalarType::Ref | ScalarType::Interface => Err(Unlowered::NotYet),
    }
}

/// The intrinsic that writes a time or date of `kind`, operated at
/// `operated`, as a literal of its kind. A duration's sign is its storage's
/// (ADR-0087, ADR-0088). The long date and time types have no conversion to
/// a `STRING` (`specs/design/library-interfaces/twincat-time-to-string.md`).
fn temporal_to_string(kind: TemporalKind, operated: ScalarType) -> Lowered<Intrinsic> {
    match (kind, operated) {
        (TemporalKind::Time, ScalarType::I32(Signedness::Signed)) => Ok(Intrinsic::TimeToString),
        (TemporalKind::Time, ScalarType::I32(Signedness::Unsigned)) => {
            Ok(Intrinsic::UTimeToString)
        }
        (TemporalKind::Time, ScalarType::I64(Signedness::Signed)) => Ok(Intrinsic::LTimeToString),
        (TemporalKind::Time, ScalarType::I64(Signedness::Unsigned)) => {
            Ok(Intrinsic::ULTimeToString)
        }
        (TemporalKind::TimeOfDay, ScalarType::I32(_)) => Ok(Intrinsic::TodToString),
        (TemporalKind::Date, ScalarType::I32(_)) => Ok(Intrinsic::DateToString),
        (TemporalKind::DateAndTime, ScalarType::I32(_)) => Ok(Intrinsic::DtToString),
        _ => Err(Unlowered::NotYet),
    }
}

/// The intrinsic that orders two strings of `encoding`.
pub(crate) fn order_intrinsic(encoding: Encoding) -> Intrinsic {
    match encoding {
        Encoding::Narrow => Intrinsic::CompareString,
        Encoding::Wide => Intrinsic::CompareWString,
    }
}

/// The comparison `op` of two strings, `args`: the order `intrinsic` gives
/// them, compared with zero (REQ-LOW-lowering-169).
pub(crate) fn compared_order(
    intrinsic: Intrinsic,
    op: CompareOp,
    args: Vec<Arg>,
    span: SourceSpan,
) -> Lowered<Expr> {
    let order = Expr::call(intrinsic, args, span.clone())?;
    let zero = Expr::integer(0, order.ty(), span.clone())?;
    Ok(Expr::compare(op, order, zero, span)?)
}

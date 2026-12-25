//! Calls of functions. A call of a user-defined function is a `Call` of its
//! POU (`function.rs`). Of the standard functions, a function form of an
//! operator, and `MOVE`, lower to what the operator, or the operand, lowers
//! to; a type conversion between numbers and `TRUNC` to a `Convert`;
//! `SIZEOF` to a constant;
//! a time or date function to arithmetic (`time.rs`); any other function is
//! the `Intrinsic` for its function at its operand types
//! (REQ-LOW-lowering-147), a string function at the encoding of its strings
//! and a conversion to or from a `STRING` at its number's type (`string.rs`). The match over the analyzer's `BuiltinFunction`
//! names every function, so one the analyzer adds is not lowered until it
//! has an arm here.

use ironplc_analyzer::{BitShift, BuiltinFunction, FormOf, NumericFunction};
use ironplc_container::policy::{BcdInvalidDigit, BcdOverflow, ShrNegative};
use ironplc_dsl::common::ElementaryTypeName;
use ironplc_dsl::core::{Located, SourceSpan};
use ironplc_dsl::textual::{
    CompareOp, Expr as AstExpr, ExprKind as AstExprKind, Function, Operator,
};
use ironplc_ir::lowered::{
    Arg, BinaryOp, CompareOp as LoweredCompareOp, DigitOverflow, Encoding, Expr, Intrinsic,
    InvalidDigit, NarrowWidth, NegativeShift, Param, ScalarType, Signedness, StringShape, TypeId,
    TypeKind, TypeTable,
};

use crate::typed::Arithmetic;
use crate::variables::BodyFrame;
use crate::{Body, Lowered, Lowering, Unlowered};

impl Lowering<'_> {
    /// The call `func`, the expression `expr`.
    pub(crate) fn function_call(
        &mut self,
        frame: &BodyFrame,
        expr: &AstExpr,
        func: &Function,
    ) -> Lowered<Expr> {
        let signature = self
            .analysis
            .context()
            .functions()
            .get(&func.name)
            .ok_or(Unlowered::NotYet)?;
        let Some(builtin) = signature.builtin_function.clone() else {
            return match self.body_named(&func.name) {
                Some(Body::Function(function)) => {
                    self.user_function_call(frame, expr, func, function)
                }
                Some(Body::Program(_) | Body::FunctionBlock(_) | Body::Method { .. }) | None => {
                    Err(Unlowered::NotYet)
                }
            };
        };
        // The analyzer wrote the call in normal form: its inputs in the order
        // of the function's parameters.
        let args: Vec<&AstExpr> = func.inputs().collect();
        match builtin {
            BuiltinFunction::Operator(form) => self.operator_form(frame, expr, &form, &args),
            // `MOVE(x)` is `x`.
            BuiltinFunction::Move => match args.as_slice() {
                [value] => {
                    let value = self.expr(frame, value)?;
                    self.of_own_type(expr, value)
                }
                _ => Err(Unlowered::NotYet),
            },
            BuiltinFunction::BitShift(shift) => match args.as_slice() {
                [value, count] => self.bit_shift(frame, expr, shift, value, count),
                _ => Err(Unlowered::NotYet),
            },
            BuiltinFunction::Numeric(function) => self.numeric_call(frame, expr, function, &args),
            BuiltinFunction::Mux => {
                // `MUX` computes at the type the analyzer converted its
                // inputs to.
                let operated = self.typed(expr)?.scalar()?;
                if operated == ScalarType::Bool {
                    return self.bool_selection(frame, expr, Intrinsic::MuxI32, &args);
                }
                let mux = AtTypes::every([
                    Intrinsic::MuxI32,
                    Intrinsic::MuxI64,
                    Intrinsic::MuxU32,
                    Intrinsic::MuxU64,
                    Intrinsic::MuxF32,
                    Intrinsic::MuxF64,
                ]);
                let intrinsic = mux.at(operated).ok_or(Unlowered::NotYet)?;
                self.intrinsic_call(frame, expr, intrinsic, &args)
            }
            BuiltinFunction::Trunc => match args.as_slice() {
                [value] => self.trunc(frame, expr, value),
                _ => Err(Unlowered::NotYet),
            },
            BuiltinFunction::Conversion { source, target } => match args.as_slice() {
                // A conversion to a `STRING` yields a string, a `StrExpr`
                // (`string.rs`), not a scalar.
                [_] if target == ElementaryTypeName::STRING => Err(Unlowered::NotYet),
                [value] if source == ElementaryTypeName::STRING => {
                    self.string_to_number(frame, expr, value)
                }
                [value] => self.conversion(frame, expr, value),
                _ => Err(Unlowered::NotYet),
            },
            BuiltinFunction::BcdToInt => match args.as_slice() {
                [value] => self.bcd_to_int(frame, expr, value),
                _ => Err(Unlowered::NotYet),
            },
            BuiltinFunction::IntToBcd => match args.as_slice() {
                [value] => {
                    // The bit string as wide as its input.
                    let width = self.bit_width_of(value)?;
                    self.int_to_bcd(frame, expr, value, width)
                }
                _ => Err(Unlowered::NotYet),
            },
            BuiltinFunction::BcdToUnsigned { .. } => match args.as_slice() {
                [value] => self.bcd_to_unsigned(frame, expr, value),
                _ => Err(Unlowered::NotYet),
            },
            BuiltinFunction::UnsignedToBcd { .. } => match args.as_slice() {
                [value] => {
                    // The bit string the function's name fixes.
                    let width = self.bit_width_of(expr)?;
                    self.int_to_bcd(frame, expr, value, width)
                }
                _ => Err(Unlowered::NotYet),
            },
            BuiltinFunction::Sizeof => match args.as_slice() {
                [value] => self.sizeof(expr, value),
                _ => Err(Unlowered::NotYet),
            },
            // A variable-length array does not carry its bounds yet.
            BuiltinFunction::ArrayBound(_) => Err(Unlowered::NotYet),
            // A typed time function computes at the width of its result.
            BuiltinFunction::Time { function, .. } => {
                self.time_function(frame, expr, function, &args)
            }
            BuiltinFunction::DtToDate => match args.as_slice() {
                [value] => self.dt_to_date(frame, expr, value),
                _ => Err(Unlowered::NotYet),
            },
            BuiltinFunction::DtToTod => match args.as_slice() {
                [value] => self.dt_to_tod(frame, expr, value),
                _ => Err(Unlowered::NotYet),
            },
            BuiltinFunction::String(function) => {
                self.string_function_call(frame, expr, function, &args)
            }
        }
    }

    /// The shift or rotate `shift` of `value` by `count`, the expression
    /// `expr`, at the type of the value it shifts.
    ///
    /// `SHR` of a signed integer handles a negative one under the alternative
    /// the compiler's options select (REQ-LOW-lowering-073). Any other shift
    /// or rotate of one moves its bits as those of the unsigned integer of
    /// its width, and the result is read back as the signed one
    /// (REQ-BS-lowering-001).
    fn bit_shift(
        &mut self,
        frame: &BodyFrame,
        expr: &AstExpr,
        shift: BitShift,
        value: &AstExpr,
        count: &AstExpr,
    ) -> Lowered<Expr> {
        let span = expr.span();
        let typed = self.typed(expr)?;
        let operated = typed.scalar()?;
        let width = self
            .program
            .types()
            .bit_width(typed.ty)
            .ok_or(Unlowered::NotYet)?;
        let narrowed = self.program.types().narrowed_storage(typed.ty);
        let negative = match self
            .analysis
            .context()
            .compiler_options()
            .policy_shr_negative
        {
            ShrNegative::Trap => NegativeShift::Trap,
            ShrNegative::SignFill => NegativeShift::SignFill,
        };
        let intrinsic =
            shift_intrinsic(shift, operated, width, negative).ok_or(Unlowered::NotYet)?;
        let Some(Param::Value(shifts_at)) = intrinsic.signature().param(0) else {
            return Err(Unlowered::NotYet);
        };
        let value = self.expr(frame, value)?;
        let count = self.expr(frame, count)?;
        // Only the signedness is reinterpreted here. A value or a count of
        // another type than the analyzer should have recorded is not lowered.
        if value.ty() != operated {
            return Err(Unlowered::NotYet);
        }
        let reinterpreted = shifts_at != operated;
        let value = if reinterpreted {
            Expr::convert(value, shifts_at, span.clone())?
        } else {
            value
        };
        let args = vec![Arg::Value(value), Arg::Value(count)];
        let passed: Vec<Param> = args.iter().map(Arg::param).collect();
        if !intrinsic.signature().takes(&passed) {
            return Err(Unlowered::NotYet);
        }
        let shifted = Expr::call(intrinsic, args, span.clone())?;
        let shifted = if reinterpreted {
            Expr::convert(shifted, operated, span.clone())?
        } else {
            shifted
        };
        // `SHL` of a type narrower than its operation width moves bits above
        // its width, where the standard drops them, so the result is narrowed
        // back to the width at once, as `NOT`'s is. The bits of a signed
        // integer are also extended from its sign bit again.
        match narrowed.filter(|_| shift == BitShift::Shl || reinterpreted) {
            Some(width) => Ok(Expr::truncate(width, shifted, span)?),
            None => Ok(shifted),
        }
    }

    /// `TRUNC(value)`, the expression `expr`: the real `value` converted to
    /// the integer the analyzer recorded for the call, the integer of its
    /// context. Like an arithmetic result, it is not narrowed until it is
    /// stored.
    fn trunc(&mut self, frame: &BodyFrame, expr: &AstExpr, value: &AstExpr) -> Lowered<Expr> {
        let to = self.typed(expr)?.scalar()?;
        let value = self.expr(frame, value)?;
        if !(value.ty().is_real() && to.is_integer()) {
            return Err(Unlowered::NotYet);
        }
        Ok(Expr::convert(value, to, expr.span())?)
    }

    /// The type conversion `<SOURCE>_TO_<TARGET>(value)`, the expression
    /// `expr`: a `Convert` where the operation type changes, then a
    /// `Truncate` where the target's storage narrows. A conversion to `BOOL`
    /// is a comparison with zero.
    ///
    /// A conversion from a real to any type that is not a real first rounds
    /// the real to the nearest integer, half to even (REQ-LOW-lowering-213),
    /// as IEC 61131-3:2003 Table 22 footnote b requires of a conversion to
    /// a signed integer. The standard leaves the other targets, an unsigned
    /// integer, a bit string, a duration, a date or a time, to the
    /// implementation, and they round the same way so that `TRUNC` is the
    /// one function that truncates. A `Convert` from a real truncates
    /// (REQ-LOW-codegen-086), which `TRUNC` keeps; on an integral value it
    /// changes nothing, so the rounding is what decides.
    fn conversion(&mut self, frame: &BodyFrame, expr: &AstExpr, value: &AstExpr) -> Lowered<Expr> {
        let span = expr.span();
        // The analyzer recorded the target as the type of the call.
        let target = self.typed(expr)?;
        let to = target.scalar()?;
        let value = self.expr(frame, value)?;
        if to == ScalarType::Bool {
            let zero = Expr::integer(0, value.ty(), span.clone())?;
            return Ok(Expr::compare(LoweredCompareOp::Ne, value, zero, span)?);
        }
        let value = if value.ty().is_real() && !to.is_real() {
            let round = AtTypes::reals(Intrinsic::RoundEvenF32, Intrinsic::RoundEvenF64)
                .at(value.ty())
                .ok_or(Unlowered::NotYet)?;
            Expr::call(round, vec![Arg::Value(value)], span.clone())?
        } else {
            value
        };
        let value = if value.ty() == to {
            value
        } else {
            Expr::convert(value, to, span.clone())?
        };
        match self.program.types().narrowed_storage(target.ty) {
            Some(width) => Ok(Expr::truncate(width, value, span)?),
            None => Ok(value),
        }
    }

    /// `BCD_TO_INT(value)`, the expression `expr`: the bit string `value`
    /// decoded at its width, under the alternative of the invalid-digit
    /// policy the compiler's options select (REQ-LOW-lowering-073), then
    /// converted to the integer the analyzer recorded for the call, the
    /// integer of its context.
    fn bcd_to_int(&mut self, frame: &BodyFrame, expr: &AstExpr, value: &AstExpr) -> Lowered<Expr> {
        let to = self.typed(expr)?.scalar()?;
        if !to.is_integer() {
            return Err(Unlowered::NotYet);
        }
        let invalid_digit = match self
            .analysis
            .context()
            .compiler_options()
            .policy_bcd_invalid_digit
        {
            BcdInvalidDigit::Trap => InvalidDigit::Trap,
            BcdInvalidDigit::Zero => InvalidDigit::Zero,
            BcdInvalidDigit::DigitValue => InvalidDigit::DigitValue,
        };
        let ty = self.typed(value)?.ty;
        let intrinsic = self
            .program
            .types()
            .bit_width(ty)
            .and_then(|width| {
                at_width(
                    width,
                    [
                        Intrinsic::BcdToIntU8(invalid_digit),
                        Intrinsic::BcdToIntU16(invalid_digit),
                        Intrinsic::BcdToIntU32(invalid_digit),
                        Intrinsic::BcdToIntU64(invalid_digit),
                    ],
                )
            })
            .ok_or(Unlowered::NotYet)?;
        let decoded = self.intrinsic_call(frame, expr, intrinsic, &[value])?;
        if decoded.ty() == to {
            return Ok(decoded);
        }
        Ok(Expr::convert(decoded, to, expr.span())?)
    }

    /// `<BIT>_BCD_TO_<UINT>(value)`, the expression `expr`: the bit string
    /// `value` decoded as `BCD_TO_INT` decodes it, at the unsigned integer
    /// the function's name fixes, then narrowed to that integer's storage as
    /// the conversion `<BIT>_TO_<UINT>` narrows (REQ-LOW-lowering-220):
    /// `LWORD_BCD_TO_USINT` of `16#300` keeps the low 8 bits of 300.
    fn bcd_to_unsigned(
        &mut self,
        frame: &BodyFrame,
        expr: &AstExpr,
        value: &AstExpr,
    ) -> Lowered<Expr> {
        let decoded = self.bcd_to_int(frame, expr, value)?;
        let target = self.typed(expr)?.ty;
        match self.program.types().narrowed_storage(target) {
            Some(width) => Ok(Expr::truncate(width, decoded, expr.span())?),
            None => Ok(decoded),
        }
    }

    /// The width in bits of the integer or bit string type of `expr`.
    fn bit_width_of(&mut self, expr: &AstExpr) -> Lowered<u8> {
        let ty = self.typed(expr)?.ty;
        self.program.types().bit_width(ty).ok_or(Unlowered::NotYet)
    }

    /// `INT_TO_BCD(value)` or `<UINT>_TO_BCD_<BIT>(value)`, the expression
    /// `expr`: the integer `value`'s bits of its width, read as an unsigned
    /// integer, encoded as the bit string `width` bits wide, under the
    /// alternative of the overflow policy the compiler's options select
    /// (REQ-LOW-lowering-073). `INT_TO_BCD` encodes at its input's width, so
    /// a negative value reads as more digits than the bit string holds: a
    /// `SINT` of -1 is 255. A typed encode encodes at the width its name
    /// fixes, so `ULINT_TO_BCD_BYTE` of 123 has more digits than its `BYTE`
    /// holds (REQ-LOW-lowering-220).
    fn int_to_bcd(
        &mut self,
        frame: &BodyFrame,
        expr: &AstExpr,
        value: &AstExpr,
        width: u8,
    ) -> Lowered<Expr> {
        let overflow = match self
            .analysis
            .context()
            .compiler_options()
            .policy_bcd_overflow
        {
            BcdOverflow::Trap => DigitOverflow::Trap,
            BcdOverflow::LowDigits => DigitOverflow::LowDigits,
        };
        let intrinsic = at_width(
            width,
            [
                Intrinsic::IntToBcdU8(overflow),
                Intrinsic::IntToBcdU16(overflow),
                Intrinsic::IntToBcdU32(overflow),
                Intrinsic::IntToBcdU64(overflow),
            ],
        )
        .ok_or(Unlowered::NotYet)?;
        let operand = unsigned_u64(
            self.expr(frame, value)?,
            self.bit_width_of(value)?,
            value.span(),
        )?;
        let encoded = Expr::call(intrinsic, vec![Arg::Value(operand)], expr.span())?;
        self.of_own_type(expr, encoded)
    }

    /// `SIZEOF(value)`, the expression `expr`: the size in bytes of the type
    /// of `value`, which is not evaluated, as a constant of the integer the
    /// analyzer recorded for the call (REQ-LOW-lowering-103). A type whose
    /// size only a layout gives, such as a structure, is not lowered.
    fn sizeof(&mut self, expr: &AstExpr, value: &AstExpr) -> Lowered<Expr> {
        let ty = self.typed(expr)?.scalar()?;
        let of = self.typed(value)?.ty;
        let size = byte_size(self.program.types(), of).ok_or(Unlowered::NotYet)?;
        if !ty
            .integer_range()
            .is_some_and(|(min, max)| (min..=max).contains(&size))
        {
            return Err(Unlowered::NotYet);
        }
        Ok(Expr::integer(size, ty, expr.span())?)
    }

    /// The call `expr` of the numeric function `function` with `args`. The
    /// operator `a ** b` is a call of `EXPT`.
    pub(crate) fn numeric_call(
        &mut self,
        frame: &BodyFrame,
        expr: &AstExpr,
        function: NumericFunction,
        args: &[&AstExpr],
    ) -> Lowered<Expr> {
        // A numeric function computes at the type the analyzer converted its
        // inputs to.
        let operated = self.typed(expr)?.scalar()?;
        if operated == ScalarType::Bool {
            if function == NumericFunction::Sel {
                return self.bool_selection(frame, expr, Intrinsic::SelI32, args);
            }
            if let Some(steps) = bool_extreme_steps(function, args.len()) {
                return self.bool_fold(frame, expr, &steps, args);
            }
        }
        let intrinsic = numeric_intrinsic(function, operated).ok_or(Unlowered::NotYet)?;
        if matches!(function, NumericFunction::Min | NumericFunction::Max) && args.len() > 2 {
            return self.fold_intrinsic(frame, expr, intrinsic, args);
        }
        self.intrinsic_call(frame, expr, intrinsic, args)
    }

    /// The call `expr` of the extensible `MIN` or `MAX` with three or more
    /// `args`: the two-input `intrinsic` folded from the left, as the
    /// function forms of the operators fold (REQ-LOW-lowering-206).
    fn fold_intrinsic(
        &mut self,
        frame: &BodyFrame,
        expr: &AstExpr,
        intrinsic: Intrinsic,
        args: &[&AstExpr],
    ) -> Lowered<Expr> {
        let signature = intrinsic.signature();
        let span = expr.span();
        let mut lowered = Vec::with_capacity(args.len());
        for (index, arg) in args.iter().enumerate() {
            // every input is of the operated type, as the first two are
            let param = signature.param(index.min(1)).ok_or(Unlowered::NotYet)?;
            lowered.push(self.arg(frame, param, arg)?);
        }
        let mut values = lowered.into_iter();
        let (Some(first), Some(second)) = (values.next(), values.next()) else {
            return Err(Unlowered::NotYet);
        };
        let mut folded = Expr::call(intrinsic, vec![first, second], span.clone())?;
        for value in values {
            folded = Expr::call(intrinsic, vec![Arg::Value(folded), value], span.clone())?;
        }
        Ok(folded)
    }

    /// `MIN`, `MAX` or `LIMIT` of `BOOL`s, the call `expr` of `args`: the
    /// first input, then each later one joined to the result by the logical
    /// operator of its step (`bool_extreme_steps`, REQ-LOW-lowering-207).
    /// Every input is evaluated once, in the order of its parameter, as a
    /// call's inputs are: `BoolAnd` and `BoolOr` do not short-circuit.
    fn bool_fold(
        &mut self,
        frame: &BodyFrame,
        expr: &AstExpr,
        steps: &[BinaryOp],
        args: &[&AstExpr],
    ) -> Lowered<Expr> {
        let span = expr.span();
        let (first, rest) = args.split_first().ok_or(Unlowered::NotYet)?;
        if rest.len() != steps.len() {
            return Err(Unlowered::NotYet);
        }
        let mut folded = self.expr(frame, first)?;
        for (op, arg) in steps.iter().zip(rest) {
            let value = self.expr(frame, arg)?;
            folded = Expr::binary(*op, folded, value, span.clone())?;
        }
        Ok(folded)
    }

    /// `SEL` or `MUX` of `BOOL`s, the call `expr`: the selection `intrinsic`
    /// at the signed 32-bit integer, of each `BOOL` it selects between
    /// converted to that integer as `BOOL_TO_DINT` converts it, compared with
    /// zero as `DINT_TO_BOOL` converts the integer back (REQ-LOW-lowering-202).
    /// No `Intrinsic` selects between `BOOL`s, and the integers of `TRUE` and
    /// `FALSE` select as the `BOOL`s do. The selector is lowered as it is.
    fn bool_selection(
        &mut self,
        frame: &BodyFrame,
        expr: &AstExpr,
        intrinsic: Intrinsic,
        args: &[&AstExpr],
    ) -> Lowered<Expr> {
        let span = expr.span();
        let integer = ScalarType::I32(Signedness::Signed);
        let (selector, inputs) = args.split_first().ok_or(Unlowered::NotYet)?;
        let mut lowered = Vec::with_capacity(args.len());
        lowered.push(Arg::Value(self.expr(frame, selector)?));
        for input in inputs {
            let value = self.expr(frame, input)?;
            if value.ty() != ScalarType::Bool {
                return Err(Unlowered::NotYet);
            }
            lowered.push(Arg::Value(Expr::convert(value, integer, input.span())?));
        }
        let passed: Vec<Param> = lowered.iter().map(Arg::param).collect();
        if !intrinsic.signature().takes(&passed) {
            return Err(Unlowered::NotYet);
        }
        let selected = Expr::call(intrinsic, lowered, span.clone())?;
        let zero = Expr::integer(0, integer, span.clone())?;
        Ok(Expr::compare(LoweredCompareOp::Ne, selected, zero, span)?)
    }

    /// The call `expr` of `intrinsic` with `args`.
    pub(crate) fn intrinsic_call(
        &mut self,
        frame: &BodyFrame,
        expr: &AstExpr,
        intrinsic: Intrinsic,
        args: &[&AstExpr],
    ) -> Lowered<Expr> {
        let args = self.intrinsic_args(frame, intrinsic, args)?;
        Ok(Expr::call(intrinsic, args, expr.span())?)
    }

    /// `args` of a call of `intrinsic`, each lowered as what its parameter
    /// takes ([`Self::arg`]). An argument of another type than its
    /// parameter's, which the analyzer did not convert to it, is not
    /// lowered.
    pub(crate) fn intrinsic_args(
        &mut self,
        frame: &BodyFrame,
        intrinsic: Intrinsic,
        args: &[&AstExpr],
    ) -> Lowered<Vec<Arg>> {
        let signature = intrinsic.signature();
        let mut lowered = Vec::with_capacity(args.len());
        for (index, arg) in args.iter().enumerate() {
            let param = signature.param(index).ok_or(Unlowered::NotYet)?;
            lowered.push(self.arg(frame, param, arg)?);
        }
        let passed: Vec<Param> = lowered.iter().map(Arg::param).collect();
        if !signature.takes(&passed) {
            return Err(Unlowered::NotYet);
        }
        Ok(lowered)
    }

    /// `expr` lowered as what `param` takes: a value, a string, or the place
    /// a variable names, passed by reference or, for an array or a
    /// structure, copied.
    pub(crate) fn arg(&mut self, frame: &BodyFrame, param: Param, expr: &AstExpr) -> Lowered<Arg> {
        match param {
            Param::Value(_) => Ok(Arg::Value(self.expr(frame, expr)?)),
            Param::Str(_) => Ok(Arg::Str(self.str_expr(frame, expr)?)),
            Param::Ref(_) => {
                let AstExprKind::Variable(variable) = &expr.kind else {
                    return Err(Unlowered::NotYet);
                };
                Ok(Arg::Ref(self.variable_place(frame, variable)?))
            }
            Param::Copy(_) => {
                let AstExprKind::Variable(variable) = &self.unwrapped(expr).kind else {
                    return Err(Unlowered::NotYet);
                };
                Ok(Arg::Copy(self.variable_place(frame, variable)?))
            }
        }
    }

    /// The value `MOVE(x)` and `(x)` are: `x`, through any number of `MOVE`s
    /// and parentheses, and `expr` itself when it is neither
    /// (REQ-LOW-lowering-203). An array, a structure or a function block
    /// instance is copied from a place rather than lowered as an expression,
    /// so where one is copied lowering reads through them to the place it
    /// copies.
    pub(crate) fn unwrapped<'e>(&self, mut expr: &'e AstExpr) -> &'e AstExpr {
        loop {
            if let AstExprKind::Expression(inner) = &expr.kind {
                expr = inner;
                continue;
            }
            if let AstExprKind::Function(func) = &expr.kind {
                let mut inputs = func.inputs();
                if let (true, Some(value), None) =
                    (self.is_move(func), inputs.next(), inputs.next())
                {
                    expr = value;
                    continue;
                }
            }
            return expr;
        }
    }

    /// Whether `func` is a call of `MOVE`.
    fn is_move(&self, func: &Function) -> bool {
        self.analysis
            .context()
            .functions()
            .get(&func.name)
            .is_some_and(|signature| {
                matches!(signature.builtin_function, Some(BuiltinFunction::Move))
            })
    }

    /// The function form of an operator, `expr`: the expression the
    /// operator itself lowers to (REQ-LOW-lowering-101). `ADD`, `MUL`, `AND`,
    /// `OR` and `XOR` take two or more inputs and fold from the left; `GT`,
    /// `GE`, `EQ`, `LE` and `LT` take two or more and compare each input with
    /// the next (REQ-LOW-lowering-218).
    fn operator_form(
        &mut self,
        frame: &BodyFrame,
        expr: &AstExpr,
        form: &FormOf,
        args: &[&AstExpr],
    ) -> Lowered<Expr> {
        let span = expr.span();
        let folded = match form {
            FormOf::Arithmetic(op) => {
                let op = arithmetic_op(op).ok_or(Unlowered::NotYet)?;
                match self.typed(expr)?.class.arithmetic()? {
                    Arithmetic::Temporal => {
                        // The analyzer wrote a fold of three or more times
                        // as the two-input calls it folds to.
                        let [in1, in2] = args else {
                            return Err(Unlowered::NotYet);
                        };
                        return self.time_arithmetic(frame, expr, op, in1, in2);
                    }
                    Arithmetic::Numeric => self.fold(frame, op, args, span)?,
                }
            }
            FormOf::Compare(op) => match logical_ops(op) {
                Some(ops) => {
                    let op = self.logical_op(expr, ops)?;
                    self.fold(frame, op, args, span)?
                }
                None => match (compare_op(op), args) {
                    (Some(op), [left, right]) => self.compare(frame, op, left, right, span)?,
                    // `GT(a, b, c)` is `(a > b) AND (b > c)`.
                    (Some(op), [_, _, _, ..]) => {
                        let AstExprKind::Function(func) = &expr.kind else {
                            return Err(Unlowered::NotYet);
                        };
                        self.compare_chain(frame, func.name.original(), op, args, span)?
                    }
                    _ => return Err(Unlowered::NotYet),
                },
            },
            FormOf::Not => match args {
                [term] => self.not(frame, expr, term)?,
                _ => return Err(Unlowered::NotYet),
            },
        };
        self.of_own_type(expr, folded)
    }

    /// `args`, two or more, folded from the left with `op`.
    fn fold(
        &mut self,
        frame: &BodyFrame,
        op: BinaryOp,
        args: &[&AstExpr],
        span: SourceSpan,
    ) -> Lowered<Expr> {
        let mut values = self.exprs(frame, args)?.into_iter();
        let (Some(mut folded), Some(_)) = (values.next(), args.get(1)) else {
            return Err(Unlowered::NotYet);
        };
        for value in values {
            // The analyzer converted every input to the type the call
            // computes at; one it did not convert is not lowered yet.
            if value.ty() != folded.ty() {
                return Err(Unlowered::NotYet);
            }
            folded = Expr::binary(op, folded, value, span.clone())?;
        }
        Ok(folded)
    }

    /// Each of `args` lowered.
    pub(crate) fn exprs(&mut self, frame: &BodyFrame, args: &[&AstExpr]) -> Lowered<Vec<Expr>> {
        args.iter().map(|arg| self.expr(frame, arg)).collect()
    }

    /// `value`, when it has the type the analyzer recorded for `expr`; one
    /// of another type is not lowered.
    fn of_own_type(&mut self, expr: &AstExpr, value: Expr) -> Lowered<Expr> {
        let operated = self.typed(expr)?.scalar()?;
        if value.ty() != operated {
            return Err(Unlowered::NotYet);
        }
        Ok(value)
    }
}

/// The binary operation of an arithmetic operator; `None` for `**`, which is
/// the standard function `EXPT`.
fn arithmetic_op(op: &Operator) -> Option<BinaryOp> {
    match op {
        Operator::Add => Some(BinaryOp::Add),
        Operator::Sub => Some(BinaryOp::Sub),
        Operator::Mul => Some(BinaryOp::Mul),
        Operator::Div => Some(BinaryOp::Div),
        Operator::Mod => Some(BinaryOp::Mod),
        Operator::Pow => None,
    }
}

/// The logical and the bitwise operation of `AND`, `OR` or `XOR`; `None` for
/// any other operator.
fn logical_ops(op: &CompareOp) -> Option<(BinaryOp, BinaryOp)> {
    match op {
        CompareOp::And => Some((BinaryOp::BoolAnd, BinaryOp::BitAnd)),
        CompareOp::Or => Some((BinaryOp::BoolOr, BinaryOp::BitOr)),
        CompareOp::Xor => Some((BinaryOp::BoolXor, BinaryOp::BitXor)),
        CompareOp::Eq
        | CompareOp::Ne
        | CompareOp::Lt
        | CompareOp::Gt
        | CompareOp::LtEq
        | CompareOp::GtEq
        | CompareOp::AndThen
        | CompareOp::OrElse => None,
    }
}

/// The comparison of a comparison operator; `None` for any other operator.
fn compare_op(op: &CompareOp) -> Option<LoweredCompareOp> {
    match op {
        CompareOp::Eq => Some(LoweredCompareOp::Eq),
        CompareOp::Ne => Some(LoweredCompareOp::Ne),
        CompareOp::Lt => Some(LoweredCompareOp::Lt),
        CompareOp::Gt => Some(LoweredCompareOp::Gt),
        CompareOp::LtEq => Some(LoweredCompareOp::Le),
        CompareOp::GtEq => Some(LoweredCompareOp::Ge),
        CompareOp::And
        | CompareOp::Or
        | CompareOp::Xor
        | CompareOp::AndThen
        | CompareOp::OrElse => None,
    }
}

/// The shift or rotate `shift` of a bit string or an integer operated at
/// `operated` and `width` bits wide. For a signed integer it is the operation
/// on the unsigned integer of its width, except that `SHR` has its own, which
/// handles a negative one as `negative` says.
fn shift_intrinsic(
    shift: BitShift,
    operated: ScalarType,
    width: u8,
    negative: NegativeShift,
) -> Option<Intrinsic> {
    // A bit string operates as an unsigned integer. The analyzer rejects a
    // shift of a `BOOL` (P4087).
    let wide = match operated {
        ScalarType::I32(Signedness::Signed) if shift == BitShift::Shr => {
            return Some(Intrinsic::ShrI32(negative))
        }
        ScalarType::I64(Signedness::Signed) if shift == BitShift::Shr => {
            return Some(Intrinsic::ShrI64(negative))
        }
        ScalarType::I32(_) => false,
        ScalarType::I64(_) => true,
        ScalarType::Bool
        | ScalarType::F32
        | ScalarType::F64
        | ScalarType::Ref
        | ScalarType::Interface => return None,
    };
    match shift {
        BitShift::Shl if wide => Some(Intrinsic::ShlU64),
        BitShift::Shl => Some(Intrinsic::ShlU32),
        BitShift::Shr if wide => Some(Intrinsic::ShrU64),
        BitShift::Shr => Some(Intrinsic::ShrU32),
        BitShift::Rol => at_width(
            width,
            [
                Intrinsic::RolU8,
                Intrinsic::RolU16,
                Intrinsic::RolU32,
                Intrinsic::RolU64,
            ],
        ),
        BitShift::Ror => at_width(
            width,
            [
                Intrinsic::RorU8,
                Intrinsic::RorU16,
                Intrinsic::RorU32,
                Intrinsic::RorU64,
            ],
        ),
    }
}

/// The integer `value`, `width` bits wide, read as an unsigned integer and
/// widened to 64 bits: the operand of `INT_TO_BCD`. A signed value's bits
/// are reinterpreted, not sign-extended, so a `SINT` of -1 is 255, and the
/// bits above `width` that an operation at 32 bits can leave are dropped.
fn unsigned_u64(value: Expr, width: u8, span: SourceSpan) -> Lowered<Expr> {
    const U32: ScalarType = ScalarType::I32(Signedness::Unsigned);
    const U64: ScalarType = ScalarType::I64(Signedness::Unsigned);
    let unsigned = match value.ty() {
        ScalarType::I32(Signedness::Signed) => Expr::convert(value, U32, span.clone())?,
        ScalarType::I64(Signedness::Signed) => Expr::convert(value, U64, span.clone())?,
        ScalarType::I32(Signedness::Unsigned) | ScalarType::I64(Signedness::Unsigned) => value,
        ScalarType::Bool
        | ScalarType::F32
        | ScalarType::F64
        | ScalarType::Ref
        | ScalarType::Interface => return Err(Unlowered::NotYet),
    };
    let bits = match width {
        8 => Expr::truncate(NarrowWidth::B8, unsigned, span.clone())?,
        16 => Expr::truncate(NarrowWidth::B16, unsigned, span.clone())?,
        _ => unsigned,
    };
    if bits.ty() == U64 {
        return Ok(bits);
    }
    Ok(Expr::convert(bits, U64, span)?)
}

/// The operation on a value `width` bits wide, from its variants for 8, 16,
/// 32 and 64 bits: a rotate keeps its bits within the width of its type, and
/// a BCD conversion has as many digits as the width holds.
fn at_width(width: u8, [bits_8, bits_16, bits_32, bits_64]: [Intrinsic; 4]) -> Option<Intrinsic> {
    match width {
        8 => Some(bits_8),
        16 => Some(bits_16),
        32 => Some(bits_32),
        64 => Some(bits_64),
        // No integer or bit string has any other width.
        _ => None,
    }
}

/// The size in bytes of a value of `ty`, from the language's storage widths
/// (REQ-LOW-lowering-103): a `BOOL` takes a byte, a string one code unit
/// more than its capacity, as CODESYS, TwinCAT and RuSTy store its
/// terminator, an enumeration its underlying type's size, and an array its
/// element's size for each element. `None` for a type whose size is a
/// target's layout, such as a structure.
fn byte_size(types: &TypeTable, ty: TypeId) -> Option<i128> {
    match types.kind(ty)? {
        TypeKind::Bool => Some(1),
        TypeKind::Integer { width, .. } | TypeKind::BitString { width } => {
            Some(i128::from(width.bits() / 8))
        }
        TypeKind::Real { width } | TypeKind::Temporal { width, .. } => {
            Some(i128::from(width.bits() / 8))
        }
        TypeKind::Subrange { base, .. } => byte_size(types, *base),
        TypeKind::Array {
            element,
            dimensions,
        } => dimensions
            .iter()
            .try_fold(byte_size(types, *element)?, |size, (lower, upper)| {
                size.checked_mul(i128::from(*upper) - i128::from(*lower) + 1)
            }),
        TypeKind::Enumeration { underlying, .. } => byte_size(types, *underlying),
        TypeKind::String(StringShape { encoding, capacity }) => {
            let code_unit = match encoding {
                Encoding::Narrow => 1,
                Encoding::Wide => 2,
            };
            Some(code_unit * (i128::from(*capacity) + 1))
        }
        TypeKind::Structure { .. }
        | TypeKind::FunctionBlock { .. }
        | TypeKind::Program { .. }
        | TypeKind::Reference { .. } => None,
    }
}

/// The logical operator of each step of the left fold that `MIN`, `MAX` or
/// `LIMIT` of `inputs` `BOOL`s is (REQ-LOW-lowering-207); `None` for any
/// other function. `FALSE` is less than `TRUE`, so the least of `BOOL`s is
/// their `AND`, the greatest their `OR`, and `LIMIT(MN, IN, MX)`, which is
/// `MIN(MAX(IN, MN), MX)`, is `(MN OR IN) AND MX`. No `Intrinsic` takes a
/// `BOOL`, and these need none.
fn bool_extreme_steps(function: NumericFunction, inputs: usize) -> Option<Vec<BinaryOp>> {
    let steps = inputs.checked_sub(1)?;
    match function {
        NumericFunction::Min => Some(vec![BinaryOp::BoolAnd; steps]),
        NumericFunction::Max => Some(vec![BinaryOp::BoolOr; steps]),
        NumericFunction::Limit => Some(vec![BinaryOp::BoolOr, BinaryOp::BoolAnd]),
        NumericFunction::Abs
        | NumericFunction::Sqrt
        | NumericFunction::Ln
        | NumericFunction::Log
        | NumericFunction::Exp
        | NumericFunction::Sin
        | NumericFunction::Cos
        | NumericFunction::Tan
        | NumericFunction::Asin
        | NumericFunction::Acos
        | NumericFunction::Atan
        | NumericFunction::Atan2
        | NumericFunction::TruncReal
        | NumericFunction::ModReal
        | NumericFunction::Expt
        | NumericFunction::Sel => None,
    }
}

/// The numeric function `function` computed at `operated`.
fn numeric_intrinsic(function: NumericFunction, operated: ScalarType) -> Option<Intrinsic> {
    let at = match function {
        NumericFunction::Abs => AtTypes {
            signed: Some([Intrinsic::AbsI32, Intrinsic::AbsI64]),
            unsigned: None,
            reals: [Intrinsic::AbsF32, Intrinsic::AbsF64],
        },
        NumericFunction::Expt => AtTypes::every([
            Intrinsic::ExptI32,
            Intrinsic::ExptI64,
            Intrinsic::ExptU32,
            Intrinsic::ExptU64,
            Intrinsic::ExptF32,
            Intrinsic::ExptF64,
        ]),
        NumericFunction::Sqrt => AtTypes::reals(Intrinsic::SqrtF32, Intrinsic::SqrtF64),
        NumericFunction::Ln => AtTypes::reals(Intrinsic::LnF32, Intrinsic::LnF64),
        NumericFunction::Log => AtTypes::reals(Intrinsic::LogF32, Intrinsic::LogF64),
        NumericFunction::Exp => AtTypes::reals(Intrinsic::ExpF32, Intrinsic::ExpF64),
        NumericFunction::Sin => AtTypes::reals(Intrinsic::SinF32, Intrinsic::SinF64),
        NumericFunction::Cos => AtTypes::reals(Intrinsic::CosF32, Intrinsic::CosF64),
        NumericFunction::Tan => AtTypes::reals(Intrinsic::TanF32, Intrinsic::TanF64),
        NumericFunction::Asin => AtTypes::reals(Intrinsic::AsinF32, Intrinsic::AsinF64),
        NumericFunction::Acos => AtTypes::reals(Intrinsic::AcosF32, Intrinsic::AcosF64),
        NumericFunction::Atan => AtTypes::reals(Intrinsic::AtanF32, Intrinsic::AtanF64),
        NumericFunction::Atan2 => AtTypes::reals(Intrinsic::Atan2F32, Intrinsic::Atan2F64),
        NumericFunction::TruncReal => AtTypes::reals(Intrinsic::TruncF32, Intrinsic::TruncF64),
        NumericFunction::ModReal => AtTypes::reals(Intrinsic::ModF32, Intrinsic::ModF64),
        NumericFunction::Min => AtTypes::every([
            Intrinsic::MinI32,
            Intrinsic::MinI64,
            Intrinsic::MinU32,
            Intrinsic::MinU64,
            Intrinsic::MinF32,
            Intrinsic::MinF64,
        ]),
        NumericFunction::Max => AtTypes::every([
            Intrinsic::MaxI32,
            Intrinsic::MaxI64,
            Intrinsic::MaxU32,
            Intrinsic::MaxU64,
            Intrinsic::MaxF32,
            Intrinsic::MaxF64,
        ]),
        NumericFunction::Limit => AtTypes::every([
            Intrinsic::LimitI32,
            Intrinsic::LimitI64,
            Intrinsic::LimitU32,
            Intrinsic::LimitU64,
            Intrinsic::LimitF32,
            Intrinsic::LimitF64,
        ]),
        NumericFunction::Sel => AtTypes::every([
            Intrinsic::SelI32,
            Intrinsic::SelI64,
            Intrinsic::SelU32,
            Intrinsic::SelU64,
            Intrinsic::SelF32,
            Intrinsic::SelF64,
        ]),
    };
    // `EXPT` of an unsigned integer is not lowered yet. The analyzer removes
    // `ABS` of one.
    at.at(operated)
}

/// The intrinsics of a numeric or selection function: at a 32-bit and a 64-bit signed
/// integer, and unsigned integer, where it takes them, and at a `REAL` and an
/// `LREAL`.
struct AtTypes {
    signed: Option<[Intrinsic; 2]>,
    unsigned: Option<[Intrinsic; 2]>,
    reals: [Intrinsic; 2],
}

impl AtTypes {
    /// A function of reals only.
    fn reals(real: Intrinsic, long_real: Intrinsic) -> Self {
        AtTypes {
            signed: None,
            unsigned: None,
            reals: [real, long_real],
        }
    }

    /// A function of every integer and real, in the order `I32`, `I64`,
    /// `U32`, `U64`, `F32`, `F64`.
    fn every([i32, i64, u32, u64, f32, f64]: [Intrinsic; 6]) -> Self {
        AtTypes {
            signed: Some([i32, i64]),
            unsigned: Some([u32, u64]),
            reals: [f32, f64],
        }
    }

    /// The function's intrinsic at `operated`.
    fn at(&self, operated: ScalarType) -> Option<Intrinsic> {
        let [real, long_real] = self.reals;
        match operated {
            ScalarType::I32(Signedness::Signed) => self.signed.map(|[integer, _]| integer),
            ScalarType::I64(Signedness::Signed) => self.signed.map(|[_, long]| long),
            ScalarType::I32(Signedness::Unsigned) => self.unsigned.map(|[integer, _]| integer),
            ScalarType::I64(Signedness::Unsigned) => self.unsigned.map(|[_, long]| long),
            ScalarType::F32 => Some(real),
            ScalarType::F64 => Some(long_real),
            ScalarType::Bool | ScalarType::Ref | ScalarType::Interface => None,
        }
    }
}

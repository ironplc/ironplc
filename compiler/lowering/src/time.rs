//! Arithmetic on times and dates: the typed functions `ADD_TIME`,
//! `SUB_DT_DT`, `MUL_TIME` and the rest of IEC 61131-3 Table 30, the
//! operators and function forms that resolve to them (`dt + t`,
//! `ADD(t1, t2)`), `CONCAT_DATE_TOD`, `DT_TO_DATE` and `DT_TO_TOD`.
//!
//! Each is scalar arithmetic on the integers the values are stored as, in
//! the unit [`TemporalStorage::of`] gives each type (ADR-0025): a `TIME` or
//! `TIME_OF_DAY` counts milliseconds, and a `DATE` or `DATE_AND_TIME`
//! seconds. An operation computes at the signed integer of
//! its result's width, to which the analyzer converted its operands
//! (ADR-0056). Its arithmetic follows from the types the analyzer recorded:
//! the second operand is converted to the unit the first counts in, the
//! operation applies, and the result is converted to the unit its own type
//! counts in. So `dt + t` is `dt + t / 1000`, and `d1 - d2` on dates is
//! `(d1 - d2) * 1000`.

use ironplc_analyzer::TimeFunction;
use ironplc_dsl::core::{Located, SourceSpan};
use ironplc_dsl::diagnostic::Diagnostic;
use ironplc_dsl::temporal_storage::{
    TemporalFamily, TemporalPolicies, TemporalStorage, TemporalUnit,
};
use ironplc_dsl::textual::Expr as AstExpr;
use ironplc_dsl::time::TemporalWidth;
use ironplc_ir::lowered::{BinaryOp, Expr, ScalarType, Signedness, TemporalKind};

use crate::variables::BodyFrame;
use crate::{Lowered, Lowering, Unlowered};

/// The seconds in a day.
const SECONDS_PER_DAY: i128 = 86_400;

impl Lowering<'_> {
    /// The typed time function `function`, the expression `expr`, of `args`.
    pub(crate) fn time_function(
        &mut self,
        frame: &BodyFrame,
        expr: &AstExpr,
        function: TimeFunction,
        args: &[&AstExpr],
    ) -> Lowered<Expr> {
        let [in1, in2] = args else {
            return Err(Unlowered::NotYet);
        };
        self.time_arithmetic(frame, expr, operation(function), in1, in2)
    }

    /// `in1 op in2`, the expression `expr`, whose result is a time or a
    /// date. `in1` is a time or a date, and `in2` one too, or the number a
    /// duration is scaled by.
    pub(crate) fn time_arithmetic(
        &mut self,
        frame: &BodyFrame,
        expr: &AstExpr,
        op: BinaryOp,
        in1: &AstExpr,
        in2: &AstExpr,
    ) -> Lowered<Expr> {
        let span = expr.span();
        let typed = self.typed(expr)?;
        let result = typed.scalar()?;
        let result_unit = typed
            .class
            .temporal()
            .and_then(|kind| self.temporal_storage(kind, result))
            .ok_or(Unlowered::NotYet)?
            .unit;
        let in1_unit = self.unit_of(in1)?.ok_or(Unlowered::NotYet)?;
        let in2_unit = self.unit_of(in2)?;
        let in1 = self.expr(frame, in1)?;
        let in2 = self.expr(frame, in2)?;
        // A duration computes at its own type, so an unsigned `LTIME` is
        // divided and scaled as unsigned (ADR-0087); a date or a time of day
        // computes signed, since a difference of two can be negative.
        let at = match typed.class.temporal() {
            Some(TemporalKind::Time) => result,
            _ => signed(result).ok_or(Unlowered::NotYet)?,
        };
        let in1 = of_width(in1, at, &span)?;
        let value = match in2_unit {
            Some(in2_unit) => {
                let in2 = of_width(in2, at, &span)?;
                let in2 = rescale(in2, in2_unit, in1_unit, &span)?;
                Expr::binary(op, in1, in2, span.clone())?
            }
            // A duration multiplied or divided by a number.
            None => scale(op, in1, in2, &span)?,
        };
        let value = rescale(value, in1_unit, result_unit, &span)?;
        of_width(value, result, &span)
    }

    /// `DT_TO_DATE(value)`, the expression `expr`: the date and time `value`
    /// in seconds, rounded down to its day as `(value / 86400) * 86400`,
    /// which reads `value` once.
    pub(crate) fn dt_to_date(
        &mut self,
        frame: &BodyFrame,
        expr: &AstExpr,
        value: &AstExpr,
    ) -> Lowered<Expr> {
        self.of_day(frame, expr, value, |value, ty, span| {
            let day = Expr::integer(SECONDS_PER_DAY, ty, span.clone())?;
            let days = Expr::binary(BinaryOp::Div, value, day.clone(), span.clone())?;
            Expr::binary(BinaryOp::Mul, days, day, span)
        })
    }

    /// `DT_TO_TOD(value)`, the expression `expr`: the seconds of the date and
    /// time `value` since its midnight, in milliseconds.
    pub(crate) fn dt_to_tod(
        &mut self,
        frame: &BodyFrame,
        expr: &AstExpr,
        value: &AstExpr,
    ) -> Lowered<Expr> {
        let policies = self.temporal_policies();
        let date_and_time =
            TemporalStorage::of(TemporalFamily::DateAndTime, TemporalWidth::Short, policies);
        let time_of_day =
            TemporalStorage::of(TemporalFamily::TimeOfDay, TemporalWidth::Short, policies);
        self.of_day(frame, expr, value, |value, ty, span| {
            let day = Expr::integer(SECONDS_PER_DAY, ty, span.clone())?;
            let seconds = Expr::binary(BinaryOp::Mod, value, day, span.clone())?;
            rescale(seconds, date_and_time.unit, time_of_day.unit, &span)
        })
    }

    /// `part` of the date and time `value`, the expression `expr`, computed
    /// at the unsigned integer a `DATE_AND_TIME` is stored as, which is the
    /// type of the call's result too.
    fn of_day(
        &mut self,
        frame: &BodyFrame,
        expr: &AstExpr,
        value: &AstExpr,
        part: impl FnOnce(Expr, ScalarType, SourceSpan) -> Result<Expr, Diagnostic>,
    ) -> Lowered<Expr> {
        let result = self.typed(expr)?.scalar()?;
        let value = self.expr(frame, value)?;
        let at = ScalarType::I32(Signedness::Unsigned);
        if value.ty() != at || result != at {
            return Err(Unlowered::NotYet);
        }
        Ok(part(value, at, expr.span())?)
    }

    /// The unit `expr` counts in, when it is a time or a date; the number a
    /// duration is scaled by counts in none.
    fn unit_of(&mut self, expr: &AstExpr) -> Lowered<Option<TemporalUnit>> {
        let typed = self.typed(expr)?;
        let Some(kind) = typed.class.temporal() else {
            return Ok(None);
        };
        let storage = self
            .temporal_storage(kind, typed.scalar()?)
            .ok_or(Unlowered::NotYet)?;
        Ok(Some(storage.unit))
    }

    /// `value`, the lowered `from`, converted to the type `to` is operated
    /// at, `to_ty`. A time or date converted to one of the same kind that
    /// counts another unit, a `TIME` to an `LTIME`, is rescaled: multiplied
    /// after it is widened, so no digit is lost, and divided before it is
    /// narrowed, rounding toward zero (ADR-0087).
    pub(crate) fn convert_value(
        &mut self,
        value: Expr,
        from: &AstExpr,
        to: &AstExpr,
        to_ty: ScalarType,
        span: &SourceSpan,
    ) -> Lowered<Expr> {
        let units = match (self.unit_of(from)?, self.unit_of(to)?) {
            (Some(from_unit), Some(to_unit)) if from_unit != to_unit => Some((from_unit, to_unit)),
            _ => None,
        };
        let convert = |value: Expr| -> Lowered<Expr> {
            if value.ty() == to_ty {
                Ok(value)
            } else {
                Ok(Expr::convert(value, to_ty, span.clone())?)
            }
        };
        match units {
            None => convert(value),
            Some((from_unit, to_unit)) if from_unit.nanoseconds() > to_unit.nanoseconds() => {
                Ok(rescale(convert(value)?, from_unit, to_unit, span)?)
            }
            Some((from_unit, to_unit)) => convert(rescale(value, from_unit, to_unit, span)?),
        }
    }

    /// The storage of a time or date of `kind` operated at `ty`, under the
    /// policies the compiler's options select: the width of `ty` says which
    /// member of the family it is. `None` when `ty` is not an integer of a
    /// temporal width.
    pub(crate) fn temporal_storage(
        &self,
        kind: TemporalKind,
        ty: ScalarType,
    ) -> Option<TemporalStorage> {
        storage(kind, ty, self.temporal_policies())
    }
}

/// The storage of a time or date of `kind` operated at `ty` under
/// `policies`.
fn storage(
    kind: TemporalKind,
    ty: ScalarType,
    policies: TemporalPolicies,
) -> Option<TemporalStorage> {
    let family = match kind {
        TemporalKind::Time => TemporalFamily::Duration,
        TemporalKind::TimeOfDay => TemporalFamily::TimeOfDay,
        TemporalKind::Date => TemporalFamily::Date,
        TemporalKind::DateAndTime => TemporalFamily::DateAndTime,
    };
    let width = match ty {
        ScalarType::I32(_) => TemporalWidth::Short,
        ScalarType::I64(_) => TemporalWidth::Long,
        ScalarType::Bool
        | ScalarType::F32
        | ScalarType::F64
        | ScalarType::Ref
        | ScalarType::Interface => return None,
    };
    Some(TemporalStorage::of(family, width, policies))
}

/// The operation of `function`.
fn operation(function: TimeFunction) -> BinaryOp {
    match function {
        TimeFunction::AddTime
        | TimeFunction::AddTodTime
        | TimeFunction::AddDtTime
        | TimeFunction::ConcatDateTod => BinaryOp::Add,
        TimeFunction::SubTime
        | TimeFunction::SubTodTime
        | TimeFunction::SubTodTod
        | TimeFunction::SubDtTime
        | TimeFunction::SubDtDt
        | TimeFunction::SubDateDate => BinaryOp::Sub,
        TimeFunction::MulTime => BinaryOp::Mul,
        TimeFunction::DivTime => BinaryOp::Div,
    }
}

/// `value`, which counts `from`, converted to count `to`: multiplied by the
/// ratio of the units when `to` is the finer, divided by it when `from` is.
fn rescale(
    value: Expr,
    from: TemporalUnit,
    to: TemporalUnit,
    span: &SourceSpan,
) -> Result<Expr, Diagnostic> {
    let (from, to) = (from.nanoseconds(), to.nanoseconds());
    let (op, ratio) = match from.cmp(&to) {
        std::cmp::Ordering::Equal => return Ok(value),
        std::cmp::Ordering::Greater => (BinaryOp::Mul, from / to),
        std::cmp::Ordering::Less => (BinaryOp::Div, to / from),
    };
    let ratio = Expr::integer(ratio, value.ty(), span.clone())?;
    Expr::binary(op, value, ratio, span.clone())
}

/// The signed integer of the width of `ty`, at which an operation of a
/// result of type `ty` computes; `None` unless `ty` is an integer.
fn signed(ty: ScalarType) -> Option<ScalarType> {
    match ty {
        ScalarType::I32(_) => Some(ScalarType::I32(Signedness::Signed)),
        ScalarType::I64(_) => Some(ScalarType::I64(Signedness::Signed)),
        ScalarType::Bool
        | ScalarType::F32
        | ScalarType::F64
        | ScalarType::Ref
        | ScalarType::Interface => None,
    }
}

/// The duration `duration` multiplied or divided by `by`. An integer of the
/// duration's width scales it directly; a real scales it converted to the
/// real's type and back. A `REAL` does not scale a 64-bit duration, which
/// needs more digits than it holds: the analyzer converts one to `LREAL`.
fn scale(op: BinaryOp, duration: Expr, by: Expr, span: &SourceSpan) -> Lowered<Expr> {
    let at = duration.ty();
    let real = by.ty();
    if !real.is_real() {
        let by = of_width(by, at, span)?;
        return Ok(Expr::binary(op, duration, by, span.clone())?);
    }
    if real.bits() < at.bits() {
        return Err(Unlowered::NotYet);
    }
    let duration = Expr::convert(duration, real, span.clone())?;
    let scaled = Expr::binary(op, duration, by, span.clone())?;
    Ok(Expr::convert(scaled, at, span.clone())?)
}

/// `value` at the integer `ty`, which it differs from at most in signedness:
/// a `DATE`, `TIME_OF_DAY` or `DATE_AND_TIME` is unsigned, and the
/// arithmetic on it signed, and at one width they hold the same bits. A
/// value of another width, which the analyzer did not convert to the width
/// the operation computes at, is not lowered.
fn of_width(value: Expr, ty: ScalarType, span: &SourceSpan) -> Lowered<Expr> {
    if value.ty() == ty {
        return Ok(value);
    }
    if !(value.ty().is_integer() && ty.is_integer() && value.ty().bits() == ty.bits()) {
        return Err(Unlowered::NotYet);
    }
    Ok(Expr::convert(value, ty, span.clone())?)
}

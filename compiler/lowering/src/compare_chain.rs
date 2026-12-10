//! The extensible comparisons: `GT`, `GE`, `EQ`, `LE` and `LT` of three or
//! more inputs.
//!
//! IEC 61131-3 declares these functions extensible with each input compared
//! with the next: `GT(a, b, c)` is `(a > b) AND (b > c)`. Lowering builds
//! exactly that, the comparisons joined from the left by the eager `AND`
//! (REQ-LOW-lowering-218). An input between two others is compared twice but
//! evaluated once: a constant or a read of a variable is read again, and any
//! other input is stored in a temporary by its first use (`Expr::store`) and
//! read from it by its second. The body declares the temporary as a
//! `VAR_TEMP` (REQ-LOW-lowering-219), so a backend gives it storage as it
//! gives any other.

use ironplc_dsl::common::{ConstantKind, ElementaryTypeName, TypeName};
use ironplc_dsl::core::SourceSpan;
use ironplc_dsl::textual::{Expr as AstExpr, ExprKind as AstExprKind};
use ironplc_ir::lowered::{
    BinaryOp, CompareOp, Expr, ExprKind, Place, Projection, ScalarType, Signedness, TypeId,
};

use crate::typed::Class;
use crate::variables::BodyFrame;
use crate::{Lowered, Lowering, Unlowered};

impl Lowering<'_> {
    /// The comparison `op` of each of `args`, three or more, with the next,
    /// joined by `AND`, for the call of the function `name`.
    pub(crate) fn compare_chain(
        &mut self,
        frame: &BodyFrame,
        name: &str,
        op: CompareOp,
        args: &[&AstExpr],
        span: SourceSpan,
    ) -> Lowered<Expr> {
        let first = args.first().ok_or(Unlowered::NotYet)?;
        let class = if matches!(first.kind, AstExprKind::Null(_)) {
            Class::Reference
        } else {
            self.typed(first)?.class
        };
        let comparisons = match class {
            Class::String(encoding) => {
                // A string is passed to the comparison intrinsic by where it
                // is, so an input compared twice is one whose second reading
                // is the first's: a literal or a settled variable.
                let middle = args.get(1..args.len() - 1).unwrap_or_default();
                for input in middle {
                    if !self.is_string_read_again(frame, input) {
                        return Err(Unlowered::NotYet);
                    }
                }
                let mut comparisons = Vec::with_capacity(args.len() - 1);
                for pair in args.windows(2) {
                    let [left, right] = pair else {
                        return Err(Unlowered::NotYet);
                    };
                    comparisons.push(self.string_compare(
                        frame,
                        encoding,
                        op,
                        (left, right),
                        span.clone(),
                    )?);
                }
                comparisons
            }
            Class::Bool
            | Class::Integer
            | Class::Real
            | Class::Temporal(_)
            | Class::Enumeration
            | Class::Reference
            | Class::Aggregate => self.scalar_comparisons(frame, name, op, args, &span)?,
        };
        let mut comparisons = comparisons.into_iter();
        let mut joined = comparisons.next().ok_or(Unlowered::NotYet)?;
        for comparison in comparisons {
            joined = Expr::binary(BinaryOp::BoolAnd, joined, comparison, span.clone())?;
        }
        Ok(joined)
    }

    /// The comparison `op` of each of the scalar `args` with the next, in
    /// order, each input evaluated once.
    fn scalar_comparisons(
        &mut self,
        frame: &BodyFrame,
        name: &str,
        op: CompareOp,
        args: &[&AstExpr],
        span: &SourceSpan,
    ) -> Lowered<Vec<Expr>> {
        let values = self.exprs(frame, args)?;
        let last = values.len() - 1;
        let mut values = values.into_iter().enumerate();
        let (_, mut left) = values.next().ok_or(Unlowered::NotYet)?;
        let mut comparisons = Vec::with_capacity(last);
        for (index, value) in values {
            let (right, next) = if index == last {
                (value, None)
            } else {
                let (first, second) = self.used_twice(frame, name, index, value, span)?;
                (first, Some(second))
            };
            comparisons.push(Expr::compare(op, left, right, span.clone())?);
            match next {
                Some(next) => left = next,
                None => break,
            }
        }
        Ok(comparisons)
    }

    /// The two uses of `value`, the input at `index` of the call of `name`:
    /// `value` itself twice when reading it again gives the same value with
    /// no other effect, and otherwise `value` stored in a new temporary and a
    /// read of the temporary.
    fn used_twice(
        &mut self,
        frame: &BodyFrame,
        name: &str,
        index: usize,
        value: Expr,
        span: &SourceSpan,
    ) -> Lowered<(Expr, Expr)> {
        if is_read_again(&value) {
            return Ok((value.clone(), value));
        }
        let ty = self.kept_type(value.ty())?;
        let label = format!("{name}.IN{}", index + 1);
        let temporary = self.kept_temporary(frame, label, ty, span)?;
        let stored = self.program.store(temporary.clone(), value, span.clone())?;
        let read = self.program.read(temporary, span.clone())?;
        Ok((stored, read))
    }

    /// A new temporary of type `ty` that a `Store` at `span` in the body of
    /// `frame` keeps a value in, named `label` for debug information. The
    /// body declares it as a `VAR_TEMP` (REQ-LOW-lowering-219), so a backend
    /// gives it storage as it does any `VAR_TEMP`; outside the statements of
    /// a body there is none to declare it.
    fn kept_temporary(
        &mut self,
        frame: &BodyFrame,
        label: String,
        ty: TypeId,
        span: &SourceSpan,
    ) -> Lowered<Place> {
        if self.kept.is_none() {
            return Err(Unlowered::NotYet);
        }
        let temporary = self.temporary(frame, label, ty, span)?;
        self.kept
            .get_or_insert_with(Vec::new)
            .push(temporary.root());
        Ok(temporary)
    }

    /// The type a temporary keeps a value of the operation type `ty` in: the
    /// elementary type whose operation type it is and that a store does not
    /// narrow, so the value read back is the value stored, whatever narrower
    /// type it was computed at.
    fn kept_type(&mut self, ty: ScalarType) -> Lowered<TypeId> {
        let name = match ty {
            ScalarType::Bool => ElementaryTypeName::BOOL,
            ScalarType::I32(Signedness::Signed) => ElementaryTypeName::DINT,
            ScalarType::I32(Signedness::Unsigned) => ElementaryTypeName::UDINT,
            ScalarType::I64(Signedness::Signed) => ElementaryTypeName::LINT,
            ScalarType::I64(Signedness::Unsigned) => ElementaryTypeName::ULINT,
            ScalarType::F32 => ElementaryTypeName::REAL,
            ScalarType::F64 => ElementaryTypeName::LREAL,
            // A reference or an interface value compared twice is not kept
            // in a temporary yet.
            ScalarType::Ref | ScalarType::Interface => return Err(Unlowered::NotYet),
        };
        let name: TypeName = name.into();
        let id = self
            .analysis
            .context()
            .types()
            .id_of(&name)
            .ok_or(Unlowered::NotYet)?;
        self.lowered_type(id)
    }

    /// Whether the string `input` is one whose second reading is its first:
    /// a literal, or a variable [`Self::is_settled`] reads.
    fn is_string_read_again(&mut self, frame: &BodyFrame, input: &AstExpr) -> bool {
        let unwrapped = self.unwrapped(input);
        matches!(
            &unwrapped.kind,
            AstExprKind::Const(ConstantKind::CharacterString(_))
        ) || (matches!(&unwrapped.kind, AstExprKind::Variable(_)) && self.is_settled(frame, input))
    }
}

/// Whether evaluating `value` again gives the value its first evaluation
/// gave and has no other effect, when nothing but a comparison runs in
/// between: a constant, `NULL`, a read of a place reached without a
/// subscript, or a conversion of one of those.
fn is_read_again(value: &Expr) -> bool {
    match value.kind() {
        ExprKind::Const(_) | ExprKind::Null => true,
        ExprKind::Read(place) => place
            .path()
            .iter()
            .all(|projection| !matches!(projection, Projection::Index(_))),
        ExprKind::Convert(value) | ExprKind::ConvertChecked(value) => is_read_again(value),
        ExprKind::Unary { .. }
        | ExprKind::Binary { .. }
        | ExprKind::Compare { .. }
        | ExprKind::ShortCircuit { .. }
        | ExprKind::Truncate { .. }
        | ExprKind::Call { .. }
        | ExprKind::InPlaceCall(_)
        | ExprKind::RefTo(_)
        | ExprKind::Store { .. } => false,
    }
}

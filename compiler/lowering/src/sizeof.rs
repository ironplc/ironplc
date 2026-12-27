//! `SIZEOF`, a constant from the language's storage widths
//! (REQ-LOW-lowering-103).

use ironplc_dsl::core::Located;
use ironplc_dsl::textual::{Expr as AstExpr, ExprKind as AstExprKind};
use ironplc_ir::lowered::{Encoding, Expr, StringShape, TypeId, TypeKind, TypeTable};

use crate::{Lowered, Lowering, Unlowered};

impl Lowering<'_> {
    /// `SIZEOF(value)`, the expression `expr`: the size in bytes of the type
    /// of `value`, which is not evaluated, as a constant of the integer the
    /// analyzer recorded for the call. The size of a type's name is the one
    /// the analyzer gives it. A variable of a type whose size only a layout
    /// gives, such as a structure, is not lowered.
    pub(crate) fn sizeof(&mut self, expr: &AstExpr, value: &AstExpr) -> Lowered<Expr> {
        let ty = self.typed(expr)?.scalar()?;
        let size = if let AstExprKind::TypeName(name) = &value.kind {
            self.analysis.context().size_of_type(name)
        } else {
            let of = self.typed(value)?.ty;
            byte_size(self.program.types(), of)
        }
        .ok_or(Unlowered::NotYet)?;
        if !ty
            .integer_range()
            .is_some_and(|(min, max)| (min..=max).contains(&size))
        {
            return Err(Unlowered::NotYet);
        }
        Ok(Expr::integer(size, ty, expr.span())?)
    }
}

/// The size in bytes of a value of `ty`: a `BOOL` takes a byte, a string one code unit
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

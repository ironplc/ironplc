//! `SIZEOF`, a constant from the language's storage widths
//! (REQ-LOW-lowering-103).

use ironplc_analyzer::semantic_type::SemanticType;
use ironplc_dsl::core::Located;
use ironplc_dsl::textual::{Expr as AstExpr, ExprKind as AstExprKind};
use ironplc_dsl::type_id::TypeId as AnalyzerTypeId;
use ironplc_ir::lowered::{Encoding, Expr, StringShape, TypeId, TypeKind, TypeTable};

use crate::{Lowered, Lowering, Unlowered};

impl Lowering<'_> {
    /// `SIZEOF(value)`, the expression `expr`: the size in bytes of the type
    /// of `value`, which is not evaluated, as a constant of the integer the
    /// analyzer recorded for the call.
    pub(crate) fn sizeof(&mut self, expr: &AstExpr, value: &AstExpr) -> Lowered<Expr> {
        let ty = self.typed(expr)?.scalar()?;
        let size = if let AstExprKind::TypeName(name) = &value.kind {
            self.analysis
                .context()
                .size_of_type(name)
                .ok_or(Unlowered::NotYet)?
        } else {
            let of = value
                .expr_type
                .as_ref()
                .and_then(|ty| ty.type_id())
                .ok_or(Unlowered::NotYet)?;
            self.size_of_value(of)?
        };
        if !ty
            .integer_range()
            .is_some_and(|(min, max)| (min..=max).contains(&size))
        {
            return Err(Unlowered::NotYet);
        }
        Ok(Expr::integer(size, ty, expr.span())?)
    }

    /// The size in bytes of a value of the type `id`. An array takes its
    /// element's size for each element. A structure's size is the one the
    /// analyzer gives its name: it is that of the source's layout, with its
    /// padding, which is no backend's.
    fn size_of_value(&mut self, id: AnalyzerTypeId) -> Lowered<i128> {
        let context = self.analysis.context();
        let types = context.types();
        let attributes = types.get_by_id(id).ok_or(Unlowered::NotYet)?;
        match &attributes.representation {
            SemanticType::Array { dimensions, .. } => {
                // Without bounds, how many elements there are is not known.
                if dimensions.is_empty() {
                    return Err(Unlowered::NotYet);
                }
                let element = types.element_type(id).ok_or(Unlowered::NotYet)?;
                dimensions
                    .iter()
                    .try_fold(self.size_of_value(element)?, |size, dimension| {
                        let count = i128::from(dimension.upper) - i128::from(dimension.lower) + 1;
                        size.checked_mul(count)
                    })
                    .ok_or(Unlowered::NotYet)
            }
            SemanticType::Structure { .. } => {
                context.structure_size(id).map_err(|_| Unlowered::NotYet)
            }
            SemanticType::VariableLengthArray { .. }
            | SemanticType::FunctionBlock { .. }
            | SemanticType::Interface { .. }
            | SemanticType::Reference { .. } => Err(Unlowered::NotYet),
            SemanticType::Bool
            | SemanticType::Int { .. }
            | SemanticType::UInt { .. }
            | SemanticType::Real { .. }
            | SemanticType::Bytes { .. }
            | SemanticType::Time { .. }
            | SemanticType::Date { .. }
            | SemanticType::TimeOfDay { .. }
            | SemanticType::DateAndTime { .. }
            | SemanticType::String { .. }
            | SemanticType::Enumeration { .. }
            | SemanticType::Subrange { .. } => {
                let ty = self.lowered_type(id)?;
                byte_size(self.program.types(), ty).ok_or(Unlowered::NotYet)
            }
        }
    }
}

/// The size in bytes of a value of `ty`: a `BOOL` takes a byte, a string one
/// code unit more than its capacity, as CODESYS, TwinCAT and RuSTy store its
/// terminator, and an enumeration its underlying type's size. `None` for a
/// type that is not one value.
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
        TypeKind::Enumeration { underlying, .. } => byte_size(types, *underlying),
        TypeKind::String(StringShape { encoding, capacity }) => {
            let code_unit = match encoding {
                Encoding::Narrow => 1,
                Encoding::Wide => 2,
            };
            Some(code_unit * (i128::from(*capacity) + 1))
        }
        TypeKind::Array { .. }
        | TypeKind::Structure { .. }
        | TypeKind::FunctionBlock { .. }
        | TypeKind::Program { .. }
        | TypeKind::Reference { .. } => None,
    }
}

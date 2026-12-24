//! Places named in the source: a variable, a field of a structure, an
//! element of an array, and what a reference refers to.

use ironplc_dsl::core::{Id, Located, SourceSpan};
use ironplc_dsl::textual::{Expr as AstExpr, SymbolicVariableKind};
use ironplc_ir::lowered::{Expr, ExprKind, Field, FieldIdx, Place, Stmt};

use crate::variables::BodyFrame;
use crate::{Lowered, Lowering, Unlowered};

impl Lowering<'_> {
    /// The place `symbolic` names in the body of `frame`. The bits a bit or
    /// partial access selects are read from and written to a place rather
    /// than being one (`bits.rs`), and `THIS^`, `SUPER^` and an edge input
    /// of the body's instance are not lowered yet.
    pub(crate) fn symbolic_place(
        &mut self,
        frame: &BodyFrame,
        symbolic: &SymbolicVariableKind,
    ) -> Lowered<Place> {
        self.place_with(frame, symbolic, None)
    }

    /// The place `symbolic` names in the body of `frame`, with each of its
    /// subscripts that is not a constant evaluated once, into a temporary,
    /// by a statement added to `pins`. The place reads the temporaries, so
    /// it names the same element however often it is used after `pins` run,
    /// whatever those uses change in between.
    pub(crate) fn pinned_place(
        &mut self,
        frame: &BodyFrame,
        symbolic: &SymbolicVariableKind,
        pins: &mut Vec<Stmt>,
    ) -> Lowered<Place> {
        self.place_with(frame, symbolic, Some(pins))
    }

    /// The place `symbolic` names, as [`Self::symbolic_place`] gives it, or,
    /// given `pins`, as [`Self::pinned_place`] does.
    fn place_with(
        &mut self,
        frame: &BodyFrame,
        symbolic: &SymbolicVariableKind,
        mut pins: Option<&mut Vec<Stmt>>,
    ) -> Lowered<Place> {
        match symbolic {
            SymbolicVariableKind::Named(named) => {
                // A read of an edge input reads its trigger (`edge.rs`); a
                // place that names one is written or referred to.
                self.refuse_edge_input_place(frame, &named.name)?;
                self.named_place(frame, &named.name, &named.name.span())
            }
            SymbolicVariableKind::InList(in_list) => {
                self.list_place(&in_list.list, &in_list.name, &in_list.span())
            }
            SymbolicVariableKind::Structured(structured) => {
                let record = self.place_with(frame, &structured.record, pins)?;
                self.field_of(record, &structured.field, &structured.field.span())
            }
            SymbolicVariableKind::Array(array) => {
                let mut base =
                    self.place_with(frame, &array.subscripted_variable, pins.as_deref_mut())?;
                // A subscript of a reference to an array indexes the array it
                // refers to, as `r^[i]` does: a TwinCAT `REFERENCE TO`, and a
                // `REF_TO` the analyzer lets a subscript follow without `^`.
                if self.program.types().reference(base.ty()).is_some() {
                    base = self.program.deref(base, &array.span())?;
                }
                let mut subscripts = Vec::with_capacity(array.subscripts.len());
                for subscript in &array.subscripts {
                    let value = self.subscript(frame, subscript)?;
                    subscripts.push(match pins.as_deref_mut() {
                        Some(pins) => self.pinned(frame, value, pins, &subscript.span())?,
                        None => value,
                    });
                }
                Ok(self.program.index(base, subscripts, &array.span())?)
            }
            SymbolicVariableKind::Deref(deref) => {
                let reference = self.place_with(frame, &deref.variable, pins)?;
                Ok(self.program.deref(reference, &deref.span())?)
            }
            SymbolicVariableKind::BitAccess(_)
            | SymbolicVariableKind::PartialAccess(_)
            | SymbolicVariableKind::SelfRef(_) => Err(Unlowered::NotYet),
        }
    }

    /// The field `name` of the record at `record`, named at `span`. A record
    /// whose type has no field of that name is not lowered.
    pub(crate) fn field_of(&self, record: Place, name: &Id, span: &SourceSpan) -> Lowered<Place> {
        let (field, _) = self.field_named(&record, name).ok_or(Unlowered::NotYet)?;
        Ok(self.program.field(record, field, span)?)
    }

    /// The field `name` of the record at `record`, matched without regard to
    /// case as IEC identifiers are, with its index; `None` when the type of
    /// `record` is no record, or has no field of that name.
    pub(crate) fn field_named(&self, record: &Place, name: &Id) -> Option<(FieldIdx, &Field)> {
        let fields = self.program.types().fields(record.ty())?;
        let position = fields
            .iter()
            .position(|field| Id::from(&field.name.to_string()) == *name)?;
        let field = self.program.field_idx(record.ty(), position)?;
        Some((field, &fields[position]))
    }

    /// A subscript, a `DINT` (REQ-LOW-lowering-161). The analyzer converts a
    /// subscript of another type to `DINT`, by a checked conversion for a
    /// type that holds values a `DINT` does not (REQ-LOW-analyzer-162), and
    /// rejects a `BOOL` one (P4086). A subscript of another type the analyzer
    /// did not convert is a defect, which building the `Index` reports
    /// (REQ-LOW-lowering-094).
    fn subscript(&mut self, frame: &BodyFrame, subscript: &AstExpr) -> Lowered<Expr> {
        self.expr(frame, subscript)
    }

    /// `value`, a subscript written at `span`, when it is a constant;
    /// otherwise a read of a new temporary that a statement added to `pins`
    /// stores `value` in.
    fn pinned(
        &mut self,
        frame: &BodyFrame,
        value: Expr,
        pins: &mut Vec<Stmt>,
        span: &SourceSpan,
    ) -> Lowered<Expr> {
        if matches!(value.kind(), ExprKind::Const(_)) {
            return Ok(value);
        }
        let ty = self.kept_type(value.ty())?;
        let label = format!("SUBSCRIPT{}", pins.len() + 1);
        let temporary = self.kept_temporary(frame, label, ty, span)?;
        pins.push(
            self.program
                .assign(temporary.clone(), value, span.clone())?,
        );
        Ok(self.program.read(temporary, span.clone())?)
    }
}

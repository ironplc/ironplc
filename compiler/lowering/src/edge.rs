//! Edge inputs: a `VAR_INPUT` declared `R_EDGE` or `F_EDGE`
//! (`specs/design/lowered-program.md`, "Edge inputs").
//!
//! An edge input reads, in the body of the function block or program that
//! declares it, as the `Q` of an `R_TRIG` (or `F_TRIG`) whose `CLK` is the
//! value the input holds for the call: IEC 61131-3 gives an edge input the
//! meaning of the block written with a trigger instance per input, each
//! called with the input before the body runs, and the body's uses of the
//! input standing for the trigger's `Q`. Lowering writes that block:
//!
//! * the instance has a synthesized field for each edge input, an instance
//!   of the standard `R_TRIG` or `F_TRIG`, so the trigger's state belongs to
//!   the instance and lasts from one call to the next;
//! * the body's statements begin by storing the input in the trigger's `CLK`
//!   and calling the trigger, once on each call of the body;
//! * a read of the input in the body reads the trigger's `Q`.
//!
//! A block that `EXTENDS` another inherits its edge inputs and their
//! triggers as it inherits any field. A call of its instance runs its own
//! body and not the base's, so its body runs the inherited triggers, before
//! those of its own, and reads an inherited edge input as its trigger's `Q`.
//!
//! The trigger is the standard block itself, called as any other call of it
//! is, so an edge input detects edges exactly as `R_TRIG` and `F_TRIG` do,
//! including the first execution of `F_TRIG` that the behaviour policy
//! selects.
//!
//! The input itself holds the value the caller passed, as any other input
//! does: a call that omits it leaves the trigger the same value as before,
//! and the caller reads that value back as `inst.r`.
//!
//! Not lowered yet: a statement of the body that writes the input or takes a
//! reference to it, and a method of the block that names it. A method runs
//! without the trigger being called, so neither the input nor the trigger's
//! `Q` is plainly what it should read.

use ironplc_analyzer::symbol_environment::Resolution;
use ironplc_dsl::common::{EdgeDirection, TypeName};
use ironplc_dsl::core::{Id, Located, SourceSpan};
use ironplc_dsl::textual::{SymbolicVariableKind, Variable};
use ironplc_ir::lowered::{Declaration, Field, Place, Projection, Retention, Section, Stmt};

use crate::variables::BodyFrame;
use crate::{Lowered, Lowering, Unlowered};

/// The standard function block that detects `edge`.
fn trigger_block(edge: EdgeDirection) -> &'static str {
    match edge {
        EdgeDirection::Rising => "R_TRIG",
        EdgeDirection::Falling => "F_TRIG",
    }
}

/// The name of the field that holds the trigger of the edge input `input`:
/// `r.R_TRIG` for `r : BOOL R_EDGE`. No declared name contains a period, so
/// it is unique within the instance's type (REQ-LOW-lowering-028).
fn trigger_name(input: &Id, edge: EdgeDirection) -> String {
    format!("{input}.{}", trigger_block(edge))
}

/// What a name in a body is, as an edge input of the body's instance.
enum EdgeUse {
    /// No edge input.
    None,
    /// An edge input, named in the body of the block or program that
    /// declares it: the place of its trigger.
    OwnBody(Place),
    /// An edge input, named in a method of the block.
    Method,
}

impl Lowering<'_> {
    /// The synthesized field of the trigger of each edge input `inputs`
    /// holds, in the order they are declared: the name of each input, the
    /// span of its declaration, the edge it detects and its retention, which
    /// the trigger's state shares, so that the edge the trigger detects
    /// after a restart is between the values the input keeps
    /// (REQ-LOW-lowering-222).
    pub(crate) fn trigger_fields<'n>(
        &mut self,
        inputs: impl Iterator<Item = (&'n Id, EdgeDirection, Retention)>,
    ) -> Lowered<Vec<Field>> {
        let mut fields = Vec::new();
        for (input, edge, retention) in inputs {
            let block = TypeName::from(trigger_block(edge));
            let id = self
                .analysis
                .context()
                .types()
                .id_of(&block)
                .ok_or(Unlowered::NotYet)?;
            let ty = self.lowered_type(id)?;
            let field = Field::new(
                &trigger_name(input, edge),
                input.span(),
                Some(Section::Internal),
                ty,
            );
            fields.push(field.declared(None, retention, false));
        }
        Ok(fields)
    }

    /// The edge inputs the function block `block` inherits through
    /// `EXTENDS`, from the root of its chain down, each block's in the order
    /// it declares them, with the edge each detects. The body of `block`
    /// runs their triggers before those of its own (REQ-LOW-lowering-225).
    pub(crate) fn inherited_edge_inputs(&self, block: &TypeName) -> Vec<(Id, EdgeDirection)> {
        let types = self.analysis.context().types();
        let Some(block) = types.id_of(block) else {
            return Vec::new();
        };
        let bases: Vec<_> = types.inheritance_chain(block).skip(1).collect();
        bases
            .into_iter()
            .rev()
            .filter_map(|base| types.block_fields(base))
            .flatten()
            .filter_map(|field| Some((field.name.clone(), field.edge?)))
            .collect()
    }

    /// The statements that run the trigger of the edge input `input`, which
    /// detects `edge`, of the instance of the body of `frame`: the input
    /// stored in the trigger's `CLK`, then a call of the trigger. They come
    /// before the body's own statements (REQ-LOW-lowering-223).
    pub(crate) fn edge_trigger(
        &mut self,
        frame: &BodyFrame,
        input: &Id,
        edge: EdgeDirection,
    ) -> Lowered<Vec<Stmt>> {
        let span = input.span();
        let value = self.named_place(frame, input, &span)?;
        let trigger = self.trigger_of(frame, input, edge, &span)?;
        let clk = self.field_of(trigger.clone(), &Id::from("CLK"), &span)?;
        let value = self.read(value, span.clone())?;
        Ok(vec![
            self.program.assign(clk, value, span.clone())?,
            self.program.fb_call(trigger, span)?,
        ])
    }

    /// The field of the instance of the body of `frame` that holds the
    /// trigger of the edge input `input`, which detects `edge`, as one of
    /// the body's declarations: right after the input's own, so that a
    /// backend lays it out with the instance's other fields
    /// (REQ-LOW-lowering-222).
    pub(crate) fn trigger_declaration(
        &mut self,
        frame: &BodyFrame,
        input: &Id,
        edge: EdgeDirection,
    ) -> Lowered<Declaration> {
        let trigger = self.trigger_of(frame, input, edge, &input.span())?;
        match trigger.path() {
            [Projection::Deref, Projection::Field(field)] => Ok(Declaration::Field(*field)),
            _ => Err(Unlowered::NotYet),
        }
    }

    /// The place a read of `variable` in the body of `frame` reads, when it
    /// names an edge input of the body's instance: the `Q` of the input's
    /// trigger (REQ-LOW-lowering-224). `None` for any other variable, whose
    /// place a read reads. An edge input named in a method is not lowered
    /// yet.
    pub(crate) fn edge_input_read(
        &mut self,
        frame: &BodyFrame,
        variable: &Variable,
    ) -> Lowered<Option<Place>> {
        let Variable::Symbolic(SymbolicVariableKind::Named(named)) = variable else {
            return Ok(None);
        };
        match self.edge_use(frame, &named.name) {
            EdgeUse::None => Ok(None),
            EdgeUse::OwnBody(trigger) => {
                let q = self.field_of(trigger, &Id::from("Q"), &named.name.span())?;
                Ok(Some(q))
            }
            EdgeUse::Method => Err(Unlowered::NotYet),
        }
    }

    /// Fails, as not lowered yet, when `name` in the body of `frame` names an
    /// edge input of the body's instance: the place of an edge input is
    /// written or referred to only by a statement or a method that lowering
    /// does not express yet.
    pub(crate) fn refuse_edge_input_place(&mut self, frame: &BodyFrame, name: &Id) -> Lowered<()> {
        match self.edge_use(frame, name) {
            EdgeUse::None => Ok(()),
            EdgeUse::OwnBody(_) | EdgeUse::Method => Err(Unlowered::NotYet),
        }
    }

    /// What `name` in the body of `frame` is as an edge input: a field of the
    /// body's instance that has a trigger, one its block or program declares
    /// or one its block inherits (REQ-LOW-lowering-225), named in the body
    /// of its block or program, or in a method of it.
    fn edge_use(&mut self, frame: &BodyFrame, name: &Id) -> EdgeUse {
        let Some(instance) = frame.instance.as_ref() else {
            return EdgeUse::None;
        };
        let decl = match self
            .analysis
            .context()
            .symbols()
            .resolve_variable(name, &frame.scope)
        {
            Resolution::Variable { decl, .. } => decl,
            Resolution::GlobalNotVisible { .. }
            | Resolution::NotAVariable
            | Resolution::Ambiguous(_)
            | Resolution::Undeclared => return EdgeUse::None,
        };
        if !self.is_field_of(instance, &decl) {
            return EdgeUse::None;
        }
        let trigger = [EdgeDirection::Rising, EdgeDirection::Falling]
            .into_iter()
            .find_map(|edge| {
                let field = Id::from(&trigger_name(&decl.name, edge));
                self.field_of(instance.root.clone(), &field, &name.span())
                    .ok()
            });
        match trigger {
            None => EdgeUse::None,
            Some(_) if frame.scope != *instance.scope() => EdgeUse::Method,
            Some(trigger) => EdgeUse::OwnBody(trigger),
        }
    }

    /// The trigger of the edge input `input`, which detects `edge`, of the
    /// instance of the body of `frame`.
    fn trigger_of(
        &mut self,
        frame: &BodyFrame,
        input: &Id,
        edge: EdgeDirection,
        span: &SourceSpan,
    ) -> Lowered<Place> {
        let instance = frame.instance.as_ref().ok_or(Unlowered::NotYet)?;
        let field = Id::from(&trigger_name(input, edge));
        self.field_of(instance.root.clone(), &field, span)
    }
}

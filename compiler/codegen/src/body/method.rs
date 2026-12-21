//! Emits a lowered call of a method.
//!
//! A method's call passes a `Ref` to the receiver first, for the method's
//! instance parameter (REQ-LOW-lowering-076). This backend emits the
//! receiver's instance pushed with `FB_LOAD_INSTANCE`, each input, then
//! `METHOD_CALL`, which copies the instance's fields in and out around the
//! body, as "One field model per body" requires until issue 2120 lands. The
//! call leaves the instance on the stack beneath the result, if any. A
//! method leaves its outputs in its own variables, as a function does.
//!
//! The backend reaches the receiver as a variable the layout keeps, and
//! finds the method in its layout by the names of its block and itself. A method a block inherits is
//! the method of the block that declares it.
//!
//! A call through `THIS^` or `SUPER^` passes the instance the calling body,
//! a function block's or a method's, runs on (REQ-LOW-lowering-221). That
//! instance's fields are in the copy slots of the calling block while the
//! body runs, and the instance in the data region does not hold them until
//! the body returns. So `METHOD_CALL` copies no field, and the method runs
//! on the copy slots the calling body reads and writes: a method of the
//! calling block, or the block's copy of a method it inherits
//! (`layout/copies.rs`, REQ-LOW-codegen-222). The calling block is the
//! block of the body being compiled, or the one a copy runs for.
//!
//! `METHOD_CALL` names how many fields it copies by a byte. The layout
//! reports a block with more fields than that as P9997 (REQ-LOW-codegen-191),
//! so every block a call reaches fits.

use std::collections::HashMap;

use ironplc_container::{FunctionId, VarIndex};
use ironplc_ir::lowered::Program;
use ironplc_ir::lowered::{Arg, Place as LoweredPlace, PouId, Projection, VarId};
use ironplc_ir::Diagnostic;
use ironplc_ir::SourceSpan;

use super::call_args::{emit_passed, passes};
use super::current_pou;
use super::nested_instance::{emit_load, nested_instance, NestedInstance};
use super::place::{instance_access, LoweredSubscript};
use crate::body_order::block_of;
use crate::compile::{CompileContext, ParamPassing, StringVarInfo, UserFbTypeInfo};
use crate::emit::Emitter;
use crate::held_instances::{reached_access, InstanceAt};

/// The receiver of a method's call, as this backend's layout knows it.
enum Receiver<'l> {
    /// An instance the layout keeps as a variable, one a field of the
    /// calling block holds, or an element of an array of instances, here,
    /// whose fields `METHOD_CALL` copies in and out.
    Instance(InstanceAt<LoweredSubscript<'l>>),
    /// An instance that a field holds (`a.drive`, `drive.inner`), reached
    /// through the instance that holds it, whose fields `METHOD_CALL` copies
    /// in and out.
    Nested(NestedInstance),
    /// The instance the calling body runs on, whose fields are in the copy
    /// slots of the calling block.
    Body,
}

/// A call of a method, as this backend's layout knows it: the receiver's
/// instance, and the method.
pub(super) struct MethodSite<'l> {
    receiver: Receiver<'l>,
    function_id: FunctionId,
    /// Where the method's block's fields start, and how many there are.
    field_var_off: VarIndex,
    num_fields: u8,
    /// Where the method's own parameters start, and how many it has.
    param_var_off: VarIndex,
    num_params: u16,
    pub(super) has_return_value: bool,
    /// How a call passes each input, in order.
    params: Vec<ParamPassing>,
    /// The slot of each output.
    pub(super) outputs: HashMap<VarId, VarIndex>,
    /// Where each string output is in the data region.
    pub(super) string_outputs: HashMap<VarId, StringVarInfo>,
}

impl MethodSite<'_> {
    /// Whether `inputs` are one for each of the method's inputs, each passed
    /// as its parameter takes it. A call of a method with a `VAR_IN_OUT` is
    /// not supported yet (P9999).
    pub(super) fn takes<'s>(&self, inputs: impl ExactSizeIterator<Item = &'s Arg>) -> bool {
        let in_out = self
            .params
            .iter()
            .any(|param| matches!(param, ParamPassing::Reference));
        !in_out && passes(&self.params, inputs)
    }
}

/// The call of the method `pou` with `args`, whose first is a `Ref` to the
/// receiver: an instance this backend reaches as a variable, or one that a
/// field of the block whose body it compiles holds, of the block whose
/// method `pou` is or of a block that extends it. `None` when `pou` is no
/// method, or this backend does not reach the receiver or the method.
pub(super) fn method_site<'l>(
    lowering: &'l Program,
    ctx: &CompileContext,
    pou: PouId,
    args: &'l [Arg],
) -> Option<MethodSite<'l>> {
    let Some(Arg::Ref(receiver)) = args.first() else {
        return None;
    };
    let (receiver, block, num_fields) = match calling_block(lowering, ctx, receiver) {
        // The instance the calling body runs on: the calling block's method
        // or copy runs on its copy slots.
        Some(calling) => (Receiver::Body, calling, 0),
        // The lowered call may pass an instance of a block that extends the
        // method's (REQ-LOW-ir-176). Its copy slots begin with those of the
        // method's block, in that block's order, so `METHOD_CALL` copies the
        // fields the method's block declares from the start of the instance
        // (REQ-LOW-codegen-178).
        None => {
            let block = ctx.user_fb_type(lowering.pous().method_of(pou)?)?;
            let instance = instance_access(lowering, ctx, receiver)
                .and_then(|instance| reached_access(ctx, &instance))
                .map(|instance| Receiver::Instance(instance.at));
            // An instance a field holds. One through a reference is not
            // reached: the instance it refers to may be the one whose body
            // is running, whose fields are in its block's copy slots until
            // the body returns, which `METHOD_CALL` would copy over
            // (issue 2120).
            let instance = match instance {
                Some(instance) => instance,
                None => Receiver::Nested(nested_instance(lowering, ctx, receiver)?.0),
            };
            (instance, block, block.num_fields)
        }
    };
    let method = block.methods.get(&pou)?;
    Some(MethodSite {
        receiver,
        function_id: method.function_id,
        field_var_off: VarIndex::new(block.var_offset),
        num_fields: u8::try_from(num_fields).ok()?,
        param_var_off: VarIndex::new(method.param_var_off),
        num_params: method.num_params,
        has_return_value: method.has_return_value,
        params: method.params.clone(),
        outputs: method.outputs.clone(),
        string_outputs: method.string_outputs.clone(),
    })
}

/// Emits the call `site` with `inputs`, at `span`: the instance, each
/// input, then `METHOD_CALL`, which leaves the instance on the stack beneath
/// the result, if any.
pub(super) fn emit_method_call<'s>(
    emitter: &mut Emitter,
    ctx: &mut CompileContext,
    lowering: &Program,
    site: &MethodSite,
    inputs: impl IntoIterator<Item = &'s Arg>,
    span: &SourceSpan,
) -> Result<(), Diagnostic> {
    match &site.receiver {
        Receiver::Instance(instance) => instance.emit_load(emitter, ctx)?,
        Receiver::Nested(instance) => emit_load(emitter, instance, &[]),
        // `METHOD_CALL` copies no field of the caller's instance, so what
        // stands for the instance is never read.
        Receiver::Body => {
            let zero = ctx.add_i32_constant(0);
            emitter.emit_load_const_i32(zero);
        }
    }
    emit_passed(emitter, ctx, lowering, &site.params, inputs, span)?;
    ctx.record_call_edge(site.function_id);
    let stack_depth = ctx.function_stack_depth(site.function_id, span)?;
    emitter.emit_method_call(
        site.function_id,
        site.field_var_off,
        site.num_fields,
        site.param_var_off,
        site.num_params,
        site.has_return_value,
        stack_depth,
    );
    Ok(())
}

/// The block whose copy slots hold the fields of `receiver` while the body
/// being compiled runs: the block the body, or the copy being compiled, runs
/// for, when `receiver` is the instance the body runs on (`this^`); `None`
/// for any other receiver.
fn calling_block<'c>(
    lowering: &Program,
    ctx: &'c CompileContext,
    receiver: &LoweredPlace,
) -> Option<&'c UserFbTypeInfo> {
    let pou = current_pou(ctx)?;
    let parts = lowering.parts(pou)?;
    let whole_instance = matches!(receiver.path(), [Projection::Deref]);
    if parts.instance != Some(receiver.root()) || !whole_instance {
        return None;
    }
    let block = match &ctx.copy {
        Some(copy) => copy.block,
        None => block_of(lowering, pou)?,
    };
    ctx.user_fb_type(block)
}

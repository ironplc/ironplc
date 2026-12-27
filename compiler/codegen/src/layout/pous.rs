//! The reachable POUs of a lowered program and the variables of each, as
//! the layout walks them ([`super::declarations`]): the globals that have
//! storage, each POU's container function, the copy slots and frame of a
//! function block, and the frame of a function or method, with the name each
//! variable is recorded under.

use ironplc_container::FunctionId;
use ironplc_ir::execution::{GlobalId, GlobalKind, GlobalScope};
use ironplc_ir::lowered::{
    Declaration, Field, FieldIdx, PouId, PouKind, Program, Section, TypeId, TypeKind, TypeTable,
    VarId,
};
use ironplc_ir::{Diagnostic, Label};
use ironplc_ir::{Id, SourceSpan};

use crate::access::{Named, Stored};
use crate::body_order::{bodies_called, BodyKey};

/// The variables of the globals that have storage, in the execution
/// model's order, the compiler-provided ones first, each with whether the
/// compiler provides it.
///
/// A resource's `VAR_GLOBAL` is visible only to the programs of that
/// resource (IEC 61131-3, 2.7.1), so only the resource that runs the program
/// instance gives its globals storage; another resource's have none.
pub(crate) fn globals(lowering: &Program) -> Vec<(VarId, bool)> {
    let bindings = lowering.bindings();
    let execution = lowering.execution();
    let running: Vec<GlobalId> = execution
        .configurations()
        .iter()
        .flat_map(|configuration| &configuration.resources)
        .filter(|resource| resource.tasks.iter().any(|task| !task.instances.is_empty()))
        .flat_map(|resource| resource.globals.iter().copied())
        .collect();
    execution
        .globals()
        .filter_map(|(id, global)| {
            let system = match global.kind {
                GlobalKind::System(_) => true,
                GlobalKind::Declared(GlobalScope::TopLevel | GlobalScope::Configuration)
                | GlobalKind::Static => false,
                GlobalKind::Declared(GlobalScope::Resource) if running.contains(&id) => false,
                GlobalKind::Declared(GlobalScope::Resource) => return None,
            };
            Some((bindings.global(id)?, system))
        })
        .collect()
}

/// The span of the name of each POU whose source file the debug section's
/// `SOURCE_FILE_TABLE` lists, in the order it lists them: the program the
/// container runs, the POU `program`, then each function, then each function
/// block.
pub(crate) fn source_spans(
    lowering: &Program,
    program: PouId,
) -> Result<Vec<SourceSpan>, Diagnostic> {
    let spans = Pous::of(lowering, program).and_then(|pous| {
        let table = lowering.pous();
        std::iter::once(pous.program)
            .chain(pous.functions.iter().copied())
            .chain(pous.blocks.iter().copied())
            .map(|pou| Some(table.name(pou)?.span()))
            .collect()
    });
    spans.ok_or_else(|| {
        Diagnostic::internal_error_at(Label::span(
            SourceSpan::default(),
            "The lowered program does not run the program it binds",
        ))
    })
}

/// The reachable POUs of a lowered program and the container function id
/// each body takes: each function block's from 2, then each function's,
/// then each method's.
pub(super) struct Pous {
    pub(super) program: PouId,
    pub(super) functions: Vec<PouId>,
    pub(super) blocks: Vec<PouId>,
    /// Each method, with the block it belongs to, in block order.
    pub(super) methods: Vec<(PouId, PouId)>,
    /// Each block's copy of each method it inherits that one of its bodies
    /// calls on the instance it runs on, with the block, in block order
    /// (REQ-LOW-codegen-222).
    pub(super) copies: Vec<(PouId, PouId)>,
}

impl Pous {
    /// The POUs of `lowering`, whose program the container runs is the POU
    /// `program`.
    pub(super) fn of(lowering: &Program, program: PouId) -> Option<Self> {
        let table = lowering.pous();
        let mut found = None;
        let mut functions = Vec::new();
        let mut blocks = Vec::new();
        let mut methods = Vec::new();
        for pou in table.ids() {
            // A standard function block has no declaration of its own.
            let Some(parts) = lowering.parts(pou) else {
                continue;
            };
            match parts.kind {
                PouKind::Program => {
                    if pou == program {
                        found = Some(pou);
                    }
                }
                PouKind::Function => functions.push(pou),
                PouKind::FunctionBlock => blocks.push(pou),
                PouKind::Method => methods.push((table.method_of(pou)?, pou)),
            }
        }
        // Each block's methods follow every block's body and every
        // function's, in the order of the blocks.
        let mut ordered = Vec::with_capacity(methods.len());
        for block in &blocks {
            ordered.extend(methods.iter().filter(|(of, _)| of == block));
        }
        let mut copies = Vec::new();
        for block in &blocks {
            let own = ordered.iter().filter(|(of, _)| of == block);
            copies.extend(copied(lowering, *block, own.map(|(_, method)| *method)));
        }
        Some(Self {
            program: found?,
            functions,
            blocks,
            methods: ordered,
            copies,
        })
    }

    /// Each function, with its function id.
    pub(super) fn functions(&self) -> impl Iterator<Item = (FunctionId, PouId)> + '_ {
        let base = 2 + self.blocks.len() as u16;
        (base..)
            .map(FunctionId::new)
            .zip(self.functions.iter().copied())
    }

    /// Each function block, with the function id of its body.
    pub(super) fn blocks(&self) -> impl Iterator<Item = (FunctionId, PouId)> + '_ {
        (2_u16..)
            .map(FunctionId::new)
            .zip(self.blocks.iter().copied())
    }

    /// Each method of `block`, with its function id.
    pub(super) fn methods(&self, block: PouId) -> impl Iterator<Item = (FunctionId, PouId)> + '_ {
        let base = 2 + (self.blocks.len() + self.functions.len()) as u16;
        (base..)
            .map(FunctionId::new)
            .zip(self.methods.iter())
            .filter(move |(_, (of, _))| *of == block)
            .map(|(id, (_, method))| (id, *method))
    }

    /// Each copy of an inherited method that `block` takes, with its
    /// function id: those follow every method's.
    pub(super) fn copies(&self, block: PouId) -> impl Iterator<Item = (FunctionId, PouId)> + '_ {
        let base = 2 + (self.blocks.len() + self.functions.len() + self.methods.len()) as u16;
        (base..)
            .map(FunctionId::new)
            .zip(self.copies.iter())
            .filter(move |(_, (of, _))| *of == block)
            .map(|(id, (_, method))| (id, *method))
    }
}

/// The methods `block` inherits that it takes a copy of: each that the
/// block's body, one of its `own` methods or one of its copies calls on the
/// instance it runs on, in the order they are first reached.
fn copied(
    lowering: &Program,
    block: PouId,
    own: impl Iterator<Item = PouId>,
) -> Vec<(PouId, PouId)> {
    let mut work: Vec<BodyKey> = std::iter::once(block)
        .chain(own)
        .map(|pou| BodyKey {
            pou,
            copy_for: None,
        })
        .collect();
    work.reverse();
    let mut copied = Vec::new();
    while let Some(key) = work.pop() {
        for callee in bodies_called(lowering, key) {
            if callee.copy_for == Some(block) && !copied.contains(&(block, callee.pou)) {
                copied.push((block, callee.pou));
                work.push(callee);
            }
        }
    }
    copied
}

/// The variable `var`, by its name.
pub(crate) fn named(lowering: &Program, var: VarId) -> Option<Named> {
    let name = lowering.variables().get(var)?.name();
    Some(Named {
        stored: Stored::Var(var),
        name: Id::from(&name.to_string()).with_position(name.span()),
    })
}

/// The field `idx` of an instance of `instance`, which is `field`, by its
/// name.
pub(crate) fn named_field(instance: TypeId, idx: FieldIdx, field: &Field) -> Named {
    Named {
        stored: Stored::Field(instance, idx),
        name: Id::from(&field.name.to_string()).with_position(field.name.span()),
    }
}

/// The type of the instance the body of `pou` works on, a program or a
/// function block.
pub(crate) fn instance_type(types: &TypeTable, pou: PouId) -> Option<TypeId> {
    types.iter().find_map(|(ty, entry)| match &entry.kind {
        TypeKind::Program { body, .. } | TypeKind::FunctionBlock { body, .. } => {
            (*body == pou).then_some(ty)
        }
        TypeKind::Bool
        | TypeKind::Integer { .. }
        | TypeKind::BitString { .. }
        | TypeKind::Real { .. }
        | TypeKind::Temporal { .. }
        | TypeKind::Enumeration { .. }
        | TypeKind::Subrange { .. }
        | TypeKind::String(_)
        | TypeKind::Array { .. }
        | TypeKind::Structure { .. }
        | TypeKind::Reference { .. } => None,
    })
}

/// The fields of the function block `pou` that its copy slots hold, each
/// with its index ([`block_copy_slots`]).
pub(super) fn copy_slots(lowering: &Program, pou: PouId) -> Option<Vec<(FieldIdx, &Field)>> {
    let types = lowering.types();
    block_copy_slots(types, instance_type(types, pou)?)
}

/// The fields of the function block type `block` that its copy slots hold,
/// each with its index: those of its base first, as the base's copy slots
/// hold them, then its own inputs, then its `VAR_IN_OUT`s, each a reference
/// (REQ-LOW-lowering-232), then its outputs, then its locals, then
/// the fields lowering synthesized for it, such as the trigger of an edge
/// input, each in declaration order. A base's copy slots are then the first of the
/// block's, so a call of a method the block inherits copies the fields the
/// base's layout puts there (REQ-LOW-ir-176).
pub(super) fn block_copy_slots(
    types: &TypeTable,
    block: TypeId,
) -> Option<Vec<(FieldIdx, &Field)>> {
    let TypeKind::FunctionBlock { fields, base, .. } = types.kind(block)? else {
        return None;
    };
    let (mut slots, inherited) = match base {
        Some(base) => (block_copy_slots(types, *base)?, types.fields(*base)?.len()),
        None => (Vec::new(), 0),
    };
    for section in [
        Section::Input,
        Section::InOut,
        Section::Output,
        Section::Local,
        Section::Internal,
    ] {
        for (position, field) in fields.iter().enumerate().skip(inherited) {
            if field.section == Some(section) {
                slots.push((types.field_idx(block, position)?, field));
            }
        }
    }
    Some(slots)
}

/// The place of the field `field` among the copy slots of the function
/// block type `block` ([`block_copy_slots`]). `None` when `block` is not a
/// function block, or keeps no copy slot for the field.
pub(crate) fn copy_slot_position(
    types: &TypeTable,
    block: TypeId,
    field: FieldIdx,
) -> Option<usize> {
    block_copy_slots(types, block)?
        .iter()
        .position(|(idx, _)| *idx == field)
}

/// The slots of the frame of the function block `pou`, in the order they
/// run, each with the name it is recorded under, its type and its section:
/// its copy slots ([`copy_slots`]), which a call copies the instance's
/// fields into and back out of, then one for each of its `VAR_TEMP`, in
/// declaration order, which a call copies to and from no instance. Every
/// variable a block declares is a field of its instance but its
/// `VAR_TEMP` (REQ-LOW-lowering-170).
pub(super) fn block_frame(
    lowering: &Program,
    pou: PouId,
) -> Option<Vec<(Named, TypeId, Option<Section>)>> {
    let block_type = instance_type(lowering.types(), pou)?;
    let mut slots = Vec::new();
    for (idx, field) in copy_slots(lowering, pou)? {
        slots.push((named_field(block_type, idx, field), field.ty, field.section));
    }
    for declaration in lowering.declarations(pou)? {
        if let Declaration::Variable(var) = declaration {
            let variable = lowering.variables().get(*var)?;
            if variable.section() == Section::Temporary {
                slots.push((
                    named(lowering, *var)?,
                    variable.ty(),
                    Some(Section::Temporary),
                ));
            }
        }
    }
    Some(slots)
}

/// The variables of a function or method, in the order their slots run.
pub(super) struct Frame {
    /// Its `VAR_INPUT` and `VAR_IN_OUT`, then its `VAR_OUTPUT`, `VAR` and
    /// `VAR_TEMP`, each in declaration order.
    pub(super) variables: Vec<VarId>,
    /// Its result; `None` for a method that returns none.
    pub(super) result: Option<VarId>,
}

/// The variables of the function or method `pou`.
pub(super) fn frame(lowering: &Program, pou: PouId) -> Option<Frame> {
    let variables = lowering.variables();
    let mut inputs = Vec::new();
    let mut rest = Vec::new();
    for declaration in lowering.declarations(pou)? {
        let var = match declaration {
            Declaration::Variable(var) => *var,
            Declaration::Field(_) | Declaration::External(_) => continue,
        };
        match variables.get(var)?.section() {
            Section::Input | Section::InOut => inputs.push(var),
            Section::Output | Section::Local | Section::Temporary => rest.push(var),
            Section::Global | Section::Instance | Section::Internal => {}
        }
    }
    inputs.extend(rest);
    Some(Frame {
        variables: inputs,
        result: lowering.result(pou),
    })
}

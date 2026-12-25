//! Finds every write in a library and resolves it to the declaration it
//! reaches.
//!
//! What counts as a write, and how a write is resolved, is specified in
//! `specs/design/constant-variable-inference.md`. The collector is
//! conservative in one direction only: a write it cannot resolve to one
//! declaration blocks every declaration of that name.
use std::collections::{HashMap, HashSet};
use std::convert::Infallible;

use ironplc_dsl::common::*;
use ironplc_dsl::configuration::*;
use ironplc_dsl::core::Id;
use ironplc_dsl::scope::ScopeNode;
use ironplc_dsl::sfc::ActionAssociation;
use ironplc_dsl::textual::*;
use ironplc_dsl::visitor::Visitor;

use crate::callee_resolution::{
    instance_type, receiver_block, CallParameters, FunctionBlocks, ParameterSection,
};
use crate::function_environment::FunctionEnvironment;
use crate::symbol_environment::{
    Resolution, ScopeKind, ScopePath, ScopeTracker, SymbolEnvironment,
};
use crate::type_environment::TypeEnvironment;

/// The writes of a library, and its `VAR_GLOBAL` names with whether every
/// declaration of that name could be marked `CONSTANT`.
pub(crate) struct CollectedWrites {
    pub(crate) written: Writes,
    pub(crate) globals: HashMap<Id, bool>,
}

/// Finds every write in `lib`.
pub(crate) fn collect(
    lib: &Library,
    type_environment: &TypeEnvironment,
    function_environment: &FunctionEnvironment,
    symbol_environment: &SymbolEnvironment,
) -> CollectedWrites {
    let function_blocks = FunctionBlocks::from_library(lib, type_environment);
    let mut collector = WriteCollector {
        function_blocks: &function_blocks,
        type_environment,
        function_environment,
        symbol_environment,
        scope: ScopeTracker::default(),
        written: Writes::default(),
        kind: WriteKind::Other,
        globals: HashMap::new(),
    };
    let Ok(()) = collector.walk(lib);
    CollectedWrites {
        written: collector.written,
        globals: collector.globals,
    }
}

/// Whether a declaration may be marked as far as its initializer goes: it
/// carries a value, and the value is one `rule_var_decl_const_initialized`
/// accepts on a `CONSTANT` declaration without further checking.
///
/// A structure `CONSTANT` must initialize every field without a type
/// default, which a never-written variable need not do; a reference's
/// constancy says nothing about its target.
pub(crate) fn may_be_constant(init: &InitialValueAssignmentKind) -> bool {
    init.has_initial_value()
        && !matches!(
            init,
            InitialValueAssignmentKind::Structure(_) | InitialValueAssignmentKind::Reference(_)
        )
}

/// The scope of the declarations directly inside the unit `name`.
pub(crate) fn unit_scope(name: &Id) -> ScopeKind {
    ScopeKind::Named(ScopePath::from(name.clone()))
}

/// How a statement or declaration writes a variable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WriteKind {
    /// The target of `v := e`.
    Assignment,
    /// The control variable of a `FOR` loop.
    ForControl,
    /// The target of an output binding `q => v`.
    OutputBinding,
    /// An argument bound to a `VAR_IN_OUT` parameter.
    InOutArgument,
    /// An argument the collector cannot bind to a parameter: an unknown
    /// callee, an unknown name, or more arguments than parameters.
    UnboundArgument,
    /// The operand of `REF` or `ADR`, whose address is taken.
    AddressTaken,
    /// A member a function-block instance initializer sets:
    /// `inst : FB := (count := 5)` sets the block's `count`.
    MemberInitializer,
    /// A function-block instance being invoked without inputs, or the
    /// receiver of a method.
    Invocation,
    /// A function-block instance invoked with inputs, which the call stores
    /// in the instance: `fb(IN := x)` sets `fb.IN`.
    InvocationWithInputs,
    /// Anything else: an initializer, an access path, an action association.
    Other,
}

/// One write the collector resolved to exactly one declaration.
#[derive(Clone, Debug)]
pub(crate) struct WriteSite {
    /// The scope of the declaration the write reaches. A write through a
    /// `VAR_EXTERNAL` keeps the scope of the `VAR_EXTERNAL`, not that of its
    /// global, so its qualifier is the one the write sees.
    pub(crate) declaration: ScopeKind,
    /// The written name, as it appears at the write; its span is the write.
    pub(crate) name: Id,
    pub(crate) kind: WriteKind,
}

/// The declarations the program writes.
#[derive(Default)]
pub(crate) struct Writes {
    /// Declarations resolved exactly: the scope that declares the variable
    /// the write changes (the global, for a write through a `VAR_EXTERNAL`),
    /// and its name.
    pub(crate) resolved: HashSet<(ScopeKind, Id)>,
    /// Names written through a path that does not resolve to one
    /// declaration; every declaration of the name counts as written.
    pub(crate) any_scope: HashSet<Id>,
    /// Every write in `resolved`, where it is and how it writes.
    pub(crate) sites: Vec<WriteSite>,
}

impl Writes {
    pub(crate) fn contains(&self, scope: &ScopeKind, name: &Id) -> bool {
        self.any_scope.contains(name) || self.resolved.contains(&(scope.clone(), name.clone()))
    }
}

/// Gathers every declaration the library can write, and the global
/// declarations the marking has to keep consistent with their externals.
struct WriteCollector<'a> {
    function_blocks: &'a FunctionBlocks<'a>,
    type_environment: &'a TypeEnvironment,
    function_environment: &'a FunctionEnvironment,
    symbol_environment: &'a SymbolEnvironment,
    /// The declaration the walk is inside.
    scope: ScopeTracker,
    written: Writes,
    /// How the write being marked writes.
    kind: WriteKind,
    /// `VAR_GLOBAL` names, with whether every declaration of that name
    /// qualifies to be marked.
    globals: HashMap<Id, bool>,
}

impl WriteCollector<'_> {
    fn current_scope(&self) -> ScopeKind {
        self.scope.current()
    }

    /// The function block type of the instance `name` names here.
    fn instance_type(&self, name: &Id) -> Option<TypeName> {
        instance_type(
            name,
            &self.current_scope(),
            self.symbol_environment,
            self.type_environment,
        )
    }

    /// The scope whose declaration a bare `name` reaches from the current
    /// scope: the innermost enclosing unit that declares it, then the
    /// `EXTENDS` chain of the enclosing function block, then the globals. A
    /// `VAR_EXTERNAL` declaration keeps its own scope; `mark` asks which
    /// variable the write changes.
    fn declaring_scope(&self, name: &Id) -> ScopeKind {
        let symbol = self.symbol_environment.find(name, &self.current_scope());
        match symbol {
            Some(symbol) if symbol.scope != ScopeKind::Global => symbol.scope.clone(),
            _ => self
                .symbol_environment
                .self_type(&self.current_scope(), SelfRefKind::This)
                .and_then(|block| self.function_blocks.declaring_block(&block, name))
                .map(|block| unit_scope(&block.name.id))
                .unwrap_or(ScopeKind::Global),
        }
    }

    /// Runs `mark` with every write it records taken to be of `kind`.
    fn marking_as(&mut self, kind: WriteKind, mark: impl FnOnce(&mut Self)) {
        let outer = std::mem::replace(&mut self.kind, kind);
        mark(self);
        self.kind = outer;
    }

    fn mark(&mut self, name: &Id) {
        let declaration = self.declaring_scope(name);
        // The variable the write changes is the one the name resolves to:
        // the global, for a write through a `VAR_EXTERNAL`.
        let written = match self.symbol_environment.resolve_variable(name, &declaration) {
            Resolution::Variable { decl, .. } | Resolution::GlobalNotVisible { decl, .. } => {
                decl.scope
            }
            Resolution::NotAVariable | Resolution::Ambiguous(_) | Resolution::Undeclared => {
                declaration.clone()
            }
        };
        self.record(declaration, written, name);
    }

    fn mark_resolved(&mut self, scope: ScopeKind, name: &Id) {
        self.record(scope.clone(), scope, name);
    }

    /// Records a write of `name` whose declaration is in `declaration` and
    /// that changes the variable declared in `written`.
    fn record(&mut self, declaration: ScopeKind, written: ScopeKind, name: &Id) {
        self.written.sites.push(WriteSite {
            declaration,
            name: name.clone(),
            kind: self.kind,
        });
        self.written.resolved.insert((written, name.clone()));
    }

    fn mark_any_scope(&mut self, name: &Id) {
        self.written.any_scope.insert(name.clone());
    }

    /// Marks the member `field` of an instance of `fb_type`, on the block in
    /// the `EXTENDS` chain that declares it. A member of a standard-library
    /// block is not a declaration and needs no mark.
    fn mark_member(&mut self, fb_type: &TypeName, field: &Id) {
        if let Some(block) = self.function_blocks.declaring_block(fb_type, field) {
            self.mark_resolved(unit_scope(&block.name.id), field);
        }
    }

    fn mark_variable(&mut self, variable: &Variable) {
        match variable {
            Variable::Direct(_) => {}
            Variable::Symbolic(kind) => self.mark_symbolic(kind),
        }
    }

    /// Marks the root variable of an access chain, and every function-block
    /// member the chain passes through: `inst.count := 5` writes the block's
    /// `count`, not only the instance `inst`.
    fn mark_symbolic(&mut self, kind: &SymbolicVariableKind) {
        match kind {
            SymbolicVariableKind::Named(named) => self.mark(&named.name),
            SymbolicVariableKind::Array(array) => self.mark_symbolic(&array.subscripted_variable),
            SymbolicVariableKind::BitAccess(bit) => self.mark_symbolic(&bit.variable),
            SymbolicVariableKind::PartialAccess(partial) => self.mark_symbolic(&partial.variable),
            SymbolicVariableKind::Deref(deref) => self.mark_symbolic(&deref.variable),
            SymbolicVariableKind::Structured(structured) => {
                self.mark_field(&structured.record, &structured.field);
                self.mark_symbolic(&structured.record);
            }
            SymbolicVariableKind::SelfRef(_) => {}
            // A list's variable is declared in the list's scope, whichever
            // body writes it.
            SymbolicVariableKind::InList(in_list) => {
                match self
                    .symbol_environment
                    .resolve_list_variable(&in_list.list, &in_list.name)
                {
                    Resolution::Variable { decl, .. } => self.mark_resolved(decl.scope, &decl.name),
                    Resolution::GlobalNotVisible { .. }
                    | Resolution::NotAVariable
                    | Resolution::Ambiguous(_)
                    | Resolution::Undeclared => {}
                }
            }
        }
    }

    /// Marks `field` written on `record`. An instance variable names its
    /// block; `THIS^` is the enclosing block; a structure variable has no
    /// members that are declarations. Any other record -- an array element,
    /// a nested field -- is not resolved, so every `field` is blocked.
    fn mark_field(&mut self, record: &SymbolicVariableKind, field: &Id) {
        match record {
            SymbolicVariableKind::Named(named) => {
                if let Some(fb_type) = self.instance_type(&named.name) {
                    self.mark_member(&fb_type, field);
                }
            }
            // The member is looked up on the block `THIS^`/`SUPER^` names, not
            // from the method's scope, so a parameter or local of the same
            // name does not answer for it.
            SymbolicVariableKind::SelfRef(self_ref) => {
                let block = self
                    .symbol_environment
                    .self_type(&self.current_scope(), self_ref.kind);
                if let Some(block) = block {
                    self.mark_member(&block, field);
                }
            }
            _ => self.mark_any_scope(field),
        }
    }

    /// Marks every member an instance initializer sets, at any depth.
    fn mark_member_inits(&mut self, fb_type: &TypeName, inits: &[StructureElementInit]) {
        for init in inits {
            self.mark_member(fb_type, &init.name);
            if let StructInitialValueAssignmentKind::Structure(nested) = &init.init {
                let member_type = self
                    .function_blocks
                    .declaring_block(fb_type, &init.name)
                    .and_then(|block| {
                        block
                            .variables
                            .iter()
                            .find(|decl| decl.identifier.symbolic_id() == Some(&init.name))
                    })
                    .and_then(|decl| match &decl.initializer {
                        InitialValueAssignmentKind::FunctionBlock(member) => {
                            Some(member.type_name.clone())
                        }
                        _ => None,
                    });
                match member_type {
                    Some(member_type) => self.mark_member_inits(&member_type, nested),
                    None => {
                        for nested_init in nested {
                            self.mark_any_scope(&nested_init.name);
                        }
                    }
                }
            }
        }
    }

    /// Marks every variable argument that a `VAR_IN_OUT` parameter of
    /// `owner` writes; a `VAR_IN_OUT CONSTANT` parameter writes none. An argument that binds to no parameter is taken to be
    /// written: with no declaration to consult, nothing rules a write out.
    ///
    /// The binding pass wrote a call whose arguments bind in normal form, so
    /// each input names its parameter. A positional input is left only in a
    /// call that does not bind, which is reported.
    fn mark_bound_arguments(&mut self, owner: &dyn HasVariables, params: &[ParamAssignmentKind]) {
        let parameters = CallParameters::of_declaration(owner);
        for param in params {
            let declared = match param {
                ParamAssignmentKind::NamedInput(input) => parameters.named_input(&input.name),
                ParamAssignmentKind::PositionalInput(_) => None,
                ParamAssignmentKind::Output(_) => continue,
            };
            match declared {
                None => self.marking_as(WriteKind::UnboundArgument, |c| c.mark_argument(param)),
                Some(parameter)
                    if parameter.section == ParameterSection::InOut && !parameter.read_only =>
                {
                    self.marking_as(WriteKind::InOutArgument, |c| c.mark_argument(param))
                }
                Some(_) => {}
            }
        }
    }

    /// Marks every variable argument of a call whose callee cannot be
    /// resolved: any of them may be written.
    fn mark_all_arguments(&mut self, params: &[ParamAssignmentKind]) {
        for param in params {
            self.marking_as(WriteKind::UnboundArgument, |c| c.mark_argument(param));
        }
    }

    fn mark_argument(&mut self, param: &ParamAssignmentKind) {
        if let Some(ExprKind::Variable(variable)) = param.input_expr().map(|expr| &expr.kind) {
            self.mark_variable(variable);
        }
    }

    /// Marks every access path the communication services may write through.
    fn mark_access_path(&mut self, direction: &Option<Direction>, variable: &SymbolicVariableKind) {
        if *direction != Some(Direction::ReadOnly) {
            self.mark_symbolic(variable);
        }
    }

    fn is_function_block(&self, type_name: &TypeName) -> bool {
        self.type_environment
            .get(type_name)
            .is_some_and(|attrs| attrs.representation.is_function_block())
    }
}

impl Visitor<Infallible> for WriteCollector<'_> {
    type Value = ();

    fn enter_scope(&mut self, node: ScopeNode<'_>) -> Result<(), Infallible> {
        self.scope.enter(&node);
        Ok(())
    }

    fn exit_scope(&mut self) {
        self.scope.exit();
    }

    fn visit_var_decl(&mut self, node: &VarDecl) -> Result<(), Infallible> {
        if node.var_type == VariableType::Global {
            if let Some(name) = node.identifier.symbolic_id() {
                let qualifies = node.qualifier == DeclarationQualifier::Unspecified
                    && matches!(node.identifier, VariableIdentifier::Symbol(_))
                    && may_be_constant(&node.initializer);
                self.globals
                    .entry(name.clone())
                    .and_modify(|all| *all &= qualifies)
                    .or_insert(qualifies);
            }
        }
        node.recurse_visit(self)
    }

    fn visit_assignment(&mut self, node: &Assignment) -> Result<(), Infallible> {
        self.marking_as(WriteKind::Assignment, |c| c.mark_variable(&node.target));
        node.recurse_visit(self)
    }

    fn visit_for(&mut self, node: &For) -> Result<(), Infallible> {
        self.marking_as(WriteKind::ForControl, |c| c.mark(&node.control));
        node.recurse_visit(self)
    }

    fn visit_output(&mut self, node: &Output) -> Result<(), Infallible> {
        self.marking_as(WriteKind::OutputBinding, |c| c.mark_variable(&node.tgt));
        node.recurse_visit(self)
    }

    fn visit_expr_kind(&mut self, node: &ExprKind) -> Result<(), Infallible> {
        if let ExprKind::Ref(variable) = node {
            self.marking_as(WriteKind::AddressTaken, |c| c.mark_variable(variable));
        }
        node.recurse_visit(self)
    }

    fn visit_function(&mut self, node: &Function) -> Result<(), Infallible> {
        let Some(signature) = self.function_environment.get(&node.name) else {
            self.mark_all_arguments(&node.param_assignment);
            return node.recurse_visit(self);
        };
        // The binding pass wrote the call in normal form, so each input names
        // the parameter it is passed to. One that names none is unbound.
        for (param, declared) in signature.parameters_of(&node.param_assignment) {
            let written = match declared {
                Some(declared) => (declared.is_inout && !declared.is_read_only)
                    .then_some(WriteKind::InOutArgument),
                None => Some(WriteKind::UnboundArgument),
            };
            if let Some(kind) = written {
                self.marking_as(kind, |c| c.mark_argument(param));
            }
        }
        node.recurse_visit(self)
    }

    fn visit_fb_call(&mut self, node: &FbCall) -> Result<(), Infallible> {
        let sets_inputs = node.params.iter().any(|param| param.input_expr().is_some());
        let kind = if sets_inputs {
            WriteKind::InvocationWithInputs
        } else {
            WriteKind::Invocation
        };
        // The call changes the instance, which is part of the variable its
        // path starts at, as a method call changes its receiver's.
        if let (PathHead::Named(root), false) =
            (&node.instance.head, node.instance.is_through_deref())
        {
            self.marking_as(kind, |c| c.mark(root));
        }
        let block = receiver_block(
            &node.instance,
            &self.current_scope(),
            self.symbol_environment,
            self.type_environment,
        );
        match block {
            Some(fb_type) => match self.function_blocks.get(&fb_type) {
                Some(fb) => self.mark_bound_arguments(fb, &node.params),
                // A standard-library function block declares no VAR_IN_OUT,
                // so its inputs are reads. Anything else is unknown.
                None if self.is_function_block(&fb_type) => {}
                None => self.mark_all_arguments(&node.params),
            },
            None => self.mark_all_arguments(&node.params),
        }
        node.recurse_visit(self)
    }

    fn visit_method_call(&mut self, node: &MethodCall) -> Result<(), Infallible> {
        // The call may change the instance the receiver is, which is part of
        // the variable it starts at, as `a.b := x` changes `a`. Through a
        // dereference it changes an instance elsewhere, not the reference.
        if let (PathHead::Named(root), false) =
            (&node.receiver.head, node.receiver.is_through_deref())
        {
            self.marking_as(WriteKind::Invocation, |c| c.mark(root));
        }
        let method = receiver_block(
            &node.receiver,
            &self.current_scope(),
            self.symbol_environment,
            self.type_environment,
        )
        .and_then(|block| self.function_blocks.resolve_method(&block, &node.method))
        .map(|(_, method)| method);
        match method {
            Some(method) => self.mark_bound_arguments(method, &node.params),
            None => self.mark_all_arguments(&node.params),
        }
        node.recurse_visit(self)
    }

    fn visit_function_block_initial_value_assignment(
        &mut self,
        node: &FunctionBlockInitialValueAssignment,
    ) -> Result<(), Infallible> {
        self.marking_as(WriteKind::MemberInitializer, |c| {
            c.mark_member_inits(&node.type_name, &node.init);
        });
        node.recurse_visit(self)
    }

    fn visit_function_block_call_initializer(
        &mut self,
        node: &FunctionBlockCallInitializer,
    ) -> Result<(), Infallible> {
        // The arguments reach the block's constructor, whose parameters are
        // not modelled; every named one may set a member of that name.
        for param in &node.params {
            if let ParamAssignmentKind::NamedInput(input) = param {
                self.mark_any_scope(&input.name);
            }
        }
        node.recurse_visit(self)
    }

    fn visit_function_block_init(&mut self, node: &FunctionBlockInit) -> Result<(), Infallible> {
        // A configuration path names an instance and its members from the
        // outside; the path is not resolved, so every name on it is blocked.
        self.mark_any_scope(&node.fb_name);
        for init in &node.initializer {
            self.mark_any_scope(&init.name);
        }
        node.recurse_visit(self)
    }

    fn visit_located_var_init(&mut self, node: &LocatedVarInit) -> Result<(), Infallible> {
        for name in &node.fb_path {
            self.mark_any_scope(name);
        }
        node.recurse_visit(self)
    }

    fn visit_program_connection_source(
        &mut self,
        node: &ProgramConnectionSource,
    ) -> Result<(), Infallible> {
        // The program instance's input, named from outside the program.
        if let SymbolicVariableKind::Named(named) = &node.dst {
            self.mark_any_scope(&named.name);
        }
        node.recurse_visit(self)
    }

    fn visit_program_connection_sink(
        &mut self,
        node: &ProgramConnectionSink,
    ) -> Result<(), Infallible> {
        if let ProgramConnectionSinkKind::GlobalVarReference(global) = &node.dst {
            self.mark_resolved(ScopeKind::Global, &global.global_var_name);
        }
        node.recurse_visit(self)
    }

    fn visit_program_access_decl(&mut self, node: &ProgramAccessDecl) -> Result<(), Infallible> {
        self.mark_access_path(&node.direction, &node.symbolic_variable);
        node.recurse_visit(self)
    }

    fn visit_access_declaration(&mut self, node: &AccessDeclaration) -> Result<(), Infallible> {
        // A configuration-level access path names a variable from outside
        // its unit; the path is not resolved, so every such name is blocked.
        if let AccessPathKind::Symbolic(path) = &node.path {
            if node.direction != Some(Direction::ReadOnly) {
                if let SymbolicVariableKind::Named(named) = &path.variable {
                    self.mark_any_scope(&named.name);
                }
            }
        }
        node.recurse_visit(self)
    }

    fn visit_action_association(&mut self, node: &ActionAssociation) -> Result<(), Infallible> {
        // The action name may be a Boolean variable the step sets, and each
        // indicator is a Boolean variable the action sets.
        self.mark(&node.name);
        for indicator in &node.indicators {
            self.mark(indicator);
        }
        node.recurse_visit(self)
    }
}

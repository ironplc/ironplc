//! Resolves the execution model: the configurations the library declares,
//! which program instances run under which tasks, how each task is scheduled,
//! and which globals are in scope.
//!
//! These are language decisions, so they are made once, here, and the
//! lowered program holds the answer for a backend. [`resolve_with_declarations`] builds an
//! [`ExecutionModel`] of `ironplc-ir`'s types from an analyzed library, with
//! the declaration behind each id, for lowering
//! ([`Lowering::lower_program`](crate::Lowering::lower_program)).
//!
//! It reads only what a clean analysis holds (the library and the
//! compiler options). It reports nothing: the model describes the library as
//! it is, and whether a backend can build it (one configuration, one program,
//! a body for every instance) is that backend's check.
//!
//! See `specs/design/execution-model.md` and ADR-0065.

use std::collections::HashMap;

use ironplc_analyzer::CompilerOptions;
use ironplc_dsl::common::{
    FunctionBlockDeclaration, FunctionDeclaration, GlobalVariableList, Library, LibraryElementKind,
    ProgramDeclaration, VarDecl, VariableType,
};
use ironplc_dsl::configuration::{
    ConfigurationDeclaration, DataSourceKind, ResourceDeclaration, TaskConfiguration,
};
use ironplc_dsl::core::{Id, Located, SourceSpan};
use ironplc_ir::execution::{
    Configuration, DebugName, ExecutionModel, ExecutionModelBuilder, Global, GlobalId, GlobalKind,
    GlobalScope, InstanceOf, ProgramId, ProgramInstance, ProgramType, Resource, Schedule, Task,
    Trigger,
};

use ironplc_analyzer::system_globals::SYSTEM_UPTIME_GLOBALS;

/// Resolves the execution model, and the declaration behind each id the
/// model allocated.
///
/// Both come from one walk of `library`, so the declarations are those of the
/// ids the model holds, and they borrow from `library`. See [`Declarations`].
pub(crate) fn resolve_with_declarations<'a>(
    library: &'a Library,
    options: &CompilerOptions,
) -> (ExecutionModel, Declarations<'a>) {
    let mut walk = Walk::new(library);
    let model = walk.resolve(options);
    (model, walk.declarations)
}

/// The declaration behind each id of a model, borrowed from the library the
/// model was resolved from: lowering lowers a program's body, and a declared
/// global's type and initial value, from them, reached by id from the walk
/// that allocated the ids.
#[derive(Clone, Debug, Default)]
pub(crate) struct Declarations<'a> {
    programs: HashMap<ProgramId, &'a ProgramDeclaration>,
    /// A declared global's declaration, a `VAR_STAT` one's included. A
    /// system global has none.
    globals: HashMap<GlobalId, &'a VarDecl>,
    /// The scope of the POU that declares each `VAR_STAT` global: the
    /// function or block, then the method for a method's.
    statics: HashMap<GlobalId, Vec<Id>>,
    /// The named global variable list that declares each of a list's
    /// globals.
    lists: HashMap<GlobalId, Id>,
}

impl<'a> Declarations<'a> {
    /// The declaration of the program `id` names.
    pub(crate) fn program(&self, id: ProgramId) -> Option<&'a ProgramDeclaration> {
        self.programs.get(&id).copied()
    }

    /// The declaration of the declared global `id` names. `None` for a system
    /// global, which has no declaration.
    pub(crate) fn global(&self, id: GlobalId) -> Option<&'a VarDecl> {
        self.globals.get(&id).copied()
    }

    /// The scope of the POU that declares the `VAR_STAT` global `id` names;
    /// `None` for any other global.
    pub(crate) fn static_scope(&self, id: GlobalId) -> Option<&[Id]> {
        self.statics.get(&id).map(Vec::as_slice)
    }

    /// The named global variable list that declares the global `id` names;
    /// `None` for any other global.
    pub(crate) fn variable_list(&self, id: GlobalId) -> Option<&Id> {
        self.lists.get(&id)
    }
}

/// The one walk of the library that builds the model and records where each
/// id's declaration is.
struct Walk<'a> {
    library: &'a Library,
    builder: ExecutionModelBuilder,
    declarations: Declarations<'a>,
    /// The declared programs and their ids, in source order.
    programs: Vec<(&'a ProgramDeclaration, ProgramId)>,
    /// The globals a `SINGLE` can name outside its configuration, nearest
    /// scope first: the top-level ones, then the system ones.
    outer_scopes: Vec<Scope>,
}

impl<'a> Walk<'a> {
    fn new(library: &'a Library) -> Self {
        Self {
            library,
            builder: ExecutionModelBuilder::new(),
            declarations: Declarations::default(),
            programs: Vec::new(),
            outer_scopes: Vec::new(),
        }
    }

    fn resolve(&mut self, options: &CompilerOptions) -> ExecutionModel {
        let mut programs = Vec::new();
        let mut configurations = Vec::new();
        let mut top_level = Vec::new();
        let mut lists = Vec::new();
        let mut functions = Vec::new();
        let mut blocks = Vec::new();
        for kind in &self.library.elements {
            match kind {
                LibraryElementKind::ProgramDeclaration(program) => programs.push(program),
                LibraryElementKind::ConfigurationDeclaration(config) => configurations.push(config),
                LibraryElementKind::GlobalVarDeclarations(decls) => top_level.push(decls),
                LibraryElementKind::GlobalVariableList(list) => lists.push(list),
                LibraryElementKind::FunctionDeclaration(function) => functions.push(function),
                LibraryElementKind::FunctionBlockDeclaration(block) => blocks.push(block),
                LibraryElementKind::DataTypeDeclaration(_)
                | LibraryElementKind::InterfaceDeclaration(_) => {}
            }
        }
        // The toposort reorders POUs and configurations, and for declarations
        // with no dependency between them the order comes out reversed. Top-
        // level `VAR_GLOBAL` blocks stay first, in source order, so their
        // order is kept as it is.
        sort_by_source_position(&mut programs, |program| &program.name);
        sort_by_source_position(&mut configurations, |config| &config.name);
        sort_by_source_position(&mut functions, |function| &function.name);
        sort_by_source_position(&mut blocks, |block| &block.name.id);
        sort_by_source_position(&mut lists, |list| &list.name);

        for program in programs {
            let id = self.builder.add_program(ProgramType {
                name: debug_name(&program.name),
            });
            self.declarations.programs.insert(id, program);
            self.programs.push((program, id));
        }

        let mut system = Scope::new();
        if options.allow_system_uptime_global {
            for global in &SYSTEM_UPTIME_GLOBALS {
                let id = self.builder.add_global(Global {
                    name: DebugName::new(global.name, SourceSpan::default()),
                    kind: GlobalKind::System(global.kind),
                });
                system.insert(Id::from(global.name), id);
            }
        }

        let mut top_level_scope = Scope::new();
        for decl in top_level.into_iter().flatten() {
            self.add_global(decl, GlobalScope::TopLevel, &mut top_level_scope);
        }
        self.outer_scopes = vec![top_level_scope, system];
        // A list's variable is reached only through the list's name, so it
        // is in no scope a `SINGLE` names a global from.
        for list in lists {
            self.add_list_globals(list);
        }

        let mut resolved: Vec<Configuration> = configurations
            .into_iter()
            .map(|config| self.resolve_configuration(config))
            .collect();
        // A library with no configuration runs its programs on their own.
        if resolved.is_empty() && !self.programs.is_empty() {
            resolved.push(Configuration {
                name: None,
                resources: Vec::new(),
            });
        }
        for configuration in &mut resolved {
            self.bind_programs_implicitly(configuration);
        }
        self.add_statics(&functions, &blocks);

        std::mem::take(&mut self.builder).build(resolved)
    }

    /// Gives `configuration` an implicit resource that runs an implicit
    /// instance of every `PROGRAM`, when it declares no task and none of its
    /// resources runs one (REQ-EM-lowering-013).
    ///
    /// A configuration that declares a task says what runs, even when that
    /// is nothing: a TwinCAT task that calls no program runs nothing.
    fn bind_programs_implicitly(&self, configuration: &mut Configuration) {
        let mut tasks = configuration
            .resources
            .iter()
            .flat_map(|resource| &resource.tasks);
        let declares_task_or_instance =
            tasks.any(|task| task.name.is_some() || !task.instances.is_empty());
        if declares_task_or_instance || self.programs.is_empty() {
            return;
        }
        let instances = self
            .programs
            .iter()
            .map(|(_, program)| ProgramInstance {
                name: None,
                program: InstanceOf::Program(*program),
            })
            .collect();
        configuration.resources.push(Resource {
            name: None,
            tasks: vec![implicit_task(instances)],
            globals: Vec::new(),
        });
    }

    /// Adds the globals of `config` and its resources, then resolves its
    /// resources.
    fn resolve_configuration(&mut self, config: &'a ConfigurationDeclaration) -> Configuration {
        let mut configuration_scope = Scope::new();
        for decl in &config.global_var {
            self.add_global(decl, GlobalScope::Configuration, &mut configuration_scope);
        }

        let mut resource_scopes = Vec::new();
        for resource in &config.resource_decl {
            let mut scope = Scope::new();
            let mut globals = Vec::new();
            for decl in &resource.global_vars {
                globals.extend(self.add_global(decl, GlobalScope::Resource, &mut scope));
            }
            resource_scopes.push((scope, globals));
        }

        let resources = config
            .resource_decl
            .iter()
            .zip(resource_scopes)
            .map(|(resource, (scope, globals))| {
                self.resolve_resource(resource, &scope, globals, &configuration_scope)
            })
            .collect();

        Configuration {
            name: Some(debug_name(&config.name)),
            resources,
        }
    }

    /// Resolves a resource's tasks and gives each program instance to one.
    /// The resource owns `globals`, the ids of its `VAR_GLOBAL`s, which
    /// `scope` names.
    fn resolve_resource(
        &self,
        resource: &ResourceDeclaration,
        scope: &Scope,
        globals: Vec<GlobalId>,
        configuration_scope: &Scope,
    ) -> Resource {
        let mut tasks: Vec<Task> = resource
            .tasks
            .iter()
            .map(|task| self.resolve_task(task, &[scope, configuration_scope]))
            .collect();
        let mut implicit = Vec::new();
        for instance in &resource.programs {
            let instance_model = ProgramInstance {
                name: Some(debug_name(&instance.name)),
                program: match self.program_named(&instance.type_name) {
                    Some(program) => InstanceOf::Program(program),
                    None => InstanceOf::Unresolved(debug_name(&instance.type_name)),
                },
            };
            // A `WITH` naming a task the resource does not declare is
            // reported by `rule_program_task_definition_exists`; the instance
            // runs under the implicit task, so every instance has a task.
            let declared = instance.task_name.as_ref().and_then(|task_name| {
                resource
                    .tasks
                    .iter()
                    .position(|task| &task.name == task_name)
            });
            match declared {
                Some(task) => tasks[task].instances.push(instance_model),
                None => implicit.push(instance_model),
            }
        }
        if !implicit.is_empty() {
            tasks.push(implicit_task(implicit));
        }
        Resource {
            name: Some(debug_name(&resource.name)),
            tasks,
            globals,
        }
    }

    /// Resolves a task's parameters into its schedule.
    fn resolve_task(&self, task: &TaskConfiguration, scopes: &[&Scope]) -> Task {
        let interval = task.interval.as_ref().map(|interval| interval.interval);
        let schedule = match &task.single {
            Some(single) => Schedule::Event {
                trigger: match single {
                    DataSourceKind::GlobalVarReference(reference) => self
                        .global_named(&reference.global_var_name, scopes)
                        .map(Trigger::Global)
                        // A `SINGLE` that names no global is reported by
                        // `rule_task_configuration`, so no clean analysis
                        // holds this model; the trigger is recorded as a
                        // constant only to keep the model well formed.
                        .unwrap_or(Trigger::Constant),
                    DataSourceKind::Constant(_) => Trigger::Constant,
                },
                interval,
            },
            // A zero interval means "as fast as possible", which is what a
            // freewheeling task does: scheduling it as cyclic with a zero
            // period would leave it permanently overdue. A negative interval
            // is reported by `rule_task_configuration`.
            None => match interval {
                Some(interval) if interval.is_positive() => Schedule::Cyclic { interval },
                _ => Schedule::Freewheeling,
            },
        };
        Task {
            name: Some(debug_name(&task.name)),
            priority: task.priority,
            schedule,
            instances: Vec::new(),
        }
    }

    /// Adds the global `decl` declares in `kind` of scope, records its
    /// declaration, and names it in `scope`.
    ///
    /// A located declaration with no name (`AT %MW4 : INT`) is no global of
    /// the model, as a program's is no field of its instance
    /// (REQ-LOW-lowering-170): no statement and no `SINGLE` can name it
    /// (REQ-EM-lowering-043). `None` for one.
    fn add_global(
        &mut self,
        decl: &'a VarDecl,
        kind: GlobalScope,
        scope: &mut Scope,
    ) -> Option<GlobalId> {
        let name = decl.identifier.symbolic_id()?;
        let id = self.builder.add_global(Global {
            name: debug_name(name),
            kind: GlobalKind::Declared(kind),
        });
        self.declarations.globals.insert(id, decl);
        scope.insert(name.clone(), id);
        Some(id)
    }

    /// Adds a global for each `VAR_STAT` variable of `functions`, then of
    /// `blocks`: a block's own, then each of its methods', in declaration
    /// order. Each is held once, whichever program calls its POU, so it is
    /// in no resource's scope.
    fn add_statics(
        &mut self,
        functions: &[&'a FunctionDeclaration],
        blocks: &[&'a FunctionBlockDeclaration],
    ) {
        for function in functions {
            self.add_statics_of(vec![function.name.clone()], &function.variables);
        }
        for block in blocks {
            self.add_statics_of(vec![block.name.id.clone()], &block.variables);
            for method in &block.methods {
                let scope = vec![block.name.id.clone(), method.name.clone()];
                self.add_statics_of(scope, &method.variables);
            }
        }
    }

    /// Adds a global for each variable of the named global variable list
    /// `list`, in declaration order, named as a body reaches it
    /// (`GVL.nCount`).
    fn add_list_globals(&mut self, list: &'a GlobalVariableList) {
        for decl in &list.variables {
            let Some(name) = decl.identifier.symbolic_id() else {
                continue;
            };
            let id = self.builder.add_global(Global {
                name: static_name(std::slice::from_ref(&list.name), name),
                kind: GlobalKind::Declared(GlobalScope::TopLevel),
            });
            self.declarations.globals.insert(id, decl);
            self.declarations.lists.insert(id, list.name.clone());
        }
    }

    /// Adds a global for each `VAR_STAT` of `variables`, the declarations
    /// of the POU whose scope is `scope`.
    fn add_statics_of(&mut self, scope: Vec<Id>, variables: &'a [VarDecl]) {
        for decl in variables {
            if decl.var_type != VariableType::VarStat {
                continue;
            }
            let Some(name) = decl.identifier.symbolic_id() else {
                continue;
            };
            let id = self.builder.add_global(Global {
                name: static_name(&scope, name),
                kind: GlobalKind::Static,
            });
            self.declarations.globals.insert(id, decl);
            self.declarations.statics.insert(id, scope.clone());
        }
    }

    /// The id of the declared `PROGRAM` named `name`.
    fn program_named(&self, name: &Id) -> Option<ProgramId> {
        self.programs
            .iter()
            .find(|(program, _)| &program.name == name)
            .map(|(_, id)| *id)
    }

    /// The global `name` names from a task whose resource and configuration
    /// globals are `scopes`, nearest first: then the top-level ones, then the
    /// system ones.
    fn global_named(&self, name: &Id, scopes: &[&Scope]) -> Option<GlobalId> {
        scopes
            .iter()
            .copied()
            .chain(&self.outer_scopes)
            .find_map(|scope| scope.get(name).copied())
    }
}

/// The globals of one scope, by name: what a `SINGLE` names a global by.
type Scope = HashMap<Id, GlobalId>;

/// The freewheeling task of priority 0 that runs the instances no `WITH`
/// binds, and the instances of the programs no configuration binds.
fn implicit_task(instances: Vec<ProgramInstance>) -> Task {
    Task {
        name: None,
        priority: 0,
        schedule: Schedule::Freewheeling,
        instances,
    }
}

fn debug_name(id: &Id) -> DebugName {
    DebugName::new(id.original().clone(), id.span())
}

/// The name of the global that holds the `VAR_STAT` variable `name` of the
/// POU whose scope is `scope`: `Counter.count` for a function's,
/// `Block.Method.calls` for a method's. No identifier can spell it, so it is
/// unique among the globals and no other POU reaches it by name.
pub(crate) fn static_name(scope: &[Id], name: &Id) -> DebugName {
    let mut spelled: Vec<&str> = scope.iter().map(|id| id.original().as_str()).collect();
    spelled.push(name.original().as_str());
    DebugName::new(spelled.join("."), name.span())
}

/// Orders `items` by where their identifier appears in the source: by file,
/// then by offset.
fn sort_by_source_position<T>(items: &mut [T], id: impl Fn(&T) -> &Id) {
    items.sort_by_key(|item| {
        let span = &id(item).span;
        (span.file_id.to_string(), span.start)
    });
}

#[cfg(test)]
mod static_tests;

#[cfg(test)]
mod list_tests;
#[cfg(test)]
mod tests;

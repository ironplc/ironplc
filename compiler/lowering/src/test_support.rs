//! Analyzes source and lowers the top-level statements of one of its bodies,
//! or the whole of it.

use ironplc_analyzer::stages::analyze;
use ironplc_analyzer::xform_resolve_initial_values;
use ironplc_analyzer::CleanAnalysis;
use ironplc_dsl::common::{FunctionBlockBodyKind, GlobalVariableList, Library, LibraryElementKind};
use ironplc_dsl::core::{FileId, Id};
use ironplc_dsl::textual::StmtKind;
use ironplc_parser::options::{BaseSetName, CompilerOptions};

use ironplc_ir::lowered::{
    Declaration, NonNumeric, ParseFailure, ParsePolicy, PouId, TypeTable, Variable,
};

use crate::{Body, Lowering, PartialProgram, Unlowered};

/// What lowering made of each top-level statement of one body: the text of
/// the statements it lowered to, one per line, or `unsupported`, and the
/// variables and types lowering allocated.
pub(crate) struct Outcome {
    pub(crate) statements: Vec<String>,
    pub(crate) variables: Vec<Variable>,
    /// The types lowering allocated, which the variables' types are in.
    pub(crate) types: TypeTable,
}

/// Lowers each top-level statement of the program, function block or
/// function named `pou` in `source`, in order, sharing one [`Lowering`].
pub(crate) fn lower(source: &str, pou: &str) -> Outcome {
    lower_bodies(source, &[pou])
}

/// Lowers the top-level statements of each POU of `pous`, in order, with one
/// [`Lowering`], so that their variables share one table. A method is named
/// `Block.Method`. The source may use `AND_THEN`, `OR_ELSE`, `CONTINUE`,
/// explicit enumeration values and base types, `REF_TO`, partial access
/// (`x.%B1`), `SIZEOF`, methods, an integer literal where a bit string is
/// expected, an expression in a member initializer, `PERSISTENT`,
/// comparisons of more than two inputs, `ATAN2`, a function called as a
/// statement, a function without a return type, a call of an element of an
/// array of function block instances, `VAR_INPUT CONSTANT` and a shift of an
/// integer.
pub(crate) fn lower_bodies(source: &str, pous: &[&str]) -> Outcome {
    let library =
        ironplc_parser::parse_program(source, &FileId::from_string("test.st"), &options())
            .expect("the source parses");
    lower_library_bodies(&library, pous, &options())
}

/// Lowers the top-level statements of each POU of `pous` in `library`,
/// analyzed with `options`, as [`lower_bodies`] does for source: for a
/// library source text cannot spell, such as one holding a named global
/// variable list.
pub(crate) fn lower_library_bodies(
    library: &Library,
    pous: &[&str],
    options: &CompilerOptions,
) -> Outcome {
    let (library, context) = analyze(&[library], options).expect("the source analyzes");
    let analysis = CleanAnalysis::new(&library, &context).expect("analysis reports nothing");
    let mut lowering = Lowering::new(&analysis, parse_policy());
    let mut statements = Vec::new();
    for pou in pous {
        let (body, stmts) = body_of(&library, pou);
        for stmt in stmts {
            let text = match lowering.lower_statement(body, stmt) {
                Ok(lowered) => lowered
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("\n"),
                Err(Unlowered::NotYet) => "unsupported".to_string(),
                Err(Unlowered::Broken(diagnostic)) => panic!("lowering reported {diagnostic:?}"),
            };
            statements.push(text);
        }
    }
    let variables = lowering
        .variables()
        .iter()
        .map(|(_, variable)| variable.clone())
        .collect();
    Outcome {
        statements,
        variables,
        types: lowering.types().clone(),
    }
}

/// Lowers the whole of `source`, with the options [`lower_bodies`] uses,
/// from its library with every initializer completed.
pub(crate) fn lower_whole(source: &str) -> PartialProgram {
    lower_whole_with(source, &options())
}

/// Lowers the whole of `source` as [`lower_whole`] does, with `options`.
pub(crate) fn lower_whole_with(source: &str, options: &CompilerOptions) -> PartialProgram {
    let library = ironplc_parser::parse_program(source, &FileId::from_string("test.st"), options)
        .expect("the source parses");
    let (library, context) = analyze(&[&library], options).expect("the source analyzes");
    // Codegen hands lowering an analysis of a copy whose initializers are
    // completed (specs/design/initial-values.md), as `init` reads them.
    let completed = xform_resolve_initial_values::apply(library, &context);
    let analysis = CleanAnalysis::new(&completed, &context).expect("analysis reports nothing");
    Lowering::new(&analysis, parse_policy())
        .lower_program()
        .unwrap_or_else(|diagnostics| panic!("lowering reported {diagnostics:?}"))
}

/// The `VAR_GLOBAL` blocks of `declarations` as the named global variable
/// list `name`, the way `ironplc-sources` reads a TwinCAT `.TcGVL`: a
/// library element source text alone cannot spell.
pub(crate) fn global_variable_list(
    name: &str,
    declarations: &str,
    options: &CompilerOptions,
) -> LibraryElementKind {
    let parsed = ironplc_parser::parse_program(declarations, &FileId::default(), options)
        .expect("the declarations parse");
    let variables = parsed
        .elements
        .into_iter()
        .flat_map(|element| match element {
            LibraryElementKind::GlobalVarDeclarations(decls) => decls,
            other @ (LibraryElementKind::DataTypeDeclaration(_)
            | LibraryElementKind::FunctionDeclaration(_)
            | LibraryElementKind::FunctionBlockDeclaration(_)
            | LibraryElementKind::ProgramDeclaration(_)
            | LibraryElementKind::ConfigurationDeclaration(_)
            | LibraryElementKind::GlobalVariableList(_)
            | LibraryElementKind::InterfaceDeclaration(_)) => {
                panic!("a list holds VAR_GLOBAL blocks, not {other:?}")
            }
        })
        .collect();
    LibraryElementKind::GlobalVariableList(GlobalVariableList {
        name: Id::from(name),
        qualified_only: ironplc_parser::attribute::is_qualified_only_list(declarations, options),
        variables,
    })
}

/// The options the source of a test is parsed and analyzed with.
pub(crate) fn options() -> CompilerOptions {
    CompilerOptions {
        allow_short_circuit_operators: true,
        allow_continue: true,
        allow_enum_explicit_values: true,
        allow_enum_base_type: true,
        allow_ref_to: true,
        allow_partial_access_syntax: true,
        allow_sizeof: true,
        allow_fb_inheritance: true,
        allow_this_pointer: true,
        allow_untyped_int_to_bit_string: true,
        allow_struct_initializer_expressions: true,
        allow_persistent_var: true,
        allow_var_inst: true,
        allow_var_stat: true,
        allow_function_call_statement: true,
        allow_function_without_return_type: true,
        allow_array_element_fb_call: true,
        allow_array_element_for_control: true,
        allow_input_constant: true,
        base_set: BaseSetName::Iec61131_3Ed3,
        allow_integer_bit_shift: true,
        ..CompilerOptions::default()
    }
}

/// How a test's `STRING_TO_*` conversions read their string.
fn parse_policy() -> ParsePolicy {
    ParsePolicy {
        non_numeric: NonNumeric::Reject,
        failure: ParseFailure::Trap,
    }
}

fn body_of<'a>(library: &'a Library, pou: &str) -> (Body<'a>, &'a [StmtKind]) {
    if let Some((block_name, method_name)) = pou.split_once('.') {
        let (Body::FunctionBlock(block), _) = body_of(library, block_name) else {
            panic!("no function block {block_name}");
        };
        let method = block
            .methods
            .iter()
            .find(|method| method.name.to_string() == method_name)
            .expect("the block declares the method");
        return (Body::Method { block, method }, &method.body);
    }
    for element in &library.elements {
        match element {
            LibraryElementKind::ProgramDeclaration(program) if program.name.to_string() == pou => {
                return (Body::Program(program), statements(&program.body));
            }
            LibraryElementKind::FunctionBlockDeclaration(block)
                if block.name.to_string() == pou =>
            {
                return (Body::FunctionBlock(block), statements(&block.body));
            }
            LibraryElementKind::FunctionDeclaration(function)
                if function.name.to_string() == pou =>
            {
                return (Body::Function(function), &function.body);
            }
            LibraryElementKind::DataTypeDeclaration(_)
            | LibraryElementKind::FunctionDeclaration(_)
            | LibraryElementKind::FunctionBlockDeclaration(_)
            | LibraryElementKind::ProgramDeclaration(_)
            | LibraryElementKind::ConfigurationDeclaration(_)
            | LibraryElementKind::GlobalVarDeclarations(_)
            | LibraryElementKind::GlobalVariableList(_)
            | LibraryElementKind::InterfaceDeclaration(_) => {}
        }
    }
    panic!("no POU {pou}");
}

fn statements(body: &FunctionBlockBodyKind) -> &[StmtKind] {
    match body {
        FunctionBlockBodyKind::Statements(statements) => &statements.body,
        FunctionBlockBodyKind::Sfc(_) | FunctionBlockBodyKind::Empty => &[],
    }
}

/// The POU named `name`.
pub(crate) fn pou(program: &PartialProgram, name: &str) -> PouId {
    let pous = program.pous();
    pous.ids()
        .find(|pou| pous.name(*pou).is_some_and(|n| n.to_string() == name))
        .unwrap_or_else(|| panic!("no POU {name}"))
}

/// What each declaration of the body of the POU `name` declares, by kind
/// and name.
pub(crate) fn declared(program: &PartialProgram, name: &str) -> Vec<String> {
    let pou = pou(program, name);
    let variable = |var| program.variables().get(var).unwrap().name().to_string();
    let instance = program.parts(pou).unwrap().instance;
    let fields = instance.map(|this| {
        let ty = program.variables().get(this).unwrap().ty();
        let (instance_type, _) = program.types().reference(ty).unwrap();
        program.types().fields(instance_type).unwrap().to_vec()
    });
    program
        .declarations(pou)
        .unwrap()
        .iter()
        .map(|declaration| match declaration {
            Declaration::Field(field) => {
                let fields = fields.as_ref().unwrap();
                format!("field {}", fields[field.index() as usize].name)
            }
            Declaration::Variable(var) => format!("variable {}", variable(*var)),
            Declaration::External(var) => format!("external {}", variable(*var)),
        })
        .collect()
}

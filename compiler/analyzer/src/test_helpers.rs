use crate::semantic_context::SemanticContext;
use crate::stages::resolve_types;
use ironplc_dsl::common::*;
use ironplc_dsl::core::FileId;

#[cfg(test)]
pub fn parse_only(program: &str) -> Library {
    use ironplc_parser::{options::CompilerOptions, parse_program};

    parse_program(program, &FileId::default(), &CompilerOptions::default()).unwrap()
}

#[cfg(test)]
pub fn parse_and_resolve_types(program: &str) -> Library {
    use ironplc_parser::{options::CompilerOptions, parse_program};

    let library = parse_program(program, &FileId::default(), &CompilerOptions::default()).unwrap();
    let (library, _context) = resolve_types(&[&library], &CompilerOptions::default()).unwrap();
    library
}

/// Parses a program and resolves types, returning both the library and semantic context.
/// Use this when testing rules that need access to the type environment or other context.
#[cfg(test)]
pub fn parse_and_resolve_types_with_context(program: &str) -> (Library, SemanticContext) {
    use ironplc_parser::{options::CompilerOptions, parse_program};

    let library = parse_program(program, &FileId::default(), &CompilerOptions::default()).unwrap();
    resolve_types(&[&library], &CompilerOptions::default()).unwrap()
}

/// Parses a program with custom options and resolves types, returning both library and context.
/// Use this when testing dialect-specific behavior.
#[cfg(test)]
pub fn parse_and_resolve_types_with_options(
    program: &str,
    options: &ironplc_parser::options::CompilerOptions,
) -> (Library, SemanticContext) {
    use ironplc_parser::parse_program;

    let library = parse_program(program, &FileId::default(), options).unwrap();
    resolve_types(&[&library], options).unwrap()
}

/// `options` with the names IEC 61131-3 Edition 3 adds to the standard
/// library: `ATAN2`, and `CTU_INT`, `CTD_INT` and `CTUD_INT`.
///
/// They are the `iec61131-3-ed3` base set's.
#[cfg(test)]
pub fn with_edition_3_names(
    options: ironplc_parser::options::CompilerOptions,
) -> ironplc_parser::options::CompilerOptions {
    ironplc_parser::options::CompilerOptions {
        base_set: ironplc_parser::options::BaseSetName::Iec61131_3Ed3,
        ..options
    }
}

/// `options` with `CONCAT` and the comparisons `GT`, `GE`, `EQ`, `LE` and
/// `LT` of exactly two inputs, as CODESYS and TwinCAT declare them, where
/// IEC 61131-3 declares them extensible.
///
/// They are the `codesys` base set's.
#[cfg(test)]
pub fn with_two_input_library(
    options: ironplc_parser::options::CompilerOptions,
) -> ironplc_parser::options::CompilerOptions {
    ironplc_parser::options::CompilerOptions {
        base_set: ironplc_parser::options::BaseSetName::Codesys,
        ..options
    }
}

/// The codes of the problems analyzing `program` under `options` reports,
/// whether analysis fails or finishes.
#[cfg(test)]
pub fn analysis_codes(
    program: &str,
    options: &ironplc_parser::options::CompilerOptions,
) -> Vec<String> {
    let library = ironplc_parser::parse_program(program, &FileId::default(), options).unwrap();
    let diagnostics = match crate::stages::analyze(&[&library], options) {
        Ok((_, context)) => context.diagnostics().to_vec(),
        Err(diagnostics) => diagnostics,
    };
    diagnostic_codes(&diagnostics)
        .into_iter()
        .map(String::from)
        .collect()
}

/// The qualifier of every declaration named `name`, in library order.
///
/// Transforms and rules that add or check `DeclarationQualifier`s assert on
/// this rather than each re-walking the library.
#[cfg(test)]
pub fn declaration_qualifiers(library: &Library, name: &str) -> Vec<DeclarationQualifier> {
    use ironplc_dsl::core::Id;
    use ironplc_dsl::visitor::Visitor;
    use std::convert::Infallible;

    struct Finder {
        name: Id,
        found: Vec<DeclarationQualifier>,
    }
    impl Visitor<Infallible> for Finder {
        type Value = ();
        fn visit_var_decl(&mut self, node: &VarDecl) -> Result<(), Infallible> {
            if node.identifier.symbolic_id() == Some(&self.name) {
                self.found.push(node.qualifier.clone());
            }
            Ok(())
        }
    }
    let mut finder = Finder {
        name: Id::from(name),
        found: vec![],
    };
    let Ok(()) = finder.walk(library);
    finder.found
}

/// The code of `Problem::NotImplemented`. The variant is `#[deprecated]` so
/// that only `Diagnostic::not_implemented` (which records the compiler
/// location) constructs it, and that also keeps tests from naming it. Rule
/// tests compare against this rather than spelling out the code.
#[cfg(test)]
pub const NOT_IMPLEMENTED_CODE: &str = "P9999";

/// The code of `Problem::NotSupported`, deprecated for the same reason as
/// `Problem::NotImplemented` (see [`NOT_IMPLEMENTED_CODE`]).
#[cfg(test)]
pub const NOT_SUPPORTED_CODE: &str = "P9997";

/// A rule's `apply`, as every analyzer rule declares it.
#[cfg(test)]
pub type Rule = fn(
    &Library,
    &SemanticContext,
    &ironplc_parser::options::CompilerOptions,
) -> crate::result::SemanticResult;

/// Resolves `program` under `options` and runs `rule` on the resolved library
/// and context, returning the diagnostics it reports (none when it accepts).
#[cfg(test)]
pub fn rule_diagnostics(
    rule: Rule,
    program: &str,
    options: &ironplc_parser::options::CompilerOptions,
) -> Vec<ironplc_dsl::diagnostic::Diagnostic> {
    rule_diagnostics_with(rule, program, options, options)
}

/// As [`rule_diagnostics`], resolving `program` under `resolve_options` and
/// running `rule` under `rule_options`: for a rule that rejects, by its own
/// option, a construct the parser only accepts with that option on.
#[cfg(test)]
pub fn rule_diagnostics_with(
    rule: Rule,
    program: &str,
    resolve_options: &ironplc_parser::options::CompilerOptions,
    rule_options: &ironplc_parser::options::CompilerOptions,
) -> Vec<ironplc_dsl::diagnostic::Diagnostic> {
    let (library, context) = parse_and_resolve_types_with_options(program, resolve_options);
    rule(&library, &context, rule_options)
        .err()
        .unwrap_or_default()
}

/// As [`rule_diagnostics`], with `Tc2_Standard` activated (see
/// [`analyze_with_tc2_standard`]).
#[cfg(test)]
pub fn rule_diagnostics_with_tc2_standard(
    rule: Rule,
    program: &str,
    options: &ironplc_parser::options::CompilerOptions,
) -> Vec<ironplc_dsl::diagnostic::Diagnostic> {
    rule_diagnostics_with_definition(rule, program, options, "Tc2_Standard")
}

/// As [`rule_diagnostics`], with the library definition `definition`
/// activated.
#[cfg(test)]
pub fn rule_diagnostics_with_definition(
    rule: Rule,
    program: &str,
    options: &ironplc_parser::options::CompilerOptions,
    definition: &str,
) -> Vec<ironplc_dsl::diagnostic::Diagnostic> {
    let library = ironplc_parser::parse_program(program, &FileId::default(), options).unwrap();
    let mut files = crate::library_files::LibraryFiles::new();
    files.activate_definition(definition);
    let (library, context) =
        crate::stages::resolve_types_with_library_files(&[&library], &files, options).unwrap();
    rule(&library, &context, options).err().unwrap_or_default()
}

/// As [`rule_diagnostics`], returning only the problem codes, in order.
#[cfg(test)]
pub fn rule_codes(
    rule: Rule,
    program: &str,
    options: &ironplc_parser::options::CompilerOptions,
) -> Vec<String> {
    rule_diagnostics(rule, program, options)
        .into_iter()
        .map(|diagnostic| diagnostic.code)
        .collect()
}

/// As [`rule_diagnostics`], for a rule that `stages::analyze` runs on the
/// library `xform_insert_implicit_conversions` returns rather than with the
/// other rules: the conversions are recorded before `rule` runs.
#[cfg(test)]
pub fn rule_diagnostics_after_conversions(
    rule: Rule,
    program: &str,
    options: &ironplc_parser::options::CompilerOptions,
) -> Vec<ironplc_dsl::diagnostic::Diagnostic> {
    let (library, context) = parse_and_resolve_types_with_options(program, options);
    let library = crate::xform_insert_implicit_conversions::apply(library, &context, options);
    rule(&library, &context, options).err().unwrap_or_default()
}

/// As [`rule_diagnostics_after_conversions`], returning only the problem
/// codes, in order.
#[cfg(test)]
pub fn rule_codes_after_conversions(
    rule: Rule,
    program: &str,
    options: &ironplc_parser::options::CompilerOptions,
) -> Vec<String> {
    rule_diagnostics_after_conversions(rule, program, options)
        .into_iter()
        .map(|diagnostic| diagnostic.code)
        .collect()
}

/// The codes of `diagnostics`, in order.
#[cfg(test)]
pub fn diagnostic_codes(diagnostics: &[ironplc_dsl::diagnostic::Diagnostic]) -> Vec<&str> {
    diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code.as_str())
        .collect()
}

/// The codes of `problems`, in order, to compare with [`rule_codes`].
#[cfg(test)]
pub fn codes(problems: &[ironplc_problems::Problem]) -> Vec<&str> {
    problems.iter().map(|problem| problem.code()).collect()
}

/// Every symbolic declaration's recorded type id, by variable name.
#[cfg(test)]
pub fn declared_ids(
    library: &Library,
) -> std::collections::HashMap<String, Option<ironplc_dsl::type_id::TypeId>> {
    use ironplc_dsl::type_id::TypeId;
    use ironplc_dsl::visitor::Visitor;
    use std::collections::HashMap;
    use std::convert::Infallible;

    struct Collect(HashMap<String, Option<TypeId>>);
    impl Visitor<Infallible> for Collect {
        type Value = ();
        fn visit_var_decl(&mut self, node: &VarDecl) -> Result<(), Infallible> {
            if let Some(id) = node.identifier.symbolic_id() {
                self.0.insert(id.to_string(), node.type_id);
            }
            Ok(())
        }
    }
    let mut collect = Collect(HashMap::new());
    let _ = collect.walk(library);
    collect.0
}

/// Default options with function block inheritance (`EXTENDS`, methods,
/// properties) enabled.
#[cfg(test)]
pub fn fb_inheritance_options() -> ironplc_parser::options::CompilerOptions {
    ironplc_parser::options::CompilerOptions {
        allow_fb_inheritance: true,
        allow_property: true,
        allow_this_pointer: true,
        ..ironplc_parser::options::CompilerOptions::default()
    }
}

/// The options of the IEC 61131-3 Edition 3 dialect.
#[cfg(test)]
pub fn edition3_options() -> ironplc_parser::options::CompilerOptions {
    ironplc_parser::options::CompilerOptions::from_dialect(
        ironplc_parser::options::Dialect::Iec61131_3Ed3,
    )
}

/// The `VAR_GLOBAL` blocks of `declarations` as the global variable list
/// `name`, the way `ironplc-sources` reads a TwinCAT `.TcGVL`: the
/// declarations are parsed, and the list takes their variables.
#[cfg(test)]
pub fn global_variable_list(
    name: &str,
    declarations: &str,
    options: &ironplc_parser::options::CompilerOptions,
) -> Library {
    use ironplc_dsl::core::Id;
    use ironplc_parser::parse_program;

    let parsed = parse_program(declarations, &FileId::default(), options).unwrap();
    let variables = parsed
        .elements
        .into_iter()
        .flat_map(|element| match element {
            LibraryElementKind::GlobalVarDeclarations(decls) => decls,
            other => panic!("a global variable list holds VAR_GLOBAL blocks, not {other:?}"),
        })
        .collect();
    Library {
        elements: vec![LibraryElementKind::GlobalVariableList(GlobalVariableList {
            name: Id::from(name),
            qualified_only: ironplc_parser::attribute::is_qualified_only_list(
                declarations,
                options,
            ),
            variables,
        })],
    }
}

/// A configuration declaring the globals `globals`, with a resource that
/// runs the program `main`.
#[cfg(test)]
pub fn configuration_with_globals(globals: &str) -> String {
    format!(
        "
CONFIGURATION config
  VAR_GLOBAL
    {globals}
  END_VAR
  RESOURCE res ON PLC
    TASK plc_task(INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM plc_task_instance WITH plc_task : main;
  END_RESOURCE
END_CONFIGURATION
"
    )
}

/// A program `main` that declares the externals `externals` and nothing
/// else.
#[cfg(test)]
pub fn program_with_externals(externals: &str) -> String {
    format!(
        "
PROGRAM main
  VAR_EXTERNAL
    {externals}
  END_VAR
END_PROGRAM
"
    )
}

/// Analyzes `sources` with `Tc2_Standard` activated, as a TwinCAT project
/// that references it is: under the `twincat` base set, its counters,
/// timers, edge detectors and string functions are declared only so.
#[cfg(test)]
pub fn analyze_with_tc2_standard(
    sources: &[&Library],
    options: &ironplc_parser::options::CompilerOptions,
) -> Result<(Library, SemanticContext), Vec<ironplc_dsl::diagnostic::Diagnostic>> {
    let mut files = crate::library_files::LibraryFiles::new();
    files.activate_definition("Tc2_Standard");
    crate::stages::analyze_with_library_files(sources, &files, options)
}

#[cfg(test)]
mod tests {
    use super::{
        codes, rule_codes, rule_codes_after_conversions, rule_diagnostics, NOT_IMPLEMENTED_CODE,
    };
    use crate::result::SemanticResult;
    use crate::semantic_context::SemanticContext;
    use ironplc_dsl::common::Library;
    use ironplc_dsl::core::SourceSpan;
    use ironplc_dsl::diagnostic::{Diagnostic, Label};
    use ironplc_parser::options::CompilerOptions;
    use ironplc_problems::Problem;

    #[test]
    fn not_implemented_code_when_compared_to_constructor_then_equal() {
        let diagnostic = Diagnostic::not_implemented(Label::span(SourceSpan::default(), "x"));

        assert_eq!(diagnostic.code, NOT_IMPLEMENTED_CODE);
    }

    /// A rule that reports one problem for every library it is given.
    fn always_reports(
        _library: &Library,
        _context: &SemanticContext,
        _options: &CompilerOptions,
    ) -> SemanticResult {
        Err(vec![Diagnostic::not_implemented(Label::span(
            SourceSpan::default(),
            "x",
        ))])
    }

    /// A rule that accepts every library.
    fn always_accepts(
        _library: &Library,
        _context: &SemanticContext,
        _options: &CompilerOptions,
    ) -> SemanticResult {
        Ok(())
    }

    const PROGRAM: &str = "PROGRAM main END_PROGRAM";

    /// A rule that reports one problem for each implicit conversion recorded
    /// in the library it is given.
    fn reports_conversions(
        library: &Library,
        _context: &SemanticContext,
        _options: &CompilerOptions,
    ) -> SemanticResult {
        use ironplc_dsl::textual::{Expr, ExprKind};
        use ironplc_dsl::visitor::Visitor;
        use std::convert::Infallible;

        struct Conversions(Vec<Diagnostic>);
        impl Visitor<Infallible> for Conversions {
            type Value = ();
            fn visit_expr(&mut self, node: &Expr) -> Result<(), Infallible> {
                if let ExprKind::ImplicitConversion(_) = &node.kind {
                    self.0.push(Diagnostic::not_implemented(Label::span(
                        node.span.clone(),
                        "conversion",
                    )));
                }
                node.recurse_visit(self)
            }
        }
        let mut conversions = Conversions(vec![]);
        let Ok(()) = conversions.walk(library);
        match conversions.0.is_empty() {
            true => Ok(()),
            false => Err(conversions.0),
        }
    }

    /// Converts the `DINT` operand of a comparison with an `LINT`.
    const CONVERTING_PROGRAM: &str = "PROGRAM main
VAR d : DINT; l : LINT; b : BOOL; END_VAR
b := l > d;
END_PROGRAM";

    #[test]
    fn rule_codes_after_conversions_when_program_converts_then_rule_sees_conversion() {
        let codes = rule_codes_after_conversions(
            reports_conversions,
            CONVERTING_PROGRAM,
            &CompilerOptions::default(),
        );

        assert_eq!(codes, [NOT_IMPLEMENTED_CODE]);
    }

    #[test]
    fn rule_codes_when_program_converts_then_rule_sees_no_conversion() {
        let codes = rule_codes(
            reports_conversions,
            CONVERTING_PROGRAM,
            &CompilerOptions::default(),
        );

        assert_eq!(codes, Vec::<String>::new());
    }

    #[test]
    fn rule_codes_when_rule_reports_then_its_codes() {
        let codes = rule_codes(always_reports, PROGRAM, &CompilerOptions::default());

        assert_eq!(codes, [NOT_IMPLEMENTED_CODE]);
    }

    #[test]
    fn rule_diagnostics_when_rule_accepts_then_empty() {
        let diagnostics = rule_diagnostics(always_accepts, PROGRAM, &CompilerOptions::default());

        assert!(diagnostics.is_empty(), "{diagnostics:?}");
    }

    #[test]
    fn codes_when_problems_then_codes_in_order() {
        assert_eq!(
            codes(&[Problem::ConstantOverflow, Problem::RealLiteralOutOfRange]),
            [
                Problem::ConstantOverflow.code(),
                Problem::RealLiteralOutOfRange.code()
            ]
        );
    }
}

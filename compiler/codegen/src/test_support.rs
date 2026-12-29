//! Compiles an analyzed library in codegen's own tests: lowers it as the
//! project does (`ironplc_lowering::lower`), then compiles the lowered
//! program.

use ironplc_analyzer::{CleanAnalysis, SemanticContext};
use ironplc_container::Container;
use ironplc_dsl::common::Library;
use ironplc_ir::Diagnostic;

/// The container of `library`, analyzed with `context`; otherwise the first
/// problem lowering or codegen reports.
pub(crate) fn compile_analyzed(
    library: &Library,
    context: &SemanticContext,
) -> Result<Container, Diagnostic> {
    let analysis =
        CleanAnalysis::new(library, context).map_err(|_| Diagnostic::internal_error())?;
    let program = ironplc_lowering::lower(&analysis).map_err(|diagnostics| {
        diagnostics
            .into_iter()
            .next()
            .unwrap_or_else(Diagnostic::internal_error)
    })?;
    crate::compile(&program, &crate::EmptyLookup)
}

/// The lowered program of `source`, analyzed with function block
/// inheritance allowed.
pub(crate) fn lowered(source: &str) -> ironplc_ir::lowered::Program {
    let options = ironplc_parser::options::CompilerOptions {
        allow_fb_inheritance: true,
        allow_this_pointer: true,
        ..Default::default()
    };
    let library =
        ironplc_parser::parse_program(source, &ironplc_ir::FileId::default(), &options).unwrap();
    let (library, context) = ironplc_analyzer::stages::analyze(&[&library], &options).unwrap();
    let analysis = CleanAnalysis::new(&library, &context).unwrap();
    ironplc_lowering::lower(&analysis).unwrap()
}

/// The POU of `program` named `name`, ignoring case.
pub(crate) fn pou_named(
    program: &ironplc_ir::lowered::Program,
    name: &str,
) -> ironplc_ir::lowered::PouId {
    program
        .pous()
        .ids()
        .find(|pou| {
            program
                .pous()
                .name(*pou)
                .is_some_and(|found| found.to_string().eq_ignore_ascii_case(name))
        })
        .unwrap()
}

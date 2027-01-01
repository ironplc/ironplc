//! Implements the command line behavior.

use codespan_reporting::{
    diagnostic::{Diagnostic as CodeSpanDiagnostic, Label as CodeSpanLabel, LabelStyle, Severity},
    files::SimpleFiles,
    term::{
        self,
        termcolor::{ColorChoice, StandardStream, WriteColor},
    },
};
use ironplc_analyzer::value_type::spelling;
use ironplc_cli_support::color::use_color_on_stderr;
use ironplc_dsl::{
    common::{Library, LibraryElementKind},
    core::{FileId, Located},
    diagnostic::{Diagnostic, Label},
    type_id::TypeId,
};
use ironplc_plc2plc::{write_to_string, write_to_string_with_types};
use ironplc_problems::Problem;
use log::{error, trace};
use std::{
    collections::{HashMap, HashSet},
    fs::canonicalize,
    ops::Range,
    path::{Path, PathBuf},
};

use ironplc_parser::options::CompilerOptions;
use ironplc_sources::configuration::Configuration;
use ironplc_sources::{FileAccess, LibraryName};

use ironplc_project::tokenizer;
use ironplc_project::{FileBackedProject, Project};

/// The configuration file's options for `paths`. A file that cannot be used
/// stops the command: results made without it would not be the project's.
pub fn configuration(paths: &[PathBuf]) -> Result<Configuration, String> {
    Configuration::for_paths(paths).or_else(|diagnostic| {
        finish(
            "Reading the project configuration",
            vec![diagnostic],
            None,
            false,
        )
        .map(|()| Configuration::default())
    })
}

// Checks specified files.
pub fn check(
    paths: &[PathBuf],
    compiler_options: CompilerOptions,
    libraries: &[LibraryName],
    ignored_libraries: &[LibraryName],
    suppress_output: bool,
) -> Result<(), String> {
    let (mut project, mut diagnostics) =
        create_project(paths, compiler_options, libraries, ignored_libraries);

    // Analyze the set
    diagnostics.extend(project.semantic());

    finish("Check", diagnostics, Some(&project), suppress_output)
}

pub fn echo(
    paths: &[PathBuf],
    compiler_options: CompilerOptions,
    suppress_output: bool,
) -> Result<(), String> {
    // Echo renders parsed source; it runs no analysis, so no library activation.
    let (mut project, mut diagnostics) = create_project(paths, compiler_options, &[], &[]);

    // Collect the results and output after because getting the results may change
    // the project itself
    let mut results = vec![];
    for src in project.sources_mut() {
        results.push(src.library());
    }

    for result in results {
        match result {
            Ok(library) => match write_to_string(library) {
                Ok(output) => print!("{output}"),
                Err(errs) => diagnostics.extend(errs),
            },
            Err(errs) => diagnostics.extend(errs),
        }
    }

    finish("Echo", diagnostics, Some(&project), suppress_output)
}

/// Writes the analyzed program with a comment after each expression giving
/// the type the analyzer recorded for it (`echo --types`).
///
/// The program is written whenever analysis built a context, so a program
/// with semantic errors still shows what was resolved, and its diagnostics
/// are reported as usual. Only the declarations of the project's own files
/// are written: the analyzed library also holds those of every activated
/// library.
pub fn echo_types(
    paths: &[PathBuf],
    compiler_options: CompilerOptions,
    libraries: &[LibraryName],
    suppress_output: bool,
) -> Result<(), String> {
    let (mut project, mut diagnostics) = create_project(paths, compiler_options, libraries, &[]);
    diagnostics.extend(project.semantic());

    if let (Some(context), Some(library)) = (project.semantic_context(), project.analyzed_library())
    {
        let sources: HashSet<&FileId> = project.sources().iter().map(|s| s.file_id()).collect();
        let own = Library {
            elements: library
                .elements
                .iter()
                .filter(|element| declared_in(element).is_some_and(|file| sources.contains(&file)))
                .cloned()
                .collect(),
        };
        let type_name = |id: TypeId| spelling(context.types(), id);
        match write_to_string_with_types(&own, &type_name) {
            Ok(output) => print!("{output}"),
            Err(errs) => diagnostics.extend(errs),
        }
    }

    finish("Echo", diagnostics, Some(&project), suppress_output)
}

/// The file `element` was declared in: the file its name was written in.
/// `None` for an empty top-level `VAR_GLOBAL` block, which has no name.
fn declared_in(element: &LibraryElementKind) -> Option<FileId> {
    let span = match element {
        LibraryElementKind::DataTypeDeclaration(decl) => decl.type_name().span(),
        LibraryElementKind::FunctionDeclaration(decl) => decl.name.span(),
        LibraryElementKind::FunctionBlockDeclaration(decl) => decl.name.span(),
        LibraryElementKind::ProgramDeclaration(decl) => decl.name.span(),
        LibraryElementKind::ConfigurationDeclaration(decl) => decl.name.span(),
        LibraryElementKind::GlobalVarDeclarations(decls) => decls.first()?.span(),
        LibraryElementKind::GlobalVariableList(list) => list.name.span(),
        LibraryElementKind::InterfaceDeclaration(decl) => decl.name.span(),
    };
    Some(span.file_id)
}

pub fn tokenize(
    paths: &[PathBuf],
    compiler_options: CompilerOptions,
    suppress_output: bool,
) -> Result<(), String> {
    // Tokenize only lexes each source; library activation is irrelevant here.
    let (project, mut diagnostics) = create_project(paths, compiler_options, &[], &[]);

    for src in project.sources() {
        diagnostics.extend(tokenizer::tokenize_source(src));
    }

    finish("Tokenize", diagnostics, Some(&project), suppress_output)
}

/// Compiles source files into a bytecode container (.iplc) file.
///
/// Parses the source files, runs full analysis (type resolution + semantic
/// checks), and generates bytecode.
/// What `compile` writes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum OutputFormat {
    /// A bytecode container (`.iplc`) that the IronPLC VM runs.
    #[default]
    Iplc,
    /// A WebAssembly controller module (`.wasm`) and its manifest (`.json`)
    /// for the Open Industry Project simulator. Experimental, as OIP's
    /// controller module interface is.
    Oip,
}

/// What `compile` writes, and the options of that output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OutputOptions {
    pub format: OutputFormat,
    /// `--oip-fuel-per-scan`: with OIP output, the fuel each scan gets
    /// (REQ-OIP-cli-004).
    pub oip_fuel_per_scan: Option<u64>,
}

/// The files `compile` writes for `output` in `format`: the path itself for
/// a container, and the module and the manifest beside it, named by its
/// stem, for OIP output (REQ-OIP-cli-001).
fn output_files(output: &Path, format: OutputFormat) -> Vec<PathBuf> {
    match format {
        OutputFormat::Iplc => vec![output.to_path_buf()],
        OutputFormat::Oip => vec![output.with_extension("wasm"), output.with_extension("json")],
    }
}

pub fn compile(
    paths: &[PathBuf],
    output: &Path,
    output_options: OutputOptions,
    compiler_options: CompilerOptions,
    libraries: &[LibraryName],
    ignored_libraries: &[LibraryName],
    suppress_output: bool,
) -> Result<(), String> {
    let (mut project, mut diagnostics) =
        create_project(paths, compiler_options, libraries, ignored_libraries);
    let OutputOptions {
        format,
        oip_fuel_per_scan,
    } = output_options;
    let files = output_files(output, format);
    // The budget is part of OIP output only (REQ-OIP-cli-004).
    if oip_fuel_per_scan.is_some() && format != OutputFormat::Oip {
        return Err(String::from(
            "--oip-fuel-per-scan applies only with --output-format oip",
        ));
    }
    let mut oip_options = ironplc_oip::OipOptions::default();
    if let Some(fuel) = oip_fuel_per_scan {
        oip_options.fuel_per_scan = fuel;
    }

    // Refuse to write an output over a loaded source file. `File::create`
    // truncates immediately, so this must be diagnosed before codegen runs:
    // a non-empty diagnostic set below means no output is ever opened.
    for file in &files {
        if output_conflicts_with_source(&project, file) {
            diagnostics.extend(diagnostic(
                Problem::OutputPathConflictsWithInput,
                file,
                String::from("Choose an output path that is not an input source file"),
            ));
        }
    }

    let mut output_result = compile_project(&mut project, diagnostics);

    if let Some(container) = output_result.container {
        match format {
            OutputFormat::Iplc => {
                let mut out_file = std::fs::File::create(output)
                    .map_err(|e| format!("Failed to create output file: {e}"))?;
                container
                    .write_to(&mut out_file)
                    .map_err(|e| format!("Failed to write output file: {e}"))?;
            }
            OutputFormat::Oip => {
                let written = project
                    .lowered_program()
                    .ok_or_else(|| String::from("the compiled program was not kept"))
                    .and_then(|program| {
                        ironplc_oip::write(
                            program,
                            &container,
                            env!("CARGO_PKG_VERSION"),
                            &oip_options,
                        )
                        .map_err(|e| e.to_string())
                    });
                match written {
                    Ok(oip) => {
                        std::fs::write(&files[0], &oip.wasm)
                            .map_err(|e| format!("Failed to write output file: {e}"))?;
                        std::fs::write(&files[1], &oip.manifest)
                            .map_err(|e| format!("Failed to write output file: {e}"))?;
                    }
                    Err(reason) => output_result.diagnostics.extend(diagnostic(
                        Problem::OipOutputNotPossible,
                        output,
                        reason,
                    )),
                }
            }
        }
    }

    finish(
        "Compile",
        output_result.diagnostics,
        Some(&project),
        suppress_output,
    )
}

/// Compiles `project` to a bytecode container, on top of the `diagnostics`
/// collected so far. The result holds a container only when there is no
/// diagnostic.
fn compile_project(
    project: &mut FileBackedProject,
    diagnostics: Vec<Diagnostic>,
) -> ironplc_project::CompileOutput {
    // Build a SourceLookup that hands codegen the exact bytes the parser saw
    // for each FileId. The container's debug section SOURCE_FILE_TABLE (tag 6)
    // records a BLAKE3 hash over these so a debugger can detect drift between
    // the .iplc and the user's working copy.
    let source_lookup = HashMapSourceLookup::from_project(project);

    // The pipeline (parse, analysis, codegen) is owned by `ironplc-project`.
    // Handing it the diagnostics collected so far is what makes a
    // discovery-time problem suppress the container while still letting
    // analysis run against the files that did resolve.
    ironplc_project::compile(project, &source_lookup, diagnostics)
}

/// Codegen [`SourceLookup`](ironplc_codegen::SourceLookup) backed by an
/// in-memory map populated from the project's loaded sources. The map
/// owns the bytes so the lookup can outlive any borrow on the project.
struct HashMapSourceLookup(std::collections::HashMap<ironplc_dsl::core::FileId, Vec<u8>>);

impl HashMapSourceLookup {
    fn from_project(project: &FileBackedProject) -> Self {
        HashMapSourceLookup(
            project
                .sources()
                .iter()
                .map(|src| (src.file_id().clone(), src.as_string().as_bytes().to_vec()))
                .collect(),
        )
    }
}

impl ironplc_codegen::SourceLookup for HashMapSourceLookup {
    fn source_bytes(&self, file_id: &ironplc_dsl::core::FileId) -> Option<&[u8]> {
        self.0.get(file_id).map(Vec::as_slice)
    }
}

/// Prints every diagnostic a command collected and derives the command's
/// final result from that same collection: `Ok` when there are none,
/// otherwise `Err` naming the command and the problem count.
///
/// This is the single fold point from diagnostics (data) to exit status
/// (control flow). Commands accumulate diagnostics from every stage —
/// discovery, parsing, analysis, codegen — and must not decide
/// success/failure anywhere else, so that a problem in one stage never
/// prevents a later stage from reporting its own.
fn finish(
    command: &str,
    diagnostics: Vec<Diagnostic>,
    project: Option<&FileBackedProject>,
    suppress_output: bool,
) -> Result<(), String> {
    if diagnostics.is_empty() {
        return Ok(());
    }
    trace!("Errors {diagnostics:?}");
    handle_diagnostics(&diagnostics, project, suppress_output);
    Err(format!(
        "{command} failed with {} problem(s)",
        diagnostics.len()
    ))
}

/// Builds a project from `paths`, returning it with every diagnostic that
/// loading produced, which callers fold into their result via [`finish`].
fn create_project(
    paths: &[PathBuf],
    compiler_options: CompilerOptions,
    libraries: &[LibraryName],
    ignored_libraries: &[LibraryName],
) -> (FileBackedProject, Vec<Diagnostic>) {
    FileBackedProject::load(
        paths,
        compiler_options,
        libraries,
        ignored_libraries,
        &FileAccess::unrestricted(),
    )
}

/// Prints the diagnostics to standard error unless output is suppressed.
fn handle_diagnostics(
    diagnostics: &[Diagnostic],
    project: Option<&FileBackedProject>,
    suppress_output: bool,
) {
    if !suppress_output {
        let choice = if use_color_on_stderr() {
            ColorChoice::Always
        } else {
            ColorChoice::Never
        };
        write_diagnostics(
            &mut StandardStream::stderr(choice).lock(),
            diagnostics,
            project,
        );
    }
}

/// Writes the diagnostics, with the source each one refers to, to `writer`.
fn write_diagnostics(
    writer: &mut impl WriteColor,
    diagnostics: &[Diagnostic],
    project: Option<&FileBackedProject>,
) {
    let config = codespan_reporting::term::Config::default();

    let mut files: SimpleFiles<String, &str> = SimpleFiles::new();

    let mut unique_files: HashSet<&FileId> = HashSet::new();
    for diagnostic in diagnostics {
        for file_id in diagnostic.file_ids() {
            unique_files.insert(file_id);
        }
    }

    let mut files_to_ids: HashMap<&FileId, usize> = HashMap::new();
    let empty_source = &"".to_owned();
    match project {
        Some(set) => {
            for file_id in unique_files {
                if let Some(content) = set.get(file_id) {
                    let id = files.add(file_id.to_string(), content.as_string());
                    files_to_ids.insert(file_id, id);
                } else {
                    let id = files.add(file_id.to_string(), empty_source);
                    files_to_ids.insert(file_id, id);
                }
            }
        }
        None => {
            for file_id in unique_files {
                let id = files.add(file_id.to_string(), empty_source);
                files_to_ids.insert(file_id, id);
            }
        }
    }

    diagnostics.iter().for_each(|d| {
        let diagnostic = map_diagnostic(d, &files_to_ids);

        let _ = term::emit_to_write_style(writer, &config, &files, &diagnostic).map_err(|err| {
            error!("Failed writing to terminal: {err}");
            1usize
        });
    });
}

/// Builds the documentation URL for a diagnostic surfaced on the command line.
///
/// `channel=cli` marks the origin; everything else about the URL — the section
/// the code documents into, the version, the Rust source location — is
/// [`Diagnostic::help_url`]'s business, so the CLI cannot drift from the other
/// channels.
fn problem_help_url(diagnostic: &Diagnostic) -> String {
    diagnostic.help_url(env!("CARGO_PKG_VERSION"), "cli")
}

fn map_diagnostic(
    diagnostic: &Diagnostic,
    file_to_id: &HashMap<&FileId, usize>,
) -> CodeSpanDiagnostic<usize> {
    let description = diagnostic.description();

    // Set the primary labels
    let mut labels = vec![map_label(
        &diagnostic.primary,
        LabelStyle::Primary,
        file_to_id,
    )];

    // Add any secondary labels
    labels.extend(
        diagnostic
            .secondary
            .iter()
            .map(|lbl| map_label(lbl, LabelStyle::Secondary, file_to_id)),
    );

    // Existing help notes, then a trailing link to the problem-code docs so a
    // CLI user can follow the same reference page the editor and playground link
    // to (and so that follow-through is attributable to the CLI in analytics).
    let mut notes = diagnostic.help().to_vec();
    notes.push(format!("Learn more: {}", problem_help_url(diagnostic)));

    CodeSpanDiagnostic::new(Severity::Error)
        .with_code(diagnostic.code.clone())
        .with_message(description)
        .with_labels(labels)
        .with_notes(notes)
}

fn map_label(
    label: &Label,
    style: LabelStyle,
    file_to_id: &HashMap<&FileId, usize>,
) -> CodeSpanLabel<usize> {
    let range = Range {
        start: label.location.start,
        end: label.location.end,
    };
    let id = file_to_id.get(&label.file_id);
    CodeSpanLabel::new(style, *id.unwrap_or(&0), range).with_message(&label.message)
}

/// Returns `true` when `output` refers to the same file as any loaded source.
///
/// Paths are canonicalized before comparison so relative-vs-absolute
/// differences and symbolic links resolve to the same target. When `output`
/// does not yet exist its canonicalization fails, so there is no conflict.
///
/// Hard-link aliasing is NOT caught: two names for one inode are genuinely
/// distinct paths with nothing for `canonicalize` to resolve, so writing
/// through one destroys a source reached by the other. Comparing device and
/// inode instead of canonical paths would close that hole.
fn output_conflicts_with_source(project: &FileBackedProject, output: &Path) -> bool {
    let Ok(output) = canonicalize(output) else {
        return false;
    };
    project.sources().iter().any(|source| {
        canonicalize(PathBuf::from(source.file_id().to_string()))
            .map(|resolved| resolved == output)
            .unwrap_or(false)
    })
}

fn diagnostic(problem: Problem, path: &Path, message: String) -> Vec<Diagnostic> {
    vec![Diagnostic::problem(
        problem,
        Label::file(FileId::from_path(path), message),
    )]
}

#[cfg(test)]
mod xml_member_tests;

#[cfg(test)]
mod oip_output_tests;

#[cfg(test)]
mod tests;

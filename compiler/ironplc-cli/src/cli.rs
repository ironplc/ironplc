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
    env,
    ffi::OsStr,
    fs::{canonicalize, metadata},
    io::{stderr, IsTerminal},
    ops::Range,
    path::{Path, PathBuf},
};

use ironplc_parser::options::CompilerOptions;
use ironplc_sources::discovery::{DiscoveredProject, NamedProject};
use ironplc_sources::libraries::LibraryReference;
use ironplc_sources::LibraryName;

use ironplc_project::tokenizer;
use ironplc_project::{FileBackedProject, Project};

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

    // Build a SourceLookup that hands codegen the exact bytes the parser saw
    // for each FileId. The container's debug section SOURCE_FILE_TABLE (tag 6)
    // records a BLAKE3 hash over these so a debugger can detect drift between
    // the .iplc and the user's working copy.
    let source_lookup = HashMapSourceLookup::from_project(&project);

    // The pipeline (parse, analysis, codegen) is owned by `ironplc-project`.
    // Handing it the diagnostics collected so far is what makes a
    // discovery-time problem suppress the container while still letting
    // analysis run against the files that did resolve.
    let mut output_result = ironplc_project::compile(&mut project, &source_lookup, diagnostics);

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

/// Builds a project from `paths`, running discovery and loading every
/// resolvable file.
///
/// Returns the project together with every diagnostic discovery produced
/// (an unresolvable `.plcproj` entry, a referenced-but-unbundled
/// compatibility library, or an unreadable source file). Nothing is
/// printed here and nothing aborts: the project contains every file that
/// DID resolve, so callers run their normal work (analysis, codegen, ...)
/// against it — real diagnostics in the resolvable files must not be
/// hidden behind a discovery-time problem — and fold the returned
/// diagnostics into their final result via [`finish`].
fn create_project(
    paths: &[PathBuf],
    compiler_options: CompilerOptions,
    libraries: &[LibraryName],
    ignored_libraries: &[LibraryName],
) -> (FileBackedProject, Vec<Diagnostic>) {
    trace!("Reading paths {paths:?}");
    let mut files: Vec<PathBuf> = vec![];
    // Explicit `--library` activation, plus any libraries discovered project
    // files reference. The explicit set is applied first so it takes
    // precedence in ordering; discovered libraries are appended, deduplicated.
    let mut activated_libraries: Vec<LibraryName> = libraries.to_vec();
    let mut diagnostics: Vec<Diagnostic> = vec![];
    // References are resolved once every path is known, because a project
    // named on the command line satisfies another's reference to it
    // (`REQ-CL-sources-009`).
    let mut references: Vec<LibraryReference> = vec![];
    let mut projects: Vec<NamedProject> = vec![];

    for path in paths {
        let mut found = enumerate_files(path);
        files.append(&mut found.files);
        references.append(&mut found.references);
        projects.append(&mut found.projects);
        diagnostics.extend(found.diagnostics);
    }
    let project_names: Vec<String> = projects.iter().map(|p| p.name.clone()).collect();

    // A reference the caller named with `--ignore-library` activates nothing
    // and reports nothing (`REQ-CL-sources-010`); `--library` is not affected.
    let (discovered_libraries, library_diagnostics) =
        ironplc_sources::libraries::LibraryRegistry::bundled().resolve_references_with(
            &references,
            &project_names,
            ignored_libraries,
        );
    for library in discovered_libraries {
        if !activated_libraries.contains(&library) {
            activated_libraries.push(library);
        }
    }
    diagnostics.extend(library_diagnostics);

    // Create the project
    let mut project = FileBackedProject::with_options(compiler_options);
    project.set_activated_libraries(activated_libraries);

    for file_path in files {
        if let Err(err) = project.push(FileId::from_path(&file_path)) {
            diagnostics.push(err);
        }
    }
    for named in &projects {
        for file_path in &named.files {
            project.set_file_project(FileId::from_path(file_path), &named.name);
        }
        project.set_project_manifest(&named.name, FileId::from_path(&named.manifest));
    }

    (project, diagnostics)
}

/// Enumerates all files at the path.
///
/// Project discovery decides what the path means -- a `.sln`/`.plcproj`
/// or the folder holding one is a TwinCAT project, a `plc.xml` or its
/// folder is a Beremiz project, and anything else is enumerated as loose
/// source files. Naming a manifest is how a user says which project they
/// mean when a folder holds more than one.
///
/// Discovery problems that shouldn't stop the rest of the project from
/// being enumerated (e.g. a `.plcproj` `<Compile Include="...">` entry
/// that doesn't resolve to a real file) are returned alongside whatever
/// files DID resolve, rather than aborting enumeration entirely -- but
/// they are still genuine errors: the caller must still fail the overall
/// command if this returns any diagnostics.
fn enumerate_files(path: &PathBuf) -> Enumerated {
    // Get the canonical path so that error messages are unambiguous
    let path = match canonicalize(path) {
        Ok(path) => path,
        Err(e) => {
            return Enumerated::failed(diagnostic(
                Problem::CannotCanonicalizePath,
                path,
                format!("{}, {}", path.display(), e),
            ));
        }
    };

    // Determine what kind of path we have.
    let metadata = match metadata(&path) {
        Ok(metadata) => metadata,
        Err(e) => {
            return Enumerated::failed(diagnostic(
                Problem::CannotReadMetadata,
                &path,
                e.to_string(),
            ));
        }
    };
    if metadata.is_symlink() {
        return Enumerated::failed(diagnostic(
            Problem::SymlinkUnsupported,
            &path,
            String::from(""),
        ));
    }

    enumerate_project(ironplc_sources::discovery::discover(&path))
}

/// What enumerating one path found.
struct Enumerated {
    files: Vec<PathBuf>,
    /// The library references the path's project declares, unresolved.
    references: Vec<LibraryReference>,
    /// The projects the path holds, each with the files it brought.
    projects: Vec<NamedProject>,
    diagnostics: Vec<Diagnostic>,
}

impl Enumerated {
    fn failed(diagnostics: Vec<Diagnostic>) -> Self {
        Enumerated {
            files: vec![],
            references: vec![],
            projects: vec![],
            diagnostics,
        }
    }
}

/// Flattens a discovered project into the files, library references, and
/// problems [`enumerate_files`] reports.
///
/// Resolving the references is left to the caller, which knows every project
/// being loaded together.
fn enumerate_project(discovered: Result<DiscoveredProject, Diagnostic>) -> Enumerated {
    match discovered {
        Ok(project) => Enumerated {
            files: project.files,
            references: project.library_references,
            projects: project.projects,
            diagnostics: project.errors,
        },
        Err(e) => Enumerated::failed(vec![e]),
    }
}

/// Decides whether to color what is written to standard error.
///
/// Color is for a person reading a terminal: escape codes in piped output
/// are noise to the program reading it. `no_color` and `term` are the values
/// of those environment variables. `NO_COLOR` counts only when it is not
/// empty, as <https://no-color.org> specifies; termcolor's own
/// `ColorChoice::Auto` differs there, and does not look for a terminal.
fn color_choice(is_terminal: bool, no_color: Option<&OsStr>, term: Option<&OsStr>) -> ColorChoice {
    let refused = no_color.is_some_and(|value| !value.is_empty());
    let incapable = term.is_some_and(|value| value == "dumb");
    if is_terminal && !refused && !incapable {
        ColorChoice::Always
    } else {
        ColorChoice::Never
    }
}

/// Prints the diagnostics to standard error unless output is suppressed.
fn handle_diagnostics(
    diagnostics: &[Diagnostic],
    project: Option<&FileBackedProject>,
    suppress_output: bool,
) {
    if !suppress_output {
        let choice = color_choice(
            stderr().is_terminal(),
            env::var_os("NO_COLOR").as_deref(),
            env::var_os("TERM").as_deref(),
        );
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

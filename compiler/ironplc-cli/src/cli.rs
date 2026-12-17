//! Implements the command line behavior.

use codespan_reporting::{
    diagnostic::{Diagnostic as CodeSpanDiagnostic, Label as CodeSpanLabel, LabelStyle, Severity},
    files::SimpleFiles,
    term::{
        self,
        termcolor::{ColorChoice, StandardStream},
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
    fs::{canonicalize, metadata},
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
pub fn compile(
    paths: &[PathBuf],
    output: &Path,
    compiler_options: CompilerOptions,
    libraries: &[LibraryName],
    ignored_libraries: &[LibraryName],
    suppress_output: bool,
) -> Result<(), String> {
    let (mut project, mut diagnostics) =
        create_project(paths, compiler_options, libraries, ignored_libraries);

    // Refuse to write the container over a loaded source file. `File::create`
    // truncates immediately, so this must be diagnosed before codegen runs:
    // a non-empty diagnostic set below means no output is ever opened.
    if output_conflicts_with_source(&project, output) {
        diagnostics.extend(diagnostic(
            Problem::OutputPathConflictsWithInput,
            output,
            String::from("Choose an output path that is not an input source file"),
        ));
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
    let output_result = ironplc_project::compile(&mut project, &source_lookup, diagnostics);

    if let Some(container) = output_result.container {
        // Write the container to the output file
        let mut out_file = std::fs::File::create(output)
            .map_err(|e| format!("Failed to create output file: {e}"))?;
        container
            .write_to(&mut out_file)
            .map_err(|e| format!("Failed to write output file: {e}"))?;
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

/// Converts an IronPLC diagnostic into the
fn handle_diagnostics(
    diagnostics: &[Diagnostic],
    project: Option<&FileBackedProject>,
    suppress_output: bool,
) {
    if !suppress_output {
        let writer = StandardStream::stderr(ColorChoice::Always);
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

            let _ = term::emit_to_write_style(&mut writer.lock(), &config, &files, &diagnostic)
                .map_err(|err| {
                    error!("Failed writing to terminal: {err}");
                    1usize
                });
        });
    }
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
mod tests {
    use ironplc_test::shared_resource_path;

    use ironplc_parser::options::CompilerOptions;

    use crate::{cli::check, cli::compile, cli::tokenize, test_helpers::resource_path};

    // The plain valid/syntax-error/semantic-error outcomes of check, echo,
    // tokenize, and compile against the shared fixtures are asserted by the
    // subprocess suite in tests/cli.rs, which pins the exit-code and
    // stdout/stderr contract as well. The tests here cover what that suite
    // cannot reach: directory input, the diagnostic-accumulation contract
    // (the `problem_count` cases below), XML tokenize, container round-trip,
    // and help-URL formatting.

    /// Extracts the problem count from a command's failure message
    /// (`"<Command> failed with N problem(s)"`). The count is the observable
    /// that proves how many stages contributed diagnostics: a
    /// discovery-only failure reports 1, while discovery + a real
    /// analysis finding reports 2 or more.
    fn problem_count(err: &str) -> usize {
        err.rsplit_once(" failed with ")
            .and_then(|(_, rest)| rest.strip_suffix(" problem(s)"))
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("not a command failure message: {err}"))
    }

    #[test]
    fn problem_help_url_when_diagnostic_then_url_tagged_for_cli() {
        use ironplc_dsl::core::SourceSpan;
        use ironplc_dsl::diagnostic::{Diagnostic, Label};
        use ironplc_problems::Problem;

        let diag = Diagnostic::problem(
            Problem::SyntaxError,
            Label::span(SourceSpan::default(), "some error".to_string()),
        )
        .with_source("compiler/analyzer/src/rule_example.rs", 42);

        let url = super::problem_help_url(&diag);
        assert!(url.contains("/reference/compiler/problems/"));
        assert!(url.contains("?version="));
        assert!(url.contains("&channel=cli"));
        assert!(url.contains("&file=compiler/analyzer/src/rule_example.rs"));
        assert!(url.contains("&line=42"));
    }

    #[test]
    fn check_first_steps_dir_when_valid_syntax_then_ok() {
        let paths = vec![resource_path("set")];
        let result = check(&paths, CompilerOptions::default(), &[], &[], true);
        assert!(result.is_ok())
    }

    #[test]
    fn check_when_plcproj_references_missing_file_then_error() {
        // Maintainer feedback on the PR that introduced discovery
        // continuing past one bad `.plcproj` entry: the missing
        // reference itself must still fail the overall command, even
        // though discovery no longer aborts because of it.
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(
            dir.path().join("project.plcproj"),
            r#"<Project>
  <ItemGroup>
    <Compile Include="MISSING.TcPOU" />
  </ItemGroup>
</Project>"#,
        )
        .unwrap();

        let paths = vec![dir.path().to_path_buf()];
        let result = check(&paths, CompilerOptions::default(), &[], &[], true);
        assert!(result.is_err())
    }

    #[test]
    fn check_when_plcproj_named_as_file_argument_then_loads_its_sources() {
        // A manifest given by name resolves as a project rather than
        // being read as source text -- this is how a user says which
        // project they mean when a directory holds more than one.
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(
            dir.path().join("A.st"),
            "PROGRAM A\nVAR\n    x : INT;\nEND_VAR\n    x := UNDECLARED_VAR;\nEND_PROGRAM",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("project.plcproj"),
            r#"<Project>
  <ItemGroup>
    <Compile Include="A.st" />
  </ItemGroup>
</Project>"#,
        )
        .unwrap();

        let paths = vec![dir.path().join("project.plcproj")];
        let err = check(&paths, CompilerOptions::default(), &[], &[], true).unwrap_err();

        // Exactly the semantic error in A.st: the .plcproj resolved to
        // its sources instead of being parsed as Structured Text, which
        // would have produced a syntax error against the XML itself.
        assert_eq!(problem_count(&err), 1, "{err}");
    }

    #[test]
    fn check_when_ambiguous_plcproj_directory_then_naming_one_resolves_it() {
        // Two .plcproj in one folder name no single project, so the
        // folder is enumerated as loose sources -- MISSING.TcPOU is never
        // looked for, because no project file was followed. Naming one
        // resolves that project, and its missing entry then fails.
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(dir.path().join("A.st"), "PROGRAM A\nEND_PROGRAM").unwrap();
        for name in ["AAA.plcproj", "ZZZ.plcproj"] {
            std::fs::write(
                dir.path().join(name),
                r#"<Project>
  <ItemGroup>
    <Compile Include="A.st" />
    <Compile Include="MISSING.TcPOU" />
  </ItemGroup>
</Project>"#,
            )
            .unwrap();
        }

        assert!(check(
            &[dir.path().to_path_buf()],
            CompilerOptions::default(),
            &[],
            &[],
            true
        )
        .is_ok());

        let named = vec![dir.path().join("ZZZ.plcproj")];
        let err = check(&named, CompilerOptions::default(), &[], &[], true).unwrap_err();
        assert_eq!(problem_count(&err), 1, "{err}");
    }

    #[test]
    fn check_when_plcproj_has_valid_and_missing_entries_then_semantic_error_still_surfaces() {
        // The valid entry must still be loaded and checked -- not just
        // that the overall command fails (which a discovery-time-only
        // failure would also produce), but specifically that
        // project.semantic() actually ran against it. A.st here has a
        // real semantic error (an undeclared variable): if analysis
        // never ran, the failure message would report only the single
        // discovery problem -- a count of 2 or more is what
        // distinguishes "aborted before checking" from "checked, and
        // found a real bug".
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(
            dir.path().join("A.st"),
            "PROGRAM A\nVAR\n    x : INT;\nEND_VAR\n    x := UNDECLARED_VAR;\nEND_PROGRAM",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("project.plcproj"),
            r#"<Project>
  <ItemGroup>
    <Compile Include="A.st" />
    <Compile Include="MISSING.TcPOU" />
  </ItemGroup>
</Project>"#,
        )
        .unwrap();

        let paths = vec![dir.path().to_path_buf()];
        let result = check(&paths, CompilerOptions::default(), &[], &[], true);
        let err = result.unwrap_err();
        assert!(
            problem_count(&err) >= 2,
            "expected the discovery problem AND a semantic problem, got: {err}"
        );
    }

    #[test]
    fn check_when_plcproj_references_unbundled_library_then_still_runs_analysis() {
        // A project referencing a library IronPLC doesn't bundle (P6011)
        // must not prevent analysis of the project's own files -- same
        // reasoning as the missing-.plcproj-entry case above, for the
        // other kind of discovery-time diagnostic.
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(
            dir.path().join("A.st"),
            "PROGRAM A\nVAR\n    x : INT;\nEND_VAR\n    x := UNDECLARED_VAR;\nEND_PROGRAM",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("project.plcproj"),
            r#"<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <ItemGroup>
    <Compile Include="A.st" />
    <PlaceholderReference Include="NotBundled" />
  </ItemGroup>
</Project>"#,
        )
        .unwrap();

        let paths = vec![dir.path().to_path_buf()];
        let result = check(&paths, CompilerOptions::default(), &[], &[], true);
        let err = result.unwrap_err();
        assert!(
            problem_count(&err) >= 2,
            "expected the P6011 discovery problem AND a semantic problem, got: {err}"
        );
    }

    fn write_project(dir: &std::path::Path, name: &str, body: &str, references: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("A.st"), body).unwrap();
        std::fs::write(
            dir.join(format!("{name}.plcproj")),
            format!(
                r#"<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <PropertyGroup><Name>{name}</Name></PropertyGroup>
  <ItemGroup>
    <Compile Include="A.st" />
    {references}
  </ItemGroup>
</Project>"#
            ),
        )
        .unwrap();
    }

    #[test]
    fn check_when_referenced_project_also_named_then_no_missing_library_and_types_resolve() {
        let root = tempfile::TempDir::new().unwrap();
        let lib = root.path().join("lib");
        let app = root.path().join("app");
        write_project(
            &lib,
            "SiblingLib",
            "FUNCTION_BLOCK FB_Shared\nEND_FUNCTION_BLOCK",
            "",
        );
        write_project(
            &app,
            "App",
            "PROGRAM Main\nVAR\n    x : FB_Shared;\nEND_VAR\nEND_PROGRAM",
            r#"<PlaceholderReference Include="SiblingLib" />"#,
        );

        let result = check(
            &[app.clone(), lib],
            CompilerOptions::default(),
            &[],
            &[],
            true,
        );
        assert!(result.is_ok(), "{result:?}");

        // Without the sibling, the reference is reported as unbundled.
        let err = check(&[app], CompilerOptions::default(), &[], &[], true).unwrap_err();
        assert!(problem_count(&err) >= 1, "{err}");
    }

    #[test]
    fn create_project_when_two_projects_then_analysis_knows_each_files_project() {
        use ironplc_dsl::core::{FileId, Id};
        use ironplc_project::project::Project;

        let root = tempfile::TempDir::new().unwrap();
        let lib = root.path().join("lib");
        let app = root.path().join("app");
        write_project(
            &lib,
            "SiblingLib",
            "FUNCTION_BLOCK FB_Shared\nEND_FUNCTION_BLOCK",
            "",
        );
        write_project(
            &app,
            "App",
            "PROGRAM Main\nVAR\n    x : FB_Shared;\nEND_VAR\nEND_PROGRAM",
            r#"<PlaceholderReference Include="SiblingLib" />"#,
        );

        let (mut project, _) = super::create_project(
            &[app.clone(), lib.clone()],
            CompilerOptions::default(),
            &[],
            &[],
        );
        project.semantic();

        let files = project.semantic_context().unwrap().library_files();
        let library_of = |dir: &std::path::Path| {
            let path = std::fs::canonicalize(dir.join("A.st")).unwrap();
            files.library_of(&FileId::from_path(&path)).cloned()
        };
        assert_eq!(library_of(&lib), Some(Id::from("SiblingLib")));
        assert_eq!(library_of(&app), Some(Id::from("App")));
    }

    #[test]
    fn check_when_type_prefix_names_project_loaded_alongside_then_ok_else_error() {
        use ironplc_parser::options::Dialect;

        let root = tempfile::TempDir::new().unwrap();
        let lib = root.path().join("lib");
        write_project(
            &lib,
            "SiblingLib",
            "FUNCTION_BLOCK FB_Shared\nEND_FUNCTION_BLOCK",
            "",
        );
        let app_with = |name: &str, prefix: &str| {
            let app = root.path().join(name);
            write_project(
                &app,
                "App",
                &format!("PROGRAM Main\nVAR\n    x : {prefix}.FB_Shared;\nEND_VAR\nEND_PROGRAM"),
                r#"<PlaceholderReference Include="SiblingLib" />"#,
            );
            app
        };
        let options = CompilerOptions::from_dialect(Dialect::TwinCat);

        let named = app_with("named", "SiblingLib");
        let result = check(&[named, lib.clone()], options, &[], &[], true);
        assert!(result.is_ok(), "{result:?}");

        let unknown = app_with("unknown", "Nonsense");
        let (mut project, _) = super::create_project(&[unknown, lib], options, &[], &[]);
        let codes: Vec<String> = ironplc_project::project::Project::semantic(&mut project)
            .into_iter()
            .map(|diagnostic| diagnostic.code)
            .collect();
        assert_eq!(codes, ["P2046"]);
    }

    #[test]
    fn tokenize_xml_when_valid_syntax_then_ok() {
        let paths = vec![resource_path("simple.xml")];
        let result = tokenize(&paths, CompilerOptions::default(), true);
        assert!(result.is_ok())
    }

    #[test]
    fn compile_when_plcproj_references_unbundled_library_then_error_and_no_container() {
        // Codegen runs only on a project with no problems at all. A
        // discovery-time diagnostic (P6011, unbundled library) fails the
        // command AND suppresses the container: a failing command must
        // not leave behind a deployable artifact, even when the program
        // never calls anything from the unbundled library. (If P6011
        // should ever stop blocking compilation, the fix is diagnostic
        // severities -- make it a warning -- not a codegen exception.)
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(
            dir.path().join("A.st"),
            "PROGRAM A\nVAR\n    x : INT;\nEND_VAR\n    x := 1;\nEND_PROGRAM",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("project.plcproj"),
            r#"<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <ItemGroup>
    <Compile Include="A.st" />
    <PlaceholderReference Include="NotBundled" />
  </ItemGroup>
</Project>"#,
        )
        .unwrap();

        let paths = vec![dir.path().to_path_buf()];
        let output = tempfile::NamedTempFile::new().unwrap();
        let result = compile(
            &paths,
            output.path(),
            CompilerOptions::default(),
            &[],
            &[],
            true,
        );

        assert!(result.is_err());
        assert_eq!(output.path().metadata().unwrap().len(), 0);
    }

    #[test]
    fn compile_when_output_is_valid_container_then_roundtrips() {
        let paths = vec![shared_resource_path("steel_thread.st")];
        let output = tempfile::NamedTempFile::new().unwrap();
        compile(
            &paths,
            output.path(),
            CompilerOptions::default(),
            &[],
            &[],
            true,
        )
        .unwrap();

        // Verify the output is a valid container by reading it back
        let mut file = std::fs::File::open(output.path()).unwrap();
        let container = ironplc_container::Container::read_from(&mut file).unwrap();
        assert_eq!(container.header.num_variables, 2);
        assert_eq!(container.header.num_functions, 2);
    }

    #[test]
    fn compile_when_structured_variable_then_error() {
        use std::io::Write;

        let mut source = tempfile::NamedTempFile::new().unwrap();
        write!(
            source,
            "FUNCTION MY_FUNC : BOOL
  VAR_INPUT
      x : BYTE;
  END_VAR
      IF setup.EXTENDED_ASCII THEN
          MY_FUNC := TRUE;
      ELSE
          MY_FUNC := FALSE;
      END_IF;
  END_FUNCTION
  PROGRAM main
  VAR
      result : BOOL;
  END_VAR
      result := MY_FUNC(x := BYTE#65);
  END_PROGRAM"
        )
        .unwrap();

        let output = tempfile::NamedTempFile::new().unwrap();
        let result = compile(
            &[source.path().to_path_buf()],
            output.path(),
            CompilerOptions::default(),
            &[],
            &[],
            true,
        );
        assert!(result.is_err());
    }
}

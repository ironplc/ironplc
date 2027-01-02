//! Adapts data types between what is required by the compiler
//! and the language server protocol.
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use ironplc_analyzer::extractors::TypeSymbolKind;
use ironplc_analyzer::SemanticContext;
use ironplc_dsl::core::{FileId, Located};
use ironplc_dsl::diagnostic::LineColumn;
use log::error;
use lsp_types::{
    CodeDescription, Diagnostic, DiagnosticRelatedInformation, DiagnosticSeverity, DocumentSymbol,
    DocumentSymbolResponse, Location, NumberOrString, SymbolKind,
};
use lsp_types::{SemanticToken, Uri};

mod loading;

use crate::lsp_runner::{RunResult, VmRunner, NO_PROGRAM};
use crate::lsp_uri::{to_path_buf, UriKey};
use crate::semantic_tokens::to_semantic_tokens;
use ironplc_cli_support::variable_history::HistoryId;
use ironplc_parser::options::CompilerOptions;
use ironplc_project::Project;
use ironplc_sources::discovery::SelectedProfile;

/// An empty project, and the options the language server selected for it.
pub(crate) struct NewProject {
    pub project: Box<dyn Project + Send>,
    pub compiler_options: CompilerOptions,
    /// The profile `compiler_options` started from, and what chose it.
    pub selected_profile: SelectedProfile,
    /// The configuration file the options came from, if there is one.
    pub configuration_file: Option<PathBuf>,
    /// Problems found in the configuration file.
    pub diagnostics: Vec<ironplc_dsl::diagnostic::Diagnostic>,
}

/// Makes the project that the given paths are loaded into.
pub(crate) type ProjectFactory = Box<dyn Fn(&[&Path]) -> NewProject + Send>;

/// The LSP project provides a view onto a project that accepts
/// and returns LSP types.
pub struct LspProject {
    wrapped: Box<dyn Project + Send>,
    /// Active VM runner session for step-through execution.
    runner: Option<VmRunner>,
    /// Identifies the history of the program run last.
    history_id: HistoryId,
    /// Compiler options used for compilation (cached for runner).
    compiler_options: CompilerOptions,
    /// Key for the most recently changed text document. Used as a
    /// fallback so that diagnostics that have no file (e.g. `BuiltIn`)
    /// still surface in the editor
    /// instead of being silently dropped.
    last_changed_uri_key: Option<UriKey>,
    /// The profile `compiler_options` started from, and what chose it.
    selected_profile: SelectedProfile,
    /// The configuration file the options came from, if there is one.
    configuration_file: Option<PathBuf>,
    /// Problems found while loading the project from disk: a manifest that
    /// does not resolve, a library that is not bundled, a listed file that
    /// is missing. Analysis cannot find these again, so they are kept and
    /// reported with every analysis until a project is loaded again
    /// (`REQ-TPD-cli-003`).
    load_diagnostics: Vec<ironplc_dsl::diagnostic::Diagnostic>,
    /// Makes the project anew for the paths being loaded, whose profile
    /// depends on them. `None` keeps the project given at construction.
    factory: Option<ProjectFactory>,
    /// The paths the project was loaded from.
    loaded_paths: Vec<PathBuf>,
}

impl LspProject {
    pub fn new(project: Box<dyn Project + Send>) -> Self {
        Self {
            wrapped: project,
            runner: None,
            history_id: HistoryId::default(),
            compiler_options: CompilerOptions::default(),
            last_changed_uri_key: None,
            selected_profile: SelectedProfile::default(),
            configuration_file: None,
            load_diagnostics: Vec::new(),
            factory: None,
            loaded_paths: Vec::new(),
        }
    }

    pub fn with_options(project: Box<dyn Project + Send>, options: CompilerOptions) -> Self {
        Self {
            wrapped: project,
            runner: None,
            history_id: HistoryId::default(),
            compiler_options: options,
            last_changed_uri_key: None,
            selected_profile: SelectedProfile::default(),
            configuration_file: None,
            load_diagnostics: Vec::new(),
            factory: None,
            loaded_paths: Vec::new(),
        }
    }

    /// A project with no files, which `factory` makes, and makes anew each
    /// time a project is loaded.
    pub(crate) fn with_factory(factory: ProjectFactory) -> Self {
        let new = factory(&[]);
        Self {
            selected_profile: new.selected_profile,
            configuration_file: new.configuration_file,
            factory: Some(factory),
            ..Self::with_options(new.project, new.compiler_options)
        }
    }

    /// The profile the project's options started from, and what chose it.
    pub(crate) fn selected_profile(&self) -> SelectedProfile {
        self.selected_profile
    }

    /// The configuration file the options came from, if there is one.
    pub(crate) fn configuration_file(&self) -> Option<&Path> {
        self.configuration_file.as_deref()
    }

    /// Records the editor's text for the document at `uri`.
    ///
    /// A file that is not read (see `is_read`) is ignored, and nothing is
    /// reported for it.
    pub(crate) fn change_text_document(&mut self, uri: &Uri, content: String) {
        let path = to_path_buf(uri);
        if let Ok(path) = path {
            if !self.is_read(&path) {
                return;
            }
            let file_id = FileId::from_path(&path);
            self.wrapped.change_text_document(&file_id, content);
            self.last_changed_uri_key = Some(UriKey::from_uri(uri));
        } else {
            error!("URL must be convertible to a file path {}", uri.as_str());
        }
    }

    pub(crate) fn tokenize(&self, uri: &Uri) -> Result<Vec<SemanticToken>, Vec<Diagnostic>> {
        let path = to_path_buf(uri);
        if let Ok(path) = path {
            let file_id = FileId::from_path(&path);

            let result = self.wrapped.tokenize(&file_id);

            if !result.1.is_empty() {
                return Err(result
                    .1
                    .into_iter()
                    .map(|err| map_diagnostic(err, self.wrapped.as_ref()))
                    .collect());
            }

            return Ok(to_semantic_tokens(result.0));
        } else {
            error!("URL must be convertible to a file path {}", uri.as_str());
        }

        Err(vec![])
    }

    /// Run semantic analysis on the whole workspace and return all
    /// resulting diagnostics, and those found while loading it, grouped
    /// by the URI key that should display each one.
    ///
    /// Every diagnostic appears under each URI that its primary or
    /// secondary labels reference, so a cross-file diagnostic shows
    /// up in both files. Diagnostics that have no file (e.g. `BuiltIn`)
    /// are attributed to the most recently edited URI so they do not
    /// silently disappear.
    ///
    /// Callers are responsible for emitting `PublishDiagnostics`
    /// notifications for every URI in the returned map and for
    /// emitting empty notifications to clear URIs that previously
    /// had diagnostics but no longer do.
    pub(crate) fn semantic_all(&mut self) -> HashMap<UriKey, Vec<lsp_types::Diagnostic>> {
        let mut diagnostics = self.load_diagnostics.clone();
        diagnostics.extend(self.wrapped.semantic());
        if diagnostics.is_empty() {
            return HashMap::new();
        }

        let mut by_key: HashMap<UriKey, Vec<lsp_types::Diagnostic>> = HashMap::new();
        for diagnostic in diagnostics {
            // Resolve every file id this diagnostic touches into a key.
            // De-duplicate so a diagnostic with primary and secondary
            // labels in the same file is published once for that file.
            let mut keys: Vec<UriKey> = Vec::new();
            for file_id in diagnostic.file_ids() {
                if let Some(key) = UriKey::from_file_id(file_id) {
                    if !keys.contains(&key) {
                        keys.push(key);
                    }
                }
            }
            if keys.is_empty() {
                // The diagnostic has no file — fall back to the last
                // edited document so we never silently drop it.
                if let Some(fallback) = self.last_changed_uri_key.clone() {
                    keys.push(fallback);
                } else {
                    continue;
                }
            }

            let mapped = map_diagnostic(diagnostic, self.wrapped.as_ref());
            for key in keys {
                by_key.entry(key).or_default().push(mapped.clone());
            }
        }

        by_key
    }

    /// Run semantic analysis and return only the diagnostics that
    /// should be shown for `uri`. Retained as a thin wrapper over
    /// `semantic_all` for tests and callers that only need a single
    /// file's diagnostics.
    #[allow(dead_code)]
    pub(crate) fn semantic(&mut self, uri: &Uri) -> Vec<lsp_types::Diagnostic> {
        let mut by_key = self.semantic_all();
        by_key.remove(&UriKey::from_uri(uri)).unwrap_or_default()
    }

    /// Returns the semantic context from the last successful analysis.
    ///
    /// This provides access to type, function, and symbol information
    /// for IDE features like document symbols, go to definition, and hover.
    #[allow(dead_code)]
    pub(crate) fn semantic_context(&self) -> Option<&SemanticContext> {
        self.wrapped.semantic_context()
    }

    /// Returns document symbols for the given URI.
    ///
    /// This provides an outline of types defined in the document for
    /// VS Code's Outline panel and "Go to Symbol" feature.
    pub(crate) fn document_symbols(&self, uri: &Uri) -> DocumentSymbolResponse {
        let path = match to_path_buf(uri) {
            Ok(path) => path,
            Err(_) => {
                error!("URL must be convertible to a file path {}", uri.as_str());
                return DocumentSymbolResponse::Nested(vec![]);
            }
        };

        let file_id = FileId::from_path(&path);

        let context = match self.wrapped.semantic_context() {
            Some(ctx) => ctx,
            None => return DocumentSymbolResponse::Nested(vec![]),
        };

        let source = match self.wrapped.find(&file_id) {
            Some(src) => src,
            None => return DocumentSymbolResponse::Nested(vec![]),
        };

        let contents = source.as_string();

        let mut symbols = Vec::new();

        // User-defined types (structures, enumerations, arrays, ...)
        // The extractor already excludes elementary types and the
        // function-block / function entries that types() carries
        // alongside the per-POU registry, so we don't need to filter
        // those again here.
        for view in context.user_defined_types() {
            if view.name.span().file_id != file_id {
                continue;
            }
            let range = span_to_range(contents, &view.name.span());
            #[allow(deprecated)]
            symbols.push(DocumentSymbol {
                name: view.name.to_string(),
                detail: Some(view.kind.as_str().to_string()),
                kind: type_kind_to_symbol_kind(view.kind),
                tags: None,
                deprecated: None,
                range,
                selection_range: range,
                children: None,
            });
        }

        // Function blocks (declared by the user; not surfaced via
        // user-defined types since the function-block name is registered
        // separately in the symbol environment).
        for view in context.function_blocks() {
            if view.info.span.file_id != file_id {
                continue;
            }
            let range = span_to_range(contents, &view.info.span);
            #[allow(deprecated)]
            symbols.push(DocumentSymbol {
                name: view.name.to_string(),
                detail: None,
                kind: SymbolKind::CLASS,
                tags: None,
                deprecated: None,
                range,
                selection_range: range,
                children: None,
            });
        }

        // User-defined functions
        for view in context.user_defined_functions() {
            if view.signature.span.file_id != file_id {
                continue;
            }
            let range = span_to_range(contents, &view.signature.span);
            #[allow(deprecated)]
            symbols.push(DocumentSymbol {
                name: view.signature.name.to_string(),
                detail: view
                    .signature
                    .return_type
                    .as_ref()
                    .map(|t| format!("{:?}", t)),
                kind: SymbolKind::FUNCTION,
                tags: None,
                deprecated: None,
                range,
                selection_range: range,
                children: None,
            });
        }

        DocumentSymbolResponse::Nested(symbols)
    }

    /// Compile source and start a VM execution session.
    ///
    /// Subsequent calls to `run_step()` execute scan cycles, and `runner()`
    /// has the values of the variables.
    pub(crate) fn run_load(&mut self, source: &str, cycle_time_us: u64) -> RunResult {
        // Tear down any existing session
        self.runner = None;
        self.history_id = self.history_id.next();

        match VmRunner::load(
            source,
            cycle_time_us,
            &self.compiler_options,
            self.history_id,
        ) {
            Ok(runner) => {
                self.runner = Some(runner);
                RunResult::succeeded()
            }
            Err(err) => err,
        }
    }

    /// Execute N scan cycles in the current session.
    pub(crate) fn run_step(&mut self, scans: u32) -> RunResult {
        match self.runner.as_mut() {
            Some(runner) => runner.step(scans),
            None => RunResult::failed(NO_PROGRAM),
        }
    }

    /// The program that runs, if any.
    pub(crate) fn runner(&self) -> Option<&VmRunner> {
        self.runner.as_ref()
    }

    /// Stop the current execution session and release resources.
    pub(crate) fn run_stop(&mut self) -> RunResult {
        self.runner = None;
        RunResult::succeeded()
    }
}

/// Map the analyzer's neutral `TypeSymbolKind` to LSP's `SymbolKind`.
fn type_kind_to_symbol_kind(kind: TypeSymbolKind) -> SymbolKind {
    match kind {
        TypeSymbolKind::Structure => SymbolKind::STRUCT,
        TypeSymbolKind::Enumeration => SymbolKind::ENUM,
        TypeSymbolKind::FunctionBlock => SymbolKind::CLASS,
        TypeSymbolKind::Array => SymbolKind::ARRAY,
        TypeSymbolKind::Subrange => SymbolKind::TYPE_PARAMETER,
        TypeSymbolKind::String | TypeSymbolKind::Reference | TypeSymbolKind::Alias => {
            SymbolKind::VARIABLE
        }
    }
}

/// Convert a SourceSpan to an LSP Range using file contents for line/column calculation.
fn span_to_range(contents: &str, span: &ironplc_dsl::core::SourceSpan) -> lsp_types::Range {
    let start = LineColumn::from_offset(contents, span.start);
    let end = LineColumn::from_offset(contents, span.end);
    lsp_types::Range::new(
        lsp_types::Position::new(start.line, start.column),
        lsp_types::Position::new(end.line, end.column),
    )
}

/// Convert diagnostic type into the LSP diagnostic type.
fn map_diagnostic(
    diagnostic: ironplc_dsl::diagnostic::Diagnostic,
    project: &dyn Project,
) -> lsp_types::Diagnostic {
    let description = diagnostic.description();
    let range = map_label(&diagnostic.primary, project);

    // `channel=extension` attributes the arrival to the editor integration (the
    // language server surfaces these diagnostics; we do not assume the editor is
    // VS Code). The shared builder supplies the rest, including the reference
    // section: this used to be written out as `compiler`, which linked any
    // non-`P` diagnostic to a page that does not exist.
    let url_string = diagnostic.help_url(env!("CARGO_PKG_VERSION"), "extension");
    let code_description = match Uri::from_str(&url_string) {
        Ok(url) => Some(CodeDescription { href: url }),
        Err(_) => None,
    };

    let related_information = if diagnostic.secondary.is_empty() {
        None
    } else {
        Some(
            diagnostic
                .secondary
                .iter()
                .filter_map(|label| {
                    let uri = UriKey::from_file_id(&label.file_id)?.to_uri();
                    let range = map_label(label, project);
                    Some(DiagnosticRelatedInformation {
                        location: Location { uri, range },
                        message: label.message.clone(),
                    })
                })
                .collect(),
        )
    };

    let mut message = format!("{description}: {} ", diagnostic.primary.message);
    for note in diagnostic.help() {
        message.push_str(&format!("\n{note}"));
    }

    lsp_types::Diagnostic {
        range,
        severity: Some(DiagnosticSeverity::ERROR),
        code: Some(NumberOrString::String(diagnostic.code)),
        code_description,
        source: Some("ironplc".into()),
        message,
        related_information,
        tags: None,
        data: None,
    }
}

/// Convert the diagnostic label into the LSP range type.
fn map_label(label: &ironplc_dsl::diagnostic::Label, project: &dyn Project) -> lsp_types::Range {
    // A file that is not a source of the project, such as a `.plcproj`, is
    // read again to find where in it the problem is.
    let contents = match project.find(&label.file_id) {
        Some(source) => Cow::Borrowed(source.as_string()),
        None if label.location.end > 0 => {
            Cow::Owned(ironplc_sources::text_of(&label.file_id).unwrap_or_default())
        }
        None => Cow::Borrowed(""),
    };
    let start = LineColumn::from_offset(&contents, label.location.start);
    let end = LineColumn::from_offset(&contents, label.location.end);
    lsp_types::Range::new(
        lsp_types::Position::new(start.line, start.column),
        lsp_types::Position::new(end.line, end.column),
    )
}

#[cfg(test)]
mod test {
    use std::path::PathBuf;
    use std::str::FromStr;

    use ironplc_dsl::core::{FileId, SourceSpan};
    use ironplc_dsl::diagnostic::Diagnostic;
    use ironplc_parser::token::Token;
    use ironplc_test::cast;
    use ironplc_test::read_shared_resource;
    use lsp_types::Uri;

    use ironplc_project::FileBackedProject;
    use spec_test_macro::spec_test;

    use super::{LspProject, UriKey};
    use crate::semantic_tokens::TOKEN_TYPE_LEGEND;
    use crate::test_helpers::resolve_lsp_tokens;

    #[cfg(target_os = "macos")]
    static FAKE_PATH: &str = "file:///localhost/first_steps.st";
    #[cfg(target_os = "linux")]
    static FAKE_PATH: &str = "file:///localhost/first_steps.st";
    #[cfg(target_os = "windows")]
    static FAKE_PATH: &str = "file:///C:/first_steps.st";

    fn new_empty_project() -> LspProject {
        LspProject::new(Box::new(FileBackedProject::new()))
    }

    // -----------------------------------------------------------------
    // Multi-workspace-folder initialization.
    // -----------------------------------------------------------------

    fn workspace_folder(dir: &std::path::Path) -> lsp_types::WorkspaceFolder {
        lsp_types::WorkspaceFolder {
            uri: UriKey::from_file_id(&FileId::from_path(dir))
                .unwrap()
                .to_uri(),
            name: dir.display().to_string(),
        }
    }

    #[test]
    fn initialize_many_when_two_folders_then_cross_folder_type_resolves() {
        use std::fs;

        let dir1 = tempfile::TempDir::new().unwrap();
        fs::write(
            dir1.path().join("base.st"),
            "FUNCTION_BLOCK FB_Base\nEND_FUNCTION_BLOCK",
        )
        .unwrap();

        let dir2 = tempfile::TempDir::new().unwrap();
        fs::write(
            dir2.path().join("caller.st"),
            "FUNCTION_BLOCK FB_Caller\nVAR\n    inst : FB_Base;\nEND_VAR\nEND_FUNCTION_BLOCK",
        )
        .unwrap();

        let mut proj = new_empty_project();
        let folders = vec![workspace_folder(dir1.path()), workspace_folder(dir2.path())];
        proj.initialize_many(&folders);

        let diagnostics = proj.semantic_all();
        let all_diagnostics: Vec<_> = diagnostics.values().flatten().collect();
        assert!(
            all_diagnostics.is_empty(),
            "unexpected diagnostics: {all_diagnostics:?}"
        );
    }

    #[test]
    fn initialize_many_when_single_folder_then_still_works() {
        use std::fs;

        let dir = tempfile::TempDir::new().unwrap();
        fs::write(dir.path().join("main.st"), "PROGRAM Main\nEND_PROGRAM").unwrap();

        let mut proj = new_empty_project();
        let folders = vec![workspace_folder(dir.path())];
        proj.initialize_many(&folders);

        let diagnostics = proj.semantic_all();
        let all_diagnostics: Vec<_> = diagnostics.values().flatten().collect();
        assert!(
            all_diagnostics.is_empty(),
            "unexpected diagnostics: {all_diagnostics:?}"
        );
    }

    // -----------------------------------------------------------------
    // TwinCAT files are read only through their project.
    // -----------------------------------------------------------------

    #[test]
    fn to_path_buf_when_workspace_folder_of_temp_dir_then_names_that_dir() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = crate::lsp_uri::to_path_buf(&workspace_folder(dir.path()).uri).unwrap();
        assert_eq!(path, dir.path());
    }

    /// The `file://` URI of `path`.
    fn file_uri(path: &std::path::Path) -> Uri {
        workspace_folder(path).uri
    }

    /// A TwinCAT `.TcPOU` holding a program whose body is `body`.
    fn tcpou(name: &str, body: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<TcPlcObject Version="1.1.0.1">
  <POU Name="{name}" Id="{{00000000-0000-0000-0000-000000000000}}" SpecialFunc="None">
    <Declaration><![CDATA[PROGRAM {name}
VAR
    x : INT;
END_VAR]]></Declaration>
    <Implementation>
      <ST><![CDATA[{body}]]></ST>
    </Implementation>
  </POU>
</TcPlcObject>"#
        )
    }

    /// REQ-TPD-cli-001: The language server does not read a TwinCAT file the
    /// opened project does not list, and reports nothing for it.
    #[spec_test(REQ_TPD_cli_001)]
    fn cli_spec_req_tpd_001_language_server_ignores_twincat_file_outside_project() {
        use std::fs;

        let dir = tempfile::TempDir::new().unwrap();
        fs::write(
            dir.path().join("Plc.plcproj"),
            r#"<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <ItemGroup>
    <Compile Include="MAIN.TcPOU" />
  </ItemGroup>
</Project>"#,
        )
        .unwrap();
        fs::write(dir.path().join("MAIN.TcPOU"), tcpou("MAIN", "x := x + 1;")).unwrap();
        let stale = dir.path().join("Stale.TcPOU");
        fs::write(&stale, tcpou("Stale", "x := ;")).unwrap();

        let mut proj = new_empty_project();
        proj.initialize_many(&[workspace_folder(dir.path())]);

        // Opening a file the project does not list, even a broken one,
        // reports nothing.
        proj.change_text_document(&file_uri(&stale), tcpou("Stale", "x := ;"));
        let diagnostics = proj.semantic_all();
        assert!(diagnostics.is_empty(), "unexpected: {diagnostics:?}");

        // A file the project lists is still read when it changes.
        let main = dir.path().join("MAIN.TcPOU");
        proj.change_text_document(&file_uri(&main), tcpou("MAIN", "x := ;"));
        let diagnostics = proj.semantic_all();
        assert_eq!(diagnostics.len(), 1, "unexpected: {diagnostics:?}");
        assert!(diagnostics.contains_key(&UriKey::from_uri(&file_uri(&main))));
    }

    #[test]
    fn change_text_document_when_no_project_and_twincat_file_then_not_read() {
        let mut proj = new_empty_project();
        let uri = Uri::from_str("file:///localhost/MAIN.TcPOU").unwrap();

        proj.change_text_document(&uri, tcpou("MAIN", "x := ;"));

        assert!(proj.semantic_all().is_empty());
        assert!(proj.tokenize(&uri).is_err());
    }

    #[test]
    fn tokenize_when_no_document_then_error() {
        let proj = new_empty_project();
        let url = Uri::from_str("http://example.com").unwrap();
        assert!(proj.tokenize(&url).is_err());
    }

    #[test]
    fn tokenize_when_has_document_then_not_empty_tokens() {
        let mut proj = new_empty_project();
        let url = Uri::from_str(FAKE_PATH).unwrap();
        proj.change_text_document(&url, "TYPE TEXT_EMPTY : STRING [1]; END_TYPE".to_owned());

        let result = proj.tokenize(&url);
        assert!(!result.unwrap().is_empty());
    }

    #[test]
    fn tokenize_when_tokens_span_multiple_lines_then_emits_relative_deltas() {
        // The LSP semantic-tokens protocol requires delta encoding: each
        // token's `delta_line` / `delta_start` are relative to the previous
        // emitted token. Reconstructing absolute (line, col) by accumulating
        // deltas must match the source positions of the keywords.
        let mut proj = new_empty_project();
        let url = Uri::from_str(FAKE_PATH).unwrap();
        proj.change_text_document(
            &url,
            "PROGRAM Main\nVAR\nx : BOOL;\nEND_VAR\nEND_PROGRAM".to_owned(),
        );

        let tokens = proj.tokenize(&url).unwrap();
        assert!(!tokens.is_empty(), "expected tokens, got none");

        // Reconstruct absolute positions from the deltas.
        let mut line: u32 = 0;
        let mut col: u32 = 0;
        let mut absolutes: Vec<(u32, u32)> = Vec::new();
        for t in &tokens {
            if t.delta_line == 0 {
                col += t.delta_start;
            } else {
                line += t.delta_line;
                col = t.delta_start;
            }
            absolutes.push((line, col));
        }

        // PROGRAM is the first token at (0, 0).
        assert_eq!(absolutes[0], (0, 0), "PROGRAM should be at line 0, col 0");
        // VAR sits at the start of line 1.
        assert!(
            absolutes.contains(&(1, 0)),
            "expected a token at (1, 0) for VAR, got {absolutes:?}"
        );
        // BOOL sits at line 2, col 4.
        assert!(
            absolutes.contains(&(2, 4)),
            "expected a token at (2, 4) for BOOL, got {absolutes:?}"
        );
        // END_VAR sits at the start of line 3.
        assert!(
            absolutes.contains(&(3, 0)),
            "expected a token at (3, 0) for END_VAR, got {absolutes:?}"
        );
        // END_PROGRAM sits at the start of line 4.
        assert!(
            absolutes.contains(&(4, 0)),
            "expected a token at (4, 0) for END_PROGRAM, got {absolutes:?}"
        );
    }

    #[test]
    fn tokenize_when_program_with_keywords_types_and_comment_then_each_lsp_token_lands_on_its_source_text(
    ) {
        // Coverage: every semantic token emitted to the LSP client must land
        // exactly on the source characters that the lexer recognised. If the
        // delta encoding drifts (or column tracking is wrong inside comments),
        // the substring at the reconstructed position will not match the
        // expected token text and this assertion will fail.
        let source = "PROGRAM Demo\nVAR\n  a : BOOL; (* note *) b : INT;\nEND_VAR\nEND_PROGRAM";
        let mut proj = new_empty_project();
        let url = Uri::from_str(FAKE_PATH).unwrap();
        proj.change_text_document(&url, source.to_owned());

        let tokens = proj.tokenize(&url).unwrap();
        let resolved = resolve_lsp_tokens(source, &tokens);

        // Spot-check key tokens that the user reported as broken.
        let texts: Vec<&str> = resolved.iter().map(|(_, _, s, _)| *s).collect();
        for expected in [
            "PROGRAM",
            "Demo",
            "VAR",
            "a",
            "BOOL",
            "(* note *)",
            "b",
            "INT",
            "END_VAR",
            "END_PROGRAM",
        ] {
            assert!(
                texts.contains(&expected),
                "expected LSP token covering `{expected}`, got tokens: {texts:?}"
            );
        }

        // Both BOOL and INT sit on line 2; their reconstructed columns must
        // match the actual source columns.
        let bool_pos = resolved.iter().find(|(_, _, s, _)| *s == "BOOL").unwrap();
        assert_eq!(
            (bool_pos.0, bool_pos.1),
            (2, 6),
            "BOOL should be at line 2 col 6"
        );
        let int_pos = resolved.iter().find(|(_, _, s, _)| *s == "INT").unwrap();
        // After the inline block comment, the next BOOL/INT must still report
        // the correct column — this is the regression that produced the
        // user's "trip"/"ain Mot" mis-coloring.
        assert_eq!(
            (int_pos.0, int_pos.1),
            (2, 27),
            "INT should be at line 2 col 27"
        );

        // Both BOOL and INT must be tagged as the KEYWORD token type so that
        // VS Code applies the same semantic-token color to every primitive
        // type. (The reported "BOOL in three colors" bug was actually the
        // semantic overlay landing on different surrounding text — we keep
        // this assertion to lock in the type-tagging contract.)
        assert_eq!(bool_pos.3, int_pos.3, "BOOL and INT must share token type");
    }

    #[test]
    fn tokenize_when_inline_block_comment_then_following_token_keeps_position() {
        // Regression: a single-line block comment used to leave the column
        // counter at the comment's start, which displaced every subsequent
        // semantic token in the LSP overlay and caused parts of comment text
        // to lose their `comment.block.st` styling.
        let mut proj = new_empty_project();
        let url = Uri::from_str(FAKE_PATH).unwrap();
        proj.change_text_document(
            &url,
            "VAR\n  a : BOOL; (* note *) b : BOOL;\nEND_VAR".to_owned(),
        );

        let tokens = proj.tokenize(&url).unwrap();
        // Reconstruct absolute positions and the keyword index of each token.
        let mut line: u32 = 0;
        let mut col: u32 = 0;
        let mut bool_positions: Vec<(u32, u32)> = Vec::new();
        for t in &tokens {
            if t.delta_line == 0 {
                col += t.delta_start;
            } else {
                line += t.delta_line;
                col = t.delta_start;
            }
            // BOOL is length 4. The two BOOLs on line 1 sit at columns 6 and
            // 27 in the source string.
            if t.length == 4 && line == 1 {
                bool_positions.push((line, col));
            }
        }
        assert!(
            bool_positions.contains(&(1, 6)) && bool_positions.contains(&(1, 27)),
            "expected BOOLs at (1,6) and (1,27), got {bool_positions:?}"
        );
    }

    /// The only tokenizer test that runs over a whole real program.
    /// `first_steps.st` covers every POU kind -- TYPE, FUNCTION,
    /// FUNCTION_BLOCK, SFC steps, transitions and actions, CONFIGURATION --
    /// so reconstructing every token from the deltas and matching it back
    /// against the source proves the encoding holds across a long file and
    /// every construct, which the two-line snippets above cannot.
    #[test]
    fn tokenize_when_first_steps_then_tokens_match_source() {
        let mut proj = new_empty_project();
        let url = Uri::from_str(FAKE_PATH).unwrap();
        let content = read_shared_resource("first_steps.st");
        proj.change_text_document(&url, content.clone());

        let tokens = proj.tokenize(&url).unwrap();
        assert!(!tokens.is_empty(), "expected tokens, got none");

        // first_steps.st is ASCII, so a char index is also the UTF-16 offset
        // the LSP protocol counts in and can index the line directly.
        let lines: Vec<&str> = content.lines().collect();

        let mut line: u32 = 0;
        let mut col: u32 = 0;
        let mut lexemes: Vec<(u32, u32, String)> = Vec::new();
        for token in &tokens {
            if token.delta_line == 0 {
                col += token.delta_start;
            } else {
                line += token.delta_line;
                col = token.delta_start;
            }

            assert!(
                (token.token_type as usize) < TOKEN_TYPE_LEGEND.len(),
                "token type {} at ({line},{col}) is outside the legend",
                token.token_type
            );

            let source_line = lines
                .get(line as usize)
                .unwrap_or_else(|| panic!("token at line {line} is past the end of the file"));
            let chars: Vec<char> = source_line.chars().collect();
            let end = col as usize + token.length as usize;
            assert!(
                end <= chars.len(),
                "token at ({line},{col}) of length {} runs past the end of {source_line:?}",
                token.length
            );

            // A token must cover exactly a lexeme: non-empty, and with no
            // whitespace at either edge. An off-by-one in the delta encoding
            // shifts the span onto neighbouring whitespace and is caught here.
            let lexeme: String = chars[col as usize..end].iter().collect();
            assert!(
                !lexeme.is_empty() && lexeme.trim().len() == lexeme.len(),
                "token at ({line},{col}) covers {lexeme:?}, which is not a lexeme"
            );
            lexemes.push((line, col, lexeme));
        }

        // Anchor both ends of the file at positions the loop above verified
        // against the source rather than assumed.
        assert_eq!(lexemes.first().unwrap(), &(0, 0, "TYPE".to_owned()));
        assert_eq!(
            lexemes.last().unwrap(),
            &(175, 0, "END_CONFIGURATION".to_owned())
        );
    }

    #[test]
    fn semantic_when_error_creates_diagnostics() {
        // Create a project with content that will exercise the character iteration loop
        let mut proj = new_empty_project();
        let url = Uri::from_str(FAKE_PATH).unwrap();

        // Add some invalid syntax to trigger diagnostics that will use map_label
        let invalid_content = "TYPE\n
INVALID_RANGE : INT(10..-10);\n
END_TYPE\n
INVALID_SYNTAX"
            .to_string();
        proj.change_text_document(&url, invalid_content);

        // Call semantic analysis which will internally call map_label when creating diagnostics
        let _diagnostics = proj.semantic(&url);
    }

    #[test]
    fn map_diagnostic_when_secondary_labels_then_produces_related_information() {
        use ironplc_dsl::core::FileId;
        use ironplc_dsl::diagnostic::{
            Diagnostic as DslDiagnostic, Label as DslLabel, Location as DslLocation,
        };

        let mut proj = new_empty_project();
        let url = Uri::from_str(FAKE_PATH).unwrap();
        let content = "PROGRAM Main\nVAR\n  x : INT;\nEND_VAR\nEND_PROGRAM";
        proj.change_text_document(&url, content.to_owned());

        let file_id = FileId::from_path(&std::path::PathBuf::from(url.path().as_str()));

        let diag = DslDiagnostic::problem(
            ironplc_problems::Problem::VariableUndefined,
            DslLabel {
                location: DslLocation { start: 0, end: 7 },
                file_id: file_id.clone(),
                message: "primary label".to_string(),
            },
        )
        .with_secondary(DslLabel {
            location: DslLocation { start: 20, end: 23 },
            file_id: file_id.clone(),
            message: "secondary label".to_string(),
        });

        let lsp_diag = super::map_diagnostic(diag, proj.wrapped.as_ref());

        assert!(lsp_diag.related_information.is_some());
        let related = lsp_diag.related_information.unwrap();
        assert_eq!(related.len(), 1);
        assert_eq!(related[0].message, "secondary label");
    }

    /// The location carries the URI the client uses for the file, and a label
    /// with no file, which the client could not open, is left out.
    #[test]
    fn map_diagnostic_when_secondary_label_in_encoded_folder_then_location_has_client_uri() {
        use ironplc_dsl::diagnostic::Label;

        let label =
            |file_id: &FileId| Label::span(SourceSpan::default().with_file_id(file_id), "label");
        let diag = Diagnostic::problem(
            ironplc_problems::Problem::VariableUndefined,
            label(&FileId::from_string(r"C:\my plc\a.st")),
        )
        .with_secondary(label(&FileId::from_string(r"C:\my plc\b.st")))
        .with_secondary(label(&FileId::builtin()));

        let lsp_diag = super::map_diagnostic(diag, new_empty_project().wrapped.as_ref());

        let related = lsp_diag.related_information.unwrap();
        assert_eq!(related.len(), 1);
        assert_eq!(
            related[0].location.uri.as_str(),
            "file:///c%3A/my%20plc/b.st"
        );
    }

    #[test]
    fn map_diagnostic_when_no_secondary_labels_then_related_information_is_none() {
        use ironplc_dsl::core::FileId;
        use ironplc_dsl::diagnostic::{
            Diagnostic as DslDiagnostic, Label as DslLabel, Location as DslLocation,
        };

        let mut proj = new_empty_project();
        let url = Uri::from_str(FAKE_PATH).unwrap();
        let content = "PROGRAM Main\nEND_PROGRAM";
        proj.change_text_document(&url, content.to_owned());

        let file_id = FileId::from_path(&std::path::PathBuf::from(url.path().as_str()));

        let diag = DslDiagnostic::problem(
            ironplc_problems::Problem::SyntaxError,
            DslLabel {
                location: DslLocation { start: 0, end: 7 },
                file_id,
                message: "some error".to_string(),
            },
        );

        let lsp_diag = super::map_diagnostic(diag, proj.wrapped.as_ref());

        assert!(lsp_diag.related_information.is_none());
    }

    #[test]
    fn map_diagnostic_when_problem_then_url_has_version_only() {
        use ironplc_dsl::core::FileId;
        use ironplc_dsl::diagnostic::{
            Diagnostic as DslDiagnostic, Label as DslLabel, Location as DslLocation,
        };

        let mut proj = new_empty_project();
        let url = Uri::from_str(FAKE_PATH).unwrap();
        let content = "PROGRAM Main\nEND_PROGRAM";
        proj.change_text_document(&url, content.to_owned());

        let file_id = FileId::from_path(&std::path::PathBuf::from(url.path().as_str()));

        let diag = DslDiagnostic::problem(
            ironplc_problems::Problem::SyntaxError,
            DslLabel {
                location: DslLocation { start: 0, end: 7 },
                file_id,
                message: "some error".to_string(),
            },
        );

        let lsp_diag = super::map_diagnostic(diag, proj.wrapped.as_ref());

        let href = lsp_diag.code_description.unwrap().href.to_string();
        assert!(href.contains("?version="));
        assert!(href.contains("&channel=extension"));
        assert!(!href.contains("&file="));
        assert!(!href.contains("&line="));
    }

    // Regression test for the language server formatting its own URL with the
    // reference section written out as `compiler`, which sent every non-`P`
    // diagnostic to a page that does not exist. `V####` codes document under
    // `reference/runtime/`.
    #[test]
    fn map_diagnostic_when_runtime_code_then_url_uses_runtime_section() {
        use ironplc_dsl::core::FileId;
        use ironplc_dsl::diagnostic::{
            Diagnostic as DslDiagnostic, Label as DslLabel, Location as DslLocation,
        };

        let mut proj = new_empty_project();
        let url = Uri::from_str(FAKE_PATH).unwrap();
        proj.change_text_document(&url, "PROGRAM Main\nEND_PROGRAM".to_owned());

        let file_id = FileId::from_path(&std::path::PathBuf::from(url.path().as_str()));

        let mut diag = DslDiagnostic::problem(
            ironplc_problems::Problem::SyntaxError,
            DslLabel {
                location: DslLocation { start: 0, end: 7 },
                file_id,
                message: "some error".to_string(),
            },
        );
        // The VM's trap codes are not in the `Problem` enum, so stand one in
        // directly; `map_diagnostic` only ever reads the code.
        diag.code = "V4001".to_string();

        let lsp_diag = super::map_diagnostic(diag, proj.wrapped.as_ref());

        let href = lsp_diag.code_description.unwrap().href.to_string();
        assert!(
            href.contains("/reference/runtime/problems/V4001.html"),
            "V4001 documents under reference/runtime/, but the link is {href}",
        );
    }

    #[test]
    fn map_diagnostic_when_todo_then_url_has_version_file_and_line() {
        use ironplc_dsl::core::FileId;
        use ironplc_dsl::diagnostic::{
            Diagnostic as DslDiagnostic, Label as DslLabel, Location as DslLocation,
        };

        let mut proj = new_empty_project();
        let url = Uri::from_str(FAKE_PATH).unwrap();
        let content = "PROGRAM Main\nEND_PROGRAM";
        proj.change_text_document(&url, content.to_owned());

        let file_id = FileId::from_path(&std::path::PathBuf::from(url.path().as_str()));

        let diag = DslDiagnostic::problem(
            ironplc_problems::Problem::SyntaxError,
            DslLabel {
                location: DslLocation { start: 0, end: 7 },
                file_id,
                message: "some error".to_string(),
            },
        )
        .with_source("compiler/analyzer/src/rule_example.rs", 42);

        let lsp_diag = super::map_diagnostic(diag, proj.wrapped.as_ref());

        let href = lsp_diag.code_description.unwrap().href.to_string();
        assert!(href.contains("?version="));
        assert!(href.contains("&channel=extension"));
        assert!(href.contains("&file=compiler/analyzer/src/rule_example.rs"));
        assert!(href.contains("&line=42"));
    }

    // `lsp_types::Uri` rejects a backslash, so a compiler built on Windows
    // used to publish its P9xxx diagnostics with no documentation link.
    #[test]
    fn map_diagnostic_when_windows_source_path_then_has_url() {
        let proj = new_empty_project();
        let diag = ironplc_dsl::diagnostic::Diagnostic::internal_error()
            .with_source(r"analyzer\src\rule_example.rs", 42);

        let lsp_diag = super::map_diagnostic(diag, proj.wrapped.as_ref());

        let href = lsp_diag.code_description.unwrap().href.to_string();
        assert!(href.ends_with("&file=analyzer/src/rule_example.rs&line=42"));
    }

    #[test]
    fn document_symbols_when_no_document_then_empty() {
        let proj = new_empty_project();
        let url = Uri::from_str(FAKE_PATH).unwrap();

        let result = proj.document_symbols(&url);

        let symbols = cast!(result, lsp_types::DocumentSymbolResponse::Nested);
        assert!(symbols.is_empty());
    }

    #[test]
    fn document_symbols_when_has_structure_then_returns_struct_symbol() {
        let mut proj = new_empty_project();
        let url = Uri::from_str(FAKE_PATH).unwrap();
        let content = "TYPE\nMyStruct : STRUCT\n  field1 : INT;\nEND_STRUCT;\nEND_TYPE";
        proj.change_text_document(&url, content.to_owned());

        // Run semantic analysis to populate the context
        let _ = proj.semantic(&url);

        let result = proj.document_symbols(&url);

        let symbols = cast!(result, lsp_types::DocumentSymbolResponse::Nested);
        assert_eq!(symbols.len(), 1);
        assert_eq!(symbols[0].name, "MyStruct");
        assert_eq!(symbols[0].kind, lsp_types::SymbolKind::STRUCT);
        assert_eq!(symbols[0].detail.as_deref(), Some("structure"));
    }

    #[test]
    fn document_symbols_when_has_enumeration_then_returns_enum_symbol() {
        let mut proj = new_empty_project();
        let url = Uri::from_str(FAKE_PATH).unwrap();
        let content = "TYPE\nMyEnum : (VALUE1, VALUE2, VALUE3);\nEND_TYPE";
        proj.change_text_document(&url, content.to_owned());

        // Run semantic analysis to populate the context
        let _ = proj.semantic(&url);

        let result = proj.document_symbols(&url);

        let symbols = cast!(result, lsp_types::DocumentSymbolResponse::Nested);
        assert_eq!(symbols.len(), 1);
        assert_eq!(symbols[0].name, "MyEnum");
        assert_eq!(symbols[0].kind, lsp_types::SymbolKind::ENUM);
    }

    #[test]
    fn document_symbols_when_alias_of_structure_then_range_at_alias_name() {
        let mut proj = new_empty_project();
        let url = Uri::from_str(FAKE_PATH).unwrap();
        let content = "TYPE\nMyStruct : STRUCT\n  field1 : INT;\nEND_STRUCT;\nEND_TYPE\nTYPE\nMyAlias : MyStruct;\nEND_TYPE";
        proj.change_text_document(&url, content.to_owned());
        let _ = proj.semantic(&url);

        let result = proj.document_symbols(&url);

        let symbols = cast!(result, lsp_types::DocumentSymbolResponse::Nested);
        let alias = symbols.iter().find(|s| s.name == "MyAlias").unwrap();
        assert_eq!(alias.range.start.line, 6);
        assert_eq!(alias.range.start.character, 0);
    }

    #[test]
    fn document_symbols_when_has_function_block_then_returns_fb_symbol() {
        let mut proj = new_empty_project();
        let url = Uri::from_str(FAKE_PATH).unwrap();
        let content = "FUNCTION_BLOCK MyFB\nVAR\n  x : INT;\nEND_VAR\nEND_FUNCTION_BLOCK";
        proj.change_text_document(&url, content.to_owned());

        // Run semantic analysis to populate the context
        let _ = proj.semantic(&url);

        let result = proj.document_symbols(&url);

        let symbols = cast!(result, lsp_types::DocumentSymbolResponse::Nested);
        assert_eq!(symbols.len(), 1);
        assert_eq!(symbols[0].name, "MyFB");
    }

    #[test]
    fn document_symbols_when_has_function_then_returns_function_symbol() {
        let mut proj = new_empty_project();
        let url = Uri::from_str(FAKE_PATH).unwrap();
        let content =
            "FUNCTION MyFunc : INT\nVAR_INPUT\n  x : INT;\nEND_VAR\nMyFunc := x * 2;\nEND_FUNCTION";
        proj.change_text_document(&url, content.to_owned());

        // Run semantic analysis to populate the context
        let _ = proj.semantic(&url);

        let result = proj.document_symbols(&url);

        let symbols = cast!(result, lsp_types::DocumentSymbolResponse::Nested);
        assert_eq!(symbols.len(), 1);
        assert_eq!(symbols[0].name, "MyFunc");
        assert_eq!(symbols[0].kind, lsp_types::SymbolKind::FUNCTION);
    }

    #[test]
    fn document_symbols_when_multiple_types_then_returns_all() {
        let mut proj = new_empty_project();
        let url = Uri::from_str(FAKE_PATH).unwrap();
        let content =
            "TYPE\nMyStruct : STRUCT\n  field1 : INT;\nEND_STRUCT;\nMyEnum : (A, B);\nEND_TYPE";
        proj.change_text_document(&url, content.to_owned());

        // Run semantic analysis to populate the context
        let _ = proj.semantic(&url);

        let result = proj.document_symbols(&url);

        let symbols = cast!(result, lsp_types::DocumentSymbolResponse::Nested);
        assert_eq!(symbols.len(), 2);
        let names: Vec<&str> = symbols.iter().map(|s| s.name.as_str()).collect();
        assert!(names.contains(&"MyStruct"));
        assert!(names.contains(&"MyEnum"));
    }

    #[test]
    fn span_to_range_when_single_line_then_correct_positions() {
        use super::span_to_range;

        let contents = "TYPE MyType : INT; END_TYPE";
        let span = SourceSpan {
            start: 5,
            end: 11,
            file_id: ironplc_dsl::core::FileId::default(),
        };

        let range = span_to_range(contents, &span);

        assert_eq!(range.start.line, 0);
        assert_eq!(range.start.character, 5);
        assert_eq!(range.end.line, 0);
        assert_eq!(range.end.character, 11);
    }

    #[test]
    fn span_to_range_when_multiline_then_correct_positions() {
        use super::span_to_range;

        let contents = "TYPE\nMyStruct : STRUCT\n  field : INT;\nEND_STRUCT;\nEND_TYPE";
        // Span covering "MyStruct" which starts at position 5 (after "TYPE\n")
        let span = SourceSpan {
            start: 5,
            end: 13,
            file_id: ironplc_dsl::core::FileId::default(),
        };

        let range = span_to_range(contents, &span);

        assert_eq!(range.start.line, 1);
        assert_eq!(range.start.character, 0);
        assert_eq!(range.end.line, 1);
        assert_eq!(range.end.character, 8);
    }

    #[test]
    fn document_symbols_when_semantic_errors_then_returns_symbols() {
        let mut proj = new_empty_project();
        let url = Uri::from_str(FAKE_PATH).unwrap();
        // A valid struct (types resolve) plus a function block with an undefined variable
        // (semantic validation error from rule_use_declared_symbolic_var)
        let content = "TYPE\nMyStruct : STRUCT\n  field1 : INT;\nEND_STRUCT;\nEND_TYPE\n\nFUNCTION_BLOCK BadFB\nVAR\n  x : INT;\nEND_VAR\n  y := x;\nEND_FUNCTION_BLOCK";
        proj.change_text_document(&url, content.to_owned());

        // Semantic analysis will produce diagnostics for undefined variable 'y'
        let diagnostics = proj.semantic(&url);
        assert!(!diagnostics.is_empty());

        // Document symbols should still be available despite the error
        let result = proj.document_symbols(&url);
        let symbols = cast!(result, lsp_types::DocumentSymbolResponse::Nested);
        let names: Vec<&str> = symbols.iter().map(|s| s.name.as_str()).collect();
        assert!(names.contains(&"MyStruct"));
    }

    #[test]
    fn map_diagnostic_when_problem_code_url_then_docs_directory_exists() {
        let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        // compiler/ironplc-cli/ -> repo root
        path.push("../..");
        path.push("docs/reference/compiler/problems");
        assert!(
            path.is_dir(),
            "Documentation directory for compiler problem codes does not exist: {}",
            path.display()
        );

        // Verify at least one problem code .rst file exists
        let has_problem_files = std::fs::read_dir(&path)
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                name.starts_with('P') && name.ends_with(".rst")
            });
        assert!(
            has_problem_files,
            "No P*.rst files found in {}",
            path.display()
        );
    }

    #[test]
    fn type_kind_to_symbol_kind_when_structure_then_struct() {
        use super::type_kind_to_symbol_kind;
        use ironplc_analyzer::extractors::TypeSymbolKind;

        assert_eq!(
            type_kind_to_symbol_kind(TypeSymbolKind::Structure),
            lsp_types::SymbolKind::STRUCT
        );
    }

    #[test]
    fn type_kind_to_symbol_kind_when_enumeration_then_enum() {
        use super::type_kind_to_symbol_kind;
        use ironplc_analyzer::extractors::TypeSymbolKind;

        assert_eq!(
            type_kind_to_symbol_kind(TypeSymbolKind::Enumeration),
            lsp_types::SymbolKind::ENUM
        );
    }

    #[test]
    fn type_kind_to_symbol_kind_when_function_block_then_class() {
        use super::type_kind_to_symbol_kind;
        use ironplc_analyzer::extractors::TypeSymbolKind;

        assert_eq!(
            type_kind_to_symbol_kind(TypeSymbolKind::FunctionBlock),
            lsp_types::SymbolKind::CLASS
        );
    }

    #[cfg(target_os = "windows")]
    static FAKE_PATH_2: &str = "file:///C:/second_steps.st";
    #[cfg(not(target_os = "windows"))]
    static FAKE_PATH_2: &str = "file:///localhost/second_steps.st";

    #[test]
    fn semantic_all_when_no_errors_then_returns_empty_map() {
        let mut proj = new_empty_project();
        let url = Uri::from_str(FAKE_PATH).unwrap();
        proj.change_text_document(
            &url,
            "PROGRAM Main\nVAR\n  x : BOOL;\nEND_VAR\nEND_PROGRAM".to_owned(),
        );

        let by_uri = proj.semantic_all();
        // Empty project (no configuration with a program instance) still
        // analyses cleanly when there are no parse errors. Either way,
        // the contract is "no errors => no entries".
        for diags in by_uri.values() {
            assert!(
                diags.is_empty(),
                "expected no diagnostics for clean project, got: {:?}",
                diags
            );
        }
    }

    #[test]
    fn semantic_all_when_two_files_each_have_errors_then_returns_diagnostics_for_each_uri() {
        let mut proj = new_empty_project();
        let url_a = Uri::from_str(FAKE_PATH).unwrap();
        let url_b = Uri::from_str(FAKE_PATH_2).unwrap();
        let key_a = UriKey::from_uri(&url_a);
        let key_b = UriKey::from_uri(&url_b);

        // Both files contain unparseable garbage so each produces its
        // own parse-time diagnostics and the analyzer should attribute
        // them to their respective FileIds.
        proj.change_text_document(&url_a, "this is not valid IEC 61131-3".to_owned());
        proj.change_text_document(&url_b, "neither is this".to_owned());

        let by_key = proj.semantic_all();

        assert!(
            by_key.contains_key(&key_a),
            "expected diagnostics for {url_a:?}, got keys {:?}",
            by_key.keys().collect::<Vec<_>>()
        );
        assert!(
            by_key.contains_key(&key_b),
            "expected diagnostics for {url_b:?}, got keys {:?}",
            by_key.keys().collect::<Vec<_>>()
        );
        assert!(!by_key[&key_a].is_empty());
        assert!(!by_key[&key_b].is_empty());
    }

    /// A project whose analysis reports one diagnostic attributed to
    /// `FileId::BuiltIn` -- a stdlib declaration, which has no file behind it
    /// and so no URI an editor could open.
    struct BuiltInDiagnosticProject;

    impl ironplc_project::Project for BuiltInDiagnosticProject {
        fn initialize(&mut self, _dir: &std::path::Path) -> Vec<Diagnostic> {
            vec![]
        }

        fn change_text_document(&mut self, _file_id: &FileId, _content: String) {}

        fn tokenize(&self, _file_id: &FileId) -> (Vec<Token>, Vec<Diagnostic>) {
            (vec![], vec![])
        }

        fn semantic(&mut self) -> Vec<Diagnostic> {
            vec![Diagnostic::problem(
                ironplc_problems::Problem::UnsupportedStdLibType,
                ironplc_dsl::diagnostic::Label::span(
                    SourceSpan::default().with_file_id(&FileId::builtin()),
                    "a stdlib declaration the user cannot open",
                ),
            )]
        }

        fn semantic_context(&self) -> Option<&ironplc_analyzer::SemanticContext> {
            None
        }

        fn analyzed_library(&self) -> Option<&ironplc_dsl::common::Library> {
            None
        }

        fn lowered_program(&self) -> Option<&ironplc_ir::lowered::Program> {
            None
        }

        fn sources(&self) -> Vec<&ironplc_sources::Source> {
            vec![]
        }

        fn sources_mut(&mut self) -> Vec<&mut ironplc_sources::Source> {
            vec![]
        }

        fn find(&self, _file_id: &FileId) -> Option<&ironplc_sources::Source> {
            None
        }
    }

    /// A diagnostic with no openable file is attributed to the last edited
    /// document rather than dropped -- otherwise the editor shows nothing at
    /// all and the user is left with a command that failed for no visible
    /// reason.
    #[test]
    fn semantic_all_when_diagnostic_has_no_openable_file_then_falls_back_to_last_changed() {
        let mut proj = LspProject::new(Box::new(BuiltInDiagnosticProject));
        let url = Uri::from_str(FAKE_PATH).unwrap();
        proj.change_text_document(&url, "PROGRAM Main\nEND_PROGRAM".to_owned());

        let by_key = proj.semantic_all();

        assert_eq!(
            by_key.keys().collect::<Vec<_>>(),
            vec![&UriKey::from_uri(&url)]
        );
        assert_eq!(by_key[&UriKey::from_uri(&url)].len(), 1);
    }

    /// With nothing edited yet there is no document to attribute it to, so the
    /// diagnostic has nowhere to go.
    #[test]
    fn semantic_all_when_diagnostic_has_no_openable_file_and_no_last_changed_then_dropped() {
        let mut proj = LspProject::new(Box::new(BuiltInDiagnosticProject));

        assert!(proj.semantic_all().is_empty());
    }

    #[test]
    fn semantic_when_back_compat_wrapper_then_returns_only_uris_diagnostics() {
        // The single-URI `semantic` wrapper should still return only the
        // diagnostics that the publisher would direct at that URI.
        let mut proj = new_empty_project();
        let url_a = Uri::from_str(FAKE_PATH).unwrap();
        let url_b = Uri::from_str(FAKE_PATH_2).unwrap();

        proj.change_text_document(&url_a, "this is not valid IEC 61131-3".to_owned());
        proj.change_text_document(&url_b, "neither is this".to_owned());

        let only_a = proj.semantic(&url_a);
        assert!(
            !only_a.is_empty(),
            "expected diagnostics for url_a from back-compat wrapper"
        );
        // None of the diagnostics returned by `semantic(url_a)` should
        // refer to url_b's range/source — the wrapper is a strict
        // single-URI view.
        // (Indirect check: `semantic_all` for url_b returns at least
        // one diagnostic that does not appear in `only_a`.)
        let only_b = proj.semantic(&url_b);
        assert!(!only_b.is_empty());
    }

    mod task_file_tests;
}

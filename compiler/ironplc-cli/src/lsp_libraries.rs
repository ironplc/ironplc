//! Reads the language server's library options from `initializationOptions`.

use ironplc_parser::options::CompilerOptions;
use ironplc_project::FileBackedProject;
use ironplc_sources::configuration::Configuration;
use ironplc_sources::LibraryName;
use log::{debug, warn};
use lsp_types::InitializeParams;

/// The key in `initializationOptions` naming the library references to
/// ignore (`REQ-CL-cli-002`).
const IGNORED_LIBRARIES_KEY: &str = "ignoredLibraries";

/// Creates the project the language server analyzes, applying the
/// `ignoredLibraries` initialization option and the configuration file's to the projects it discovers.
pub(crate) fn file_backed_project(
    initialize_params: &InitializeParams,
    configuration: &Configuration,
    compiler_options: CompilerOptions,
) -> FileBackedProject {
    let mut project = FileBackedProject::with_options(compiler_options);
    project.set_ignored_libraries(
        configuration.ignored_libraries(ignored_libraries(initialize_params)),
    );
    project
}

/// The names in the `ignoredLibraries` array of the initialization options.
///
/// A missing option ignores nothing. An entry that is not a string is logged
/// and skipped, as an unknown dialect is.
fn ignored_libraries(initialize_params: &InitializeParams) -> Vec<LibraryName> {
    let Some(value) = initialize_params
        .initialization_options
        .as_ref()
        .and_then(|opts| opts.get(IGNORED_LIBRARIES_KEY))
    else {
        return Vec::new();
    };
    let Some(entries) = value.as_array() else {
        warn!("Ignoring {IGNORED_LIBRARIES_KEY} in initializationOptions: not an array");
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|entry| match entry.as_str() {
            Some(name) => {
                debug!("Ignoring references to library {name}");
                Some(LibraryName::from(name))
            }
            None => {
                warn!("Ignoring non-string entry {entry} in {IGNORED_LIBRARIES_KEY}");
                None
            }
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::test_helpers::resource_path;
    use ironplc_problems::Problem;
    use ironplc_project::project::Project;
    use lsp_types::{ClientCapabilities, WorkDoneProgressParams};
    use spec_test_macro::spec_test;

    /// Builds `InitializeParams` carrying the given `initializationOptions`.
    #[allow(deprecated)]
    pub(crate) fn params_with(init: serde_json::Value) -> InitializeParams {
        InitializeParams {
            process_id: None,
            root_path: None,
            root_uri: None,
            initialization_options: Some(init),
            capabilities: ClientCapabilities::default(),
            trace: None,
            workspace_folders: None,
            client_info: None,
            locale: None,
            work_done_progress_params: WorkDoneProgressParams {
                work_done_token: None,
            },
        }
    }

    #[test]
    fn ignored_libraries_when_names_given_then_returns_them_in_order() {
        let params = params_with(serde_json::json!({
            "ignoredLibraries": ["Tc3_Module", "Tc2_Standard"]
        }));
        assert_eq!(
            ignored_libraries(&params),
            [
                LibraryName::from("Tc3_Module"),
                LibraryName::from("Tc2_Standard")
            ]
        );
    }

    #[test]
    fn ignored_libraries_when_option_missing_then_empty() {
        let params = params_with(serde_json::json!({ "dialect": "twincat" }));
        assert!(ignored_libraries(&params).is_empty());
    }

    #[test]
    fn ignored_libraries_when_not_an_array_then_empty() {
        let params = params_with(serde_json::json!({ "ignoredLibraries": "Tc3_Module" }));
        assert!(ignored_libraries(&params).is_empty());
    }

    #[test]
    fn ignored_libraries_when_entry_not_a_string_then_skipped() {
        let params = params_with(serde_json::json!({
            "ignoredLibraries": [1, "Tc3_Module", null]
        }));
        assert_eq!(
            ignored_libraries(&params),
            [LibraryName::from("Tc3_Module")]
        );
    }

    /// REQ-CL-cli-002: The language server reads an `ignoredLibraries` array
    /// from its initialization options and applies it to the projects it opens.
    #[spec_test(REQ_CL_cli_002)]
    fn cli_spec_req_cl_002_language_server_applies_ignored_libraries() {
        let dir = resource_path("twincat_unused_references_project");
        let options = CompilerOptions::default();

        // Without the option, both unused references are diagnosed.
        let mut project = file_backed_project(
            &params_with(serde_json::json!({})),
            &Configuration::default(),
            options,
        );
        let codes: Vec<String> = project
            .initialize(&dir)
            .into_iter()
            .map(|d| d.code)
            .collect();
        assert_eq!(codes, [Problem::TwinCatLibraryNotFound.code(); 2]);

        // With both named, the project opens with no problem.
        let params = params_with(serde_json::json!({
            "ignoredLibraries": ["NotBundledOne", "NotBundledTwo"]
        }));
        let mut project = file_backed_project(&params, &Configuration::default(), options);
        let diagnostics = project.initialize(&dir);
        assert!(diagnostics.is_empty(), "unexpected: {diagnostics:?}");
    }
}

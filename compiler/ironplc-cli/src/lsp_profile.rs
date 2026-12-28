//! Selects the profile the language server checks a workspace with.

use ironplc_parser::options::Profile;
use ironplc_sources::discovery::{select_profile, SelectedProfile};
use log::{debug, warn};
use lsp_types::InitializeParams;

use crate::lsp_project::folder_paths;

/// The key in `initializationOptions` naming the profile. Empty or missing
/// means the user chose none.
const PROFILE_KEY: &str = "profile";

/// The profile for the workspace `initialize_params` opens: the one its
/// options name, else the one its folders' projects are written for
/// (`REQ-TPD-cli-002`).
pub(crate) fn selected_profile(initialize_params: &InitializeParams) -> SelectedProfile {
    let folders = initialize_params
        .workspace_folders
        .as_deref()
        .unwrap_or_default();
    let selected = select_profile(given_profile(initialize_params), &folder_paths(folders));
    debug!("Selected profile {selected:?}");
    selected
}

/// The profile the initialization options name. An unknown one is logged and
/// ignored, as an unknown dialect is.
fn given_profile(initialize_params: &InitializeParams) -> Option<Profile> {
    let name = initialize_params
        .initialization_options
        .as_ref()?
        .get(PROFILE_KEY)?
        .as_str()
        .filter(|name| !name.is_empty())?;
    match name.parse() {
        Ok(profile) => Some(profile),
        Err(error) => {
            warn!("Ignoring {PROFILE_KEY} in initializationOptions: {error}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lsp_libraries::tests::params_with;
    use crate::test_helpers::resource_path;
    use ironplc_sources::discovery::ProfileSource;
    use lsp_types::{Uri, WorkspaceFolder};
    use spec_test_macro::spec_test;
    use std::path::Path;
    use std::str::FromStr;

    fn folder(path: &Path) -> WorkspaceFolder {
        let path = path.display().to_string().replace('\\', "/");
        WorkspaceFolder {
            uri: Uri::from_str(&format!("file:///{}", path.trim_start_matches('/'))).unwrap(),
            name: String::from("folder"),
        }
    }

    fn selected(options: serde_json::Value, folders: Vec<WorkspaceFolder>) -> SelectedProfile {
        let mut params = params_with(options);
        params.workspace_folders = Some(folders);
        selected_profile(&params)
    }

    /// REQ-TPD-cli-002: The language server selects `twincat` for a workspace
    /// with a TwinCAT project, unless the options name a profile.
    #[spec_test(REQ_TPD_cli_002)]
    fn cli_spec_req_tpd_002_workspace_with_twincat_project_selects_twincat() {
        let twincat = || folder(&resource_path("twincat_unused_references_project"));
        let other_dir = tempfile::TempDir::new().unwrap();
        let other = || folder(other_dir.path());
        let automatic = SelectedProfile {
            profile: Profile::TwinCat,
            source: ProfileSource::Project,
        };

        for unnamed in [
            serde_json::json!({}),
            serde_json::json!({"profile": ""}),
            serde_json::json!({"profile": "beckhoff"}),
            // These two replace a part of a profile and name none.
            serde_json::json!({"dialect": "codesys", "baseSet": "codesys"}),
        ] {
            assert_eq!(
                selected(unnamed.clone(), vec![other(), twincat()]),
                automatic
            );
            assert_eq!(selected(unnamed, vec![other()]), SelectedProfile::default());
        }

        assert_eq!(
            selected(
                serde_json::json!({"profile": "iec61131-3-ed2"}),
                vec![twincat()]
            ),
            SelectedProfile {
                profile: Profile::Iec61131_3Ed2,
                source: ProfileSource::Given,
            }
        );
    }

    #[test]
    fn selected_profile_when_no_folders_then_default() {
        let params = params_with(serde_json::json!({}));

        assert_eq!(selected_profile(&params), SelectedProfile::default());
    }
}

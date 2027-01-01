//! Selects the profile the language server checks a workspace with.

use std::path::Path;

use ironplc_parser::options::Profile;
use ironplc_sources::discovery::{select_profile, SelectedProfile};
use log::{debug, warn};
use lsp_types::InitializeParams;

/// The key in `initializationOptions` naming the profile. Empty or missing
/// means the user chose none.
const PROFILE_KEY: &str = "profile";

/// The profile for the project of `paths`: the one the initialization options
/// name, else `configured`, the one the configuration file names, else the one
/// the paths' projects are written for
/// (`REQ-TPD-cli-006`).
pub(crate) fn selected_profile(
    initialize_params: &InitializeParams,
    configured: Option<Profile>,
    paths: &[&Path],
) -> SelectedProfile {
    let selected = select_profile(given_profile(initialize_params), configured, paths);
    debug!("Selected profile {selected:?}");
    selected
}

/// The profile the initialization options name. An unknown one is logged and
/// ignored, as an unknown dialect is.
pub(crate) fn given_profile(initialize_params: &InitializeParams) -> Option<Profile> {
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
    use spec_test_macro::spec_test;

    fn selected(options: serde_json::Value, paths: &[&Path]) -> SelectedProfile {
        selected_profile(&params_with(options), None, paths)
    }

    /// REQ-TPD-cli-006: The language server selects `twincat` for a workspace
    /// with a TwinCAT project, unless the options name a profile.
    #[spec_test(REQ_TPD_cli_006)]
    fn cli_spec_req_tpd_006_workspace_with_twincat_project_selects_twincat() {
        let twincat = resource_path("twincat_unused_references_project");
        let other_dir = tempfile::TempDir::new().unwrap();
        let other = other_dir.path();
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
            assert_eq!(selected(unnamed.clone(), &[other, &twincat]), automatic);
            assert_eq!(selected(unnamed, &[other]), SelectedProfile::default());
        }

        assert_eq!(
            selected(
                serde_json::json!({"profile": "iec61131-3-ed2"}),
                &[&twincat]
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

        assert_eq!(
            selected_profile(&params, None, &[]),
            SelectedProfile::default()
        );
    }
}

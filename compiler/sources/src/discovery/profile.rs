//! Which profile a compilation of some paths uses (ADR-0095).
//!
//! A TwinCAT manifest says which product the project is written for, so a
//! project read through one selects the `twincat` profile when nothing else
//! chose one. The command line and the language server both ask here, so they
//! agree about the same project.

use std::path::Path;

use ironplc_parser::options::Profile;

use super::{detect_twincat, Detection};

/// What chose a profile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProfileSource {
    /// The user named it.
    Given,
    /// A project the compilation reads is written for it.
    Project,
    /// Nothing did, so it is the default profile.
    #[default]
    Default,
}

impl ProfileSource {
    /// The name the language server's `ironplc/profile` request answers with.
    pub fn as_str(&self) -> &'static str {
        match self {
            ProfileSource::Given => "given",
            ProfileSource::Project => "project",
            ProfileSource::Default => "default",
        }
    }
}

/// The profile of a compilation, and what chose it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SelectedProfile {
    pub profile: Profile,
    pub source: ProfileSource,
}

/// Selects the profile of a compilation that reads `paths`.
///
/// `given`, the profile the user named, always wins. Otherwise one path that
/// is a TwinCAT project selects `twincat` for the whole compilation, and with
/// none the default profile stays (`REQ-TPD-sources-011`,
/// `REQ-TPD-sources-012`).
///
/// Only a manifest that resolves counts. A `.sln` that names no TwinCAT
/// project belongs to some other product, and says nothing about IEC 61131-3
/// files beside it.
pub fn select_profile<P: AsRef<Path>>(given: Option<Profile>, paths: &[P]) -> SelectedProfile {
    if let Some(profile) = given {
        return SelectedProfile {
            profile,
            source: ProfileSource::Given,
        };
    }
    let any_twincat = paths
        .iter()
        .any(|path| matches!(detect_twincat(path.as_ref()), Detection::Detected(_)));
    if any_twincat {
        SelectedProfile {
            profile: Profile::TwinCat,
            source: ProfileSource::Project,
        }
    } else {
        SelectedProfile::default()
    }
}

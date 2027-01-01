//! Which profile a compilation of some paths uses (ADR-0095).
//!
//! A TwinCAT manifest says which product the project is written for, so a
//! project read through one selects the `twincat` profile when nothing else
//! chose one. The command line and the language server both ask here, so they
//! agree about the same project.

use std::path::Path;

use ironplc_parser::options::Profile;

use super::{detect_twincat, Detection};
use crate::file_access::FileAccess;

/// What chose a profile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProfileSource {
    /// The user named it.
    Given,
    /// The project's configuration file names it.
    Configuration,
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
            ProfileSource::Configuration => "configuration",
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
/// `given`, the profile the user named, always wins, and then `configured`,
/// the one the project's configuration file names. Otherwise one path that
/// is a TwinCAT project selects `twincat` for the whole compilation, and with
/// none the default profile stays (`REQ-TPD-sources-011`,
/// `REQ-TPD-sources-012`).
pub fn select_profile<P: AsRef<Path>>(
    given: Option<Profile>,
    configured: Option<Profile>,
    paths: &[P],
) -> SelectedProfile {
    select_profile_within(given, configured, paths, &FileAccess::unrestricted())
}

/// Selects a profile as [`select_profile`] does, reading only what `access`
/// allows (`REQ-ARC-sources-001`).
pub fn select_profile_within<P: AsRef<Path>>(
    given: Option<Profile>,
    configured: Option<Profile>,
    paths: &[P],
    access: &FileAccess,
) -> SelectedProfile {
    let (profile, source) = if let Some(profile) = given {
        (profile, ProfileSource::Given)
    } else if let Some(profile) = configured {
        (profile, ProfileSource::Configuration)
    } else if paths
        .iter()
        .any(|path| is_twincat_project_within(path.as_ref(), access))
    {
        (Profile::TwinCat, ProfileSource::Project)
    } else {
        (Profile::default(), ProfileSource::Default)
    };
    SelectedProfile { profile, source }
}

/// Whether `path` is a TwinCAT project: a manifest, or a folder holding
/// exactly one, that resolves. A `.sln` that names no TwinCAT project belongs
/// to some other product, and says nothing about IEC 61131-3 files beside it.
pub fn is_twincat_project(path: &Path) -> bool {
    is_twincat_project_within(path, &FileAccess::unrestricted())
}

fn is_twincat_project_within(path: &Path, access: &FileAccess) -> bool {
    matches!(detect_twincat(path, access), Detection::Detected(_))
}

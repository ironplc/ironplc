//! The project's configuration file, `ironplc.toml`
//! (`specs/design/project-configuration.md`).
//!
//! The file holds the options that decide what a program means: its profile,
//! and what replaces a part of it. The command line and the language server
//! both read it here, so checking, building and debugging a project give the
//! same result wherever they are started from.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use ironplc_dsl::core::FileId;
use ironplc_dsl::diagnostic::{Diagnostic, Label};
use ironplc_parser::options::{BaseSetName, CompilerOptions, Dialect, Profile};
use ironplc_problems::Problem;
use log::info;
use toml::Value;

use crate::discovery::is_twincat_project;
use crate::file_access::FileAccess;
use crate::libraries::LibraryName;

/// The name of the configuration file.
pub const CONFIGURATION_FILE: &str = "ironplc.toml";

/// What a configuration file selects. Everything is optional: an empty one is
/// the same as having no file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Configuration {
    /// The file this was read from. `None` when there is none.
    pub file: Option<PathBuf>,
    /// The options the file names.
    pub selection: Selection,
}

/// The options a configuration file names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub profile: Option<Profile>,
    dialect: Option<Dialect>,
    base_set: Option<BaseSetName>,
    /// The `option_key` of each feature flag the file enables.
    flags: Vec<&'static str>,
    /// The `option_key` of each behavior policy, and the alternative's name.
    policies: Vec<(&'static str, String)>,
    default_string_length: Option<u16>,
    /// The library references to ignore, as `--ignore-library` names them.
    ignored_libraries: Vec<LibraryName>,
}

impl Configuration {
    /// The configuration of a compilation that reads `paths`.
    ///
    /// Each path's file is the nearest one, in the path's own folder or one
    /// above it (`REQ-PC-sources-001`). A compilation has one configuration,
    /// so two files must name the same options (`REQ-PC-sources-004`).
    pub fn for_paths<P: AsRef<Path>>(paths: &[P]) -> Result<Self, Diagnostic> {
        Self::for_paths_within(paths, &FileAccess::unrestricted())
    }

    /// The configuration of a compilation that reads `paths`, as
    /// [`Self::for_paths`] finds it, in the folders `access` allows only
    /// (`REQ-ARC-sources-002`).
    pub fn for_paths_within<P: AsRef<Path>>(
        paths: &[P],
        access: &FileAccess,
    ) -> Result<Self, Diagnostic> {
        let mut found: Option<Configuration> = None;
        for path in paths {
            let Some(file) = find(path.as_ref(), access)? else {
                continue;
            };
            if found
                .as_ref()
                .is_some_and(|c| c.file.as_ref() == Some(&file))
            {
                continue;
            }
            let selection = read(&file, access)?;
            match &found {
                None => {
                    found = Some(Configuration {
                        file: Some(file),
                        selection,
                    })
                }
                Some(first) if first.selection == selection => {}
                Some(first) => {
                    let other = first.file.as_deref().unwrap_or(Path::new(""));
                    return Err(invalid(
                        &file,
                        format!(
                            "its options differ from those of {}, which is read with it",
                            other.display()
                        ),
                    ));
                }
            }
        }
        Ok(found.unwrap_or_default())
    }

    /// The compiler options of `profile`, changed by what the file names.
    /// `dialect`, the one the caller names, replaces the file's.
    pub fn compiler_options(&self, profile: Profile, dialect: Option<Dialect>) -> CompilerOptions {
        let selection = &self.selection;
        let mut options = CompilerOptions::from_selection(profile, dialect.or(selection.dialect));
        if let Some(base_set) = selection.base_set {
            options.base_set = base_set;
        }
        for key in &selection.flags {
            options.set_flag_by_key(key, true);
        }
        for (key, alternative) in &selection.policies {
            // Reading the file checked the alternative.
            let _ = options.set_policy_by_key(key, alternative);
        }
        if let Some(length) = selection.default_string_length {
            options.policy_default_string_length = length;
        }
        options
    }

    /// The library references to ignore: the file's, and the caller's `given`.
    pub fn ignored_libraries(&self, given: Vec<LibraryName>) -> Vec<LibraryName> {
        let mut names = self.selection.ignored_libraries.clone();
        names.extend(given);
        names
    }
}

/// Writes a configuration file beside the manifest of each of `paths` that is
/// a TwinCAT project and has none, naming the `twincat` profile
/// (`REQ-PC-sources-005`).
///
/// A file that cannot be written, such as in a read-only folder, is logged
/// and left out: discovery selects the same profile without it.
pub fn create_for_projects<P: AsRef<Path>>(paths: &[P]) {
    for path in paths {
        let path = path.as_ref();
        if !matches!(find(path, &FileAccess::unrestricted()), Ok(None)) || !is_twincat_project(path)
        {
            continue;
        }
        let Some(folder) = folder_of(path) else {
            continue;
        };
        let file = folder.join(CONFIGURATION_FILE);
        // `create_new` never replaces a file.
        let written = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file)
            .and_then(|mut out| out.write_all(TWINCAT_CONFIGURATION.as_bytes()));
        match written {
            Ok(()) => info!("Created {}", file.display()),
            Err(error) => info!("Cannot create {}: {error}", file.display()),
        }
    }
}

/// The file written for a TwinCAT project.
const TWINCAT_CONFIGURATION: &str = "\
# How IronPLC reads this project. IronPLC created this file because the folder
# holds a TwinCAT project. Commit it so that everyone gets the same results.
#
# Each line is an ironplcc option without its leading dashes. To see them, run
# `ironplcc check --help`.
profile = \"twincat\"
";

/// The folder `path` names, or that holds the file it names, as an absolute
/// path.
fn folder_of(path: &Path) -> Option<PathBuf> {
    // `a/../b` has `a` as a parent, so a path that is not plain is resolved.
    let plain = path.is_absolute()
        && !path
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir));
    let path = if plain {
        path.to_path_buf()
    } else {
        fs::canonicalize(path).ok()?
    };
    if path.is_dir() {
        Some(path)
    } else {
        path.parent().map(Path::to_path_buf)
    }
}

/// The configuration file nearest to `path`. The search stops at the last
/// folder `access` allows, and a file there that is a link to somewhere else
/// is reported.
fn find(path: &Path, access: &FileAccess) -> Result<Option<PathBuf>, Diagnostic> {
    if access.is_outside(path) {
        // Loading the path reports it.
        return Ok(None);
    }
    let Some(folder) = folder_of(path) else {
        return Ok(None);
    };
    for folder in folder.ancestors() {
        if access.is_outside(folder) {
            break;
        }
        let file = folder.join(CONFIGURATION_FILE);
        if access.is_outside(&file) {
            return Err(access.outside(&file));
        }
        if access.is_file(&file) {
            return Ok(Some(file));
        }
    }
    Ok(None)
}

fn read(file: &Path, access: &FileAccess) -> Result<Selection, Diagnostic> {
    let text = access
        .read_to_string(file)
        .map_err(|error| invalid(file, error.to_string()))?;
    parse(&text).map_err(|reason| invalid(file, reason))
}

/// The P6014 diagnostic for the configuration file `file`
/// (`REQ-PC-sources-003`).
fn invalid(file: &Path, reason: String) -> Diagnostic {
    Diagnostic::problem(
        Problem::ProjectConfigurationInvalid,
        Label::file(FileId::from_path(file), reason),
    )
}

/// Reads the text of a configuration file. Its keys are the names of the
/// command-line options without the leading dashes (`REQ-PC-sources-002`).
fn parse(text: &str) -> Result<Selection, String> {
    let table: toml::Table = toml::from_str(text).map_err(|error| error.to_string())?;
    let mut selection = Selection::default();
    for (key, value) in &table {
        match key.as_str() {
            "profile" => selection.profile = Some(named(key, value)?),
            "dialect" => selection.dialect = Some(named(key, value)?),
            "base-set" => selection.base_set = Some(named(key, value)?),
            "ignore-library" => selection.ignored_libraries = library_names(key, value)?,
            _ => option(key, value, &mut selection)?,
        }
    }
    Ok(selection)
}

/// Reads a feature flag or a behavior policy.
fn option(key: &str, value: &Value, selection: &mut Selection) -> Result<(), String> {
    let is = |cli_flag: &str| cli_flag.strip_prefix("--") == Some(key);

    if let Some(flag) = CompilerOptions::FEATURE_DESCRIPTORS
        .iter()
        .find(|flag| is(flag.cli_flag))
    {
        // As on the command line, a flag enables and never disables.
        if value.as_bool() != Some(true) {
            return Err(format!(
                "`{key}` can only be true; leave it out to keep what the dialect selects"
            ));
        }
        selection.flags.push(flag.option_key);
        return Ok(());
    }

    if let Some(policy) = CompilerOptions::POLICY_DESCRIPTORS
        .iter()
        .find(|policy| is(policy.cli_flag))
    {
        let alternative = value
            .as_str()
            .filter(|name| policy.alternatives.contains(name))
            .ok_or_else(|| {
                let names = policy.alternatives.join(", ");
                format!("`{key}` must be one of {names}")
            })?;
        selection
            .policies
            .push((policy.option_key, alternative.to_string()));
        return Ok(());
    }

    if is(CompilerOptions::DEFAULT_STRING_LENGTH_POLICY.cli_flag) {
        let length = value
            .as_integer()
            .and_then(|length| u16::try_from(length).ok())
            .ok_or_else(|| format!("`{key}` must be a number from 0 to 65535"))?;
        selection.default_string_length = Some(length);
        return Ok(());
    }

    Err(format!("`{key}` is not an option"))
}

/// Reads the name of a profile, a dialect or a base set.
fn named<T>(key: &str, value: &Value) -> Result<T, String>
where
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    value
        .as_str()
        .ok_or_else(|| format!("`{key}` must be a string"))?
        .parse()
        .map_err(|error: T::Err| error.to_string())
}

fn library_names(key: &str, value: &Value) -> Result<Vec<LibraryName>, String> {
    value
        .as_array()
        .and_then(|names| {
            names
                .iter()
                .map(|name| name.as_str().map(LibraryName::from))
                .collect()
        })
        .ok_or_else(|| format!("`{key}` must be an array of library names"))
}

#[cfg(test)]
mod tests;

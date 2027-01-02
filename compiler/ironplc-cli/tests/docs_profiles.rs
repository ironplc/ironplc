//! Keeps `docs/extensions/profiles.json` equal to what the compiler does.
//!
//! The documentation says which profiles, dialects and base sets have a
//! feature by reading that file (`docs/extensions/ironplc_profiles.py`), so
//! building the documentation needs no compiler. To update the file after
//! changing a profile, run `just docs-profiles` in `compiler`.

use std::path::Path;

use ironplc_base_sets::{BaseSet, BaseSetName, SystemGlobals};
use ironplc_parser::options::{CompilerOptions, Dialect, Profile};
use serde_json::{json, Map, Value};

/// Set to write the file rather than compare it.
const UPDATE: &str = "IRONPLC_UPDATE_DOCS";

/// The dialect and base set a profile selects, and its alternative of each
/// behavior policy, by the option's name.
fn profile(profile: &Profile) -> Value {
    let options = CompilerOptions::from_profile(*profile);
    let mut policies: Map<String, Value> = CompilerOptions::POLICY_DESCRIPTORS
        .iter()
        .map(|policy| {
            let alternative = options.get_policy_by_key(policy.option_key).unwrap();
            (policy.cli_flag.to_string(), json!(alternative))
        })
        .collect();
    policies.insert(
        CompilerOptions::DEFAULT_STRING_LENGTH_POLICY
            .cli_flag
            .to_string(),
        json!(options.policy_default_string_length.to_string()),
    );
    json!({
        "name": profile.cli_name(),
        "dialect": profile.dialect().cli_name(),
        "base_set": profile.base_set().as_str(),
        "policies": policies,
    })
}

/// The feature flags a dialect enables.
fn dialect(dialect: &Dialect) -> Value {
    let options = CompilerOptions::from_dialect(*dialect);
    let flags: Vec<&str> = CompilerOptions::FEATURE_DESCRIPTORS
        .iter()
        .filter(|flag| options.get_flag_by_key(flag.option_key) == Some(true))
        .map(|flag| flag.cli_flag)
        .collect();
    json!({ "name": dialect.cli_name(), "flags": flags })
}

/// The names a base set declares, and the forms it gives the functions whose
/// form differs between base sets.
fn base_set(name: &BaseSetName) -> Value {
    let set = BaseSet::bundled(*name).unwrap();
    let mut names: Vec<String> = set.keep().to_vec();
    names.extend(set.overloads().iter().map(|overload| overload.name.clone()));
    names.extend(
        set.sources()
            .iter()
            .map(|file| file.trim_end_matches(".st").to_string()),
    );
    for globals in set.system_globals() {
        names.extend(
            match globals {
                SystemGlobals::Uptime => vec!["__SYSTEM_UP_TIME", "__SYSTEM_UP_LTIME"],
                SystemGlobals::TimeOfDay => vec!["__SYSTEM_TIME_OF_DAY"],
            }
            .into_iter()
            .map(str::to_string),
        );
    }
    let form = |extensible: bool| {
        if extensible {
            "extensible"
        } else {
            "two-input"
        }
    };
    let mut forms = vec![];
    if set.keeps("CONCAT") {
        forms.push(format!("{} CONCAT", form(set.extensible_concat())));
    }
    if set.keeps("GT") {
        forms.push(format!("{} GT", form(set.extensible_compare())));
    }
    names.sort();
    names.dedup();
    json!({ "name": name.as_str(), "declares": names, "forms": forms })
}

#[test]
fn docs_profiles_when_compared_then_same_as_compiler() {
    let data = json!({
        "profiles": Profile::ALL.iter().map(profile).collect::<Vec<_>>(),
        "dialects": Dialect::ALL.iter().map(dialect).collect::<Vec<_>>(),
        "base_sets": BaseSetName::ALL.iter().map(base_set).collect::<Vec<_>>(),
    });
    let expected = serde_json::to_string_pretty(&data).unwrap() + "\n";
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/extensions/profiles.json");

    if std::env::var_os(UPDATE).is_some() {
        std::fs::write(&file, expected).unwrap();
        return;
    }
    let actual = std::fs::read_to_string(&file)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        actual == expected,
        "docs/extensions/profiles.json differs from the compiler; \
         run `just docs-profiles` in `compiler` and commit the file"
    );
}

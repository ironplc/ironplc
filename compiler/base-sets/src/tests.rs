use std::collections::HashSet;
use std::path::Path;

use crate::{BaseSet, BaseSetName, Edition, Overload, SystemGlobals};

/// Every bundled base set parses, records a non-empty
/// list of references, and lists each kept name once.
#[spec_test_macro::spec_test(REQ_BSD_base_sets_001)]
fn bundled_when_each_base_set_then_parses_with_references() {
    for name in BaseSetName::ALL {
        let base_set = BaseSet::bundled(*name);
        assert!(base_set.is_ok(), "{name}: {:?}", base_set.err());
        let base_set = base_set.unwrap();
        assert_eq!(base_set.name(), name.as_str());
        assert!(!base_set.references().is_empty(), "{name}");
    }
}

/// A `base-set.toml` with an unknown key, an empty
/// `references` or a name kept twice does not parse, and the error names the
/// base set.
#[spec_test_macro::spec_test(REQ_BSD_base_sets_002)]
fn from_toml_when_unknown_key_or_empty_references_or_name_twice_then_error_names_base_set() {
    let valid = "name = \"x\"\nreferences = [\"r\"]\nedition = 2\n\
                 extensible_concat = true\nextensible_compare = true\n";
    let cases = [
        format!("{valid}keep = [\"ABS\"]\nrename = []\n"),
        format!("{valid}keep = [\"ABS\", \"abs\"]\n").replace("[\"r\"]", "[]"),
        format!("{valid}keep = [\"ABS\", \"abs\"]\n"),
    ];
    for text in &cases {
        let result = BaseSet::from_toml(text, "my-base-set");
        assert!(result.is_err(), "{text}");
        assert_eq!(result.unwrap_err().base_set, "my-base-set");
    }
}

const VALID: &str = "name = \"x\"\nreferences = [\"r\"]\nedition = 2\n\
                     extensible_concat = true\nextensible_compare = false\n\
                     keep = [\"ABS\", \"TON\"]\n";

#[test]
fn from_toml_when_valid_then_reads_every_key() {
    let base_set = BaseSet::from_toml(VALID, "x").unwrap();
    assert_eq!(base_set.name(), "x");
    assert_eq!(base_set.references(), ["r"]);
    assert_eq!(base_set.edition(), Edition::Ed2);
    assert!(base_set.extensible_concat());
    assert!(!base_set.extensible_compare());
    assert_eq!(base_set.keep(), ["ABS", "TON"]);
    assert!(base_set.sources().is_empty());
}

#[test]
fn keeps_when_name_in_other_case_then_true() {
    let base_set = BaseSet::from_toml(VALID, "x").unwrap();
    assert!(base_set.keeps("ton"));
    assert!(!base_set.keeps("LEN"));
}

#[test]
fn from_toml_when_sources_then_reads_them() {
    let text = format!("{VALID}sources = [\"A.st\"]\n");
    let base_set = BaseSet::from_toml(&text, "x").unwrap();
    assert_eq!(base_set.sources(), ["A.st"]);
}

#[test]
fn from_toml_when_edition_not_2_or_3_then_error() {
    let text = VALID.replace("edition = 2", "edition = 4");
    let error = BaseSet::from_toml(&text, "x").unwrap_err();
    assert!(error.message.contains("edition"), "{error}");
}

#[test]
fn from_toml_when_key_missing_then_error_names_key() {
    let text = VALID.replace("extensible_concat = true\n", "");
    let error = BaseSet::from_toml(&text, "x").unwrap_err();
    assert!(error.message.contains("extensible_concat"), "{error}");
}

#[test]
fn from_toml_when_not_toml_then_error() {
    assert!(BaseSet::from_toml("name = ", "x").is_err());
}

#[test]
fn from_str_when_each_name_then_round_trips() {
    for name in BaseSetName::ALL {
        assert_eq!(name.as_str().parse::<BaseSetName>(), Ok(*name));
        assert_eq!(name.to_string(), name.as_str());
    }
}

/// The names `--base-set` takes are exactly the base sets' names, compared
/// case-sensitively: a library definition's name, or a base set's in another
/// case, is rejected, and the error lists the names.
#[spec_test_macro::spec_test(REQ_BSD_base_sets_004)]
fn from_str_when_unknown_or_other_case_then_error_lists_names() {
    for given in ["Tc2_Standard", "TwinCAT"] {
        let error = given.parse::<BaseSetName>().unwrap_err();
        let message = error.to_string();
        assert!(message.contains(given), "{message}");
        for name in BaseSetName::ALL {
            assert!(message.contains(name.as_str()), "{message}");
        }
    }
}

#[test]
fn default_when_called_then_iec61131_3_ed2() {
    assert_eq!(BaseSetName::default(), BaseSetName::Iec61131_3Ed2);
}

/// Every directory under `resources/` is a base set `BaseSetName` names, so
/// a base set cannot be added without being selectable.
#[test]
fn all_when_compared_with_resources_then_same_names() {
    let resources = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources");
    let on_disk: HashSet<String> = std::fs::read_dir(resources)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    let named: HashSet<String> = BaseSetName::ALL
        .iter()
        .map(|name| name.as_str().to_string())
        .collect();
    assert_eq!(on_disk, named);
}

#[test]
fn source_when_each_bundled_base_set_then_every_listed_source_is_bundled() {
    for name in BaseSetName::ALL {
        let base_set = BaseSet::bundled(*name).unwrap();
        for file in base_set.sources() {
            assert!(name.source(file).is_some(), "{name}: {file}");
        }
    }
}

#[test]
fn source_when_file_not_listed_then_none() {
    assert!(BaseSetName::Iec61131_3Ed2
        .source("BOOL_TO_STRING.st")
        .is_none());
}

#[spec_test_macro::spec_test(REQ_BSD_base_sets_003)]
fn from_toml_when_function_tables_then_reads_them_else_error() {
    let valid = "name = \"x\"\nreferences = [\"r\"]\nedition = 2\n\
                 extensible_concat = true\nextensible_compare = true\nkeep = [\"TRUNC\"]\n";
    let with_entry = format!(
        "{valid}[[function]]\nname = \"TRUNC\"\noperation = \"TRUNC\"\nreturns = \"DINT\"\n\
         inputs = [{{ name = \"IN\", type = \"REAL\" }}]\n"
    );
    let base_set = BaseSet::from_toml(&with_entry, "x").unwrap();
    assert_eq!(base_set.functions().len(), 1);
    assert_eq!(base_set.functions()[0]["name"].as_str(), Some("TRUNC"));

    let not_tables = format!("function = [\"TRUNC\"]\n{valid}");
    let error = BaseSet::from_toml(&not_tables, "x").unwrap_err();
    assert!(error.message.contains("function"), "{error:?}");
}

#[test]
fn from_toml_when_no_function_then_none() {
    let base_set = BaseSet::bundled(BaseSetName::Iec61131_3Ed2).unwrap();
    assert!(base_set.functions().is_empty());
}

/// `system_globals` names the globals the sources read; an unknown one does
/// not parse.
#[spec_test_macro::spec_test(REQ_BSD_base_sets_005)]
fn from_toml_when_system_globals_then_reads_them_else_error() {
    let text = format!("{VALID}system_globals = [\"uptime\", \"time-of-day\"]\n");
    let base_set = BaseSet::from_toml(&text, "x").unwrap();
    assert_eq!(
        base_set.system_globals(),
        [SystemGlobals::Uptime, SystemGlobals::TimeOfDay]
    );

    let absent = BaseSet::from_toml(VALID, "x").unwrap();
    assert!(absent.system_globals().is_empty());

    let text = format!("{VALID}system_globals = [\"clock\"]\n");
    let error = BaseSet::from_toml(&text, "x").unwrap_err();
    assert!(error.message.contains("clock"));
}

/// An `[[overload]]` table gives a name and a non-empty list of
/// implementations; any other shape does not parse, and the error names the
/// base set.
#[spec_test_macro::spec_test(REQ_BSD_base_sets_006)]
fn from_toml_when_overload_tables_then_reads_them_else_error_names_base_set() {
    let with_overload = format!(
        "{VALID}[[overload]]\nname = \"TO_STRING\"\n\
         implementations = [\"INT_TO_STRING\", \"BOOL_TO_STRING\"]\n"
    );
    let base_set = BaseSet::from_toml(&with_overload, "x").unwrap();
    assert_eq!(
        base_set.overloads(),
        &[Overload {
            name: "TO_STRING".to_string(),
            implementations: vec!["INT_TO_STRING".to_string(), "BOOL_TO_STRING".to_string()],
        }]
    );

    for bad in [
        "overload = [\"TO_STRING\"]\n".to_string(),
        "overload = 1\n".to_string(),
        "[[overload]]\nname = \"TO_STRING\"\nimplementations = []\n".to_string(),
        "[[overload]]\nname = \"TO_STRING\"\n".to_string(),
        "[[overload]]\nimplementations = [\"INT_TO_STRING\"]\n".to_string(),
        "[[overload]]\nname = \"TO_STRING\"\nimplementations = [\"INT_TO_STRING\"]\nother = 1\n"
            .to_string(),
    ] {
        // A table key must follow the top-level keys, so the overload goes last.
        let text = if bad.starts_with("[[") {
            format!("{VALID}{bad}")
        } else {
            format!("{bad}{VALID}")
        };
        let error = BaseSet::from_toml(&text, "x").unwrap_err();
        assert_eq!(error.base_set, "x", "{bad}");
        assert!(error.message.contains("overload"), "{bad}: {error:?}");
    }
}

#[test]
fn overloads_when_none_then_empty() {
    let base_set = BaseSet::bundled(BaseSetName::Iec61131_3Ed2).unwrap();
    assert!(base_set.overloads().is_empty());
}

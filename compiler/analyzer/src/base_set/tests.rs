use std::collections::HashSet;

use ironplc_base_sets::{BaseSet, BaseSetName, Edition};
use ironplc_dsl::{common::TypeName, core::Id};
use ironplc_parser::options::{CompilerOptions, Dialect};

use super::{edition_names, standard_environments};

fn bundled(name: BaseSetName) -> BaseSet {
    BaseSet::bundled(name).unwrap()
}

fn options_with(base_set: BaseSetName) -> CompilerOptions {
    CompilerOptions {
        base_set,
        ..CompilerOptions::default()
    }
}

/// REQ-BSD-analyzer-006: every bundled base set keeps only names its
/// edition's tables declare.
#[test]
fn bundled_when_each_base_set_then_keeps_only_names_of_its_edition() {
    for name in BaseSetName::ALL {
        let base_set = bundled(*name);
        let declared: HashSet<String> = edition_names(base_set.edition()).into_iter().collect();
        for kept in base_set.keep() {
            assert!(
                declared.contains(&kept.to_uppercase()),
                "{name} keeps {kept}, which its edition's tables do not declare"
            );
        }
    }
}

/// REQ-BSD-analyzer-019: `iec61131-3-ed2` keeps every name of the Edition 2
/// tables, and `iec61131-3-ed3` every name of the Edition 3 tables.
#[test]
fn bundled_when_iec_base_set_then_keeps_every_name_of_its_edition() {
    for (name, edition) in [
        (BaseSetName::Iec61131_3Ed2, Edition::Ed2),
        (BaseSetName::Iec61131_3Ed3, Edition::Ed3),
    ] {
        let base_set = bundled(name);
        assert_eq!(base_set.edition(), edition);
        for declared in edition_names(edition) {
            assert!(base_set.keeps(&declared), "{name} does not keep {declared}");
        }
    }
}

/// Until what CODESYS and TwinCAT have with no library reference is
/// established, their base sets keep every Edition 2 name, as their dialect
/// presets give today.
#[test]
fn bundled_when_codesys_or_twincat_then_keeps_every_edition_2_name() {
    for name in [BaseSetName::Codesys, BaseSetName::TwinCat] {
        let base_set = bundled(name);
        assert_eq!(base_set.edition(), Edition::Ed2);
        for declared in edition_names(Edition::Ed2) {
            assert!(base_set.keeps(&declared), "{name} does not keep {declared}");
        }
    }
}

/// REQ-BSD-analyzer-001: the standard functions and function blocks are the
/// tables' names the base set keeps.
#[test]
fn standard_environments_when_ed2_base_set_then_has_edition_2_names_only() {
    let (types, functions) = standard_environments(&CompilerOptions::default()).unwrap();
    assert!(functions.get(&Id::from("LEN")).is_some());
    assert!(functions.get(&Id::from("ATAN2")).is_none());
    assert!(types.get(&TypeName::from("ton")).is_some());
    assert!(types.get(&TypeName::from("ctu_int")).is_none());
}

/// REQ-BSD-analyzer-005, by the base set: Edition 3's names come with the
/// `iec61131-3-ed3` base set, whatever the flags say.
#[test]
fn standard_environments_when_ed3_base_set_then_has_atan2_and_int_counters() {
    let options = CompilerOptions {
        allow_atan2: false,
        allow_int_counter_names: false,
        ..options_with(BaseSetName::Iec61131_3Ed3)
    };
    let (types, functions) = standard_environments(&options).unwrap();
    assert!(functions.get(&Id::from("ATAN2")).is_some());
    assert!(types.get(&TypeName::from("ctu_int")).is_some());
}

/// REQ-BSD-analyzer-002: `__TRUNC` and `__MOD` are declared under every base
/// set, and so is `SIZEOF` when `allow_sizeof` is on.
#[test]
fn standard_environments_when_each_base_set_then_has_intrinsics() {
    for name in BaseSetName::ALL {
        let options = CompilerOptions {
            allow_sizeof: true,
            ..options_with(*name)
        };
        let (_, functions) = standard_environments(&options).unwrap();
        for intrinsic in ["__TRUNC", "__MOD", "SIZEOF"] {
            assert!(
                functions.get(&Id::from(intrinsic)).is_some(),
                "{name}: {intrinsic}"
            );
        }
    }
}

/// Under each dialect preset, `CONCAT` and `GT` take the inputs its flags
/// say, as before base sets.
#[test]
fn standard_environments_when_each_dialect_then_arity_follows_flags() {
    for dialect in Dialect::ALL {
        let options = CompilerOptions::from_dialect(*dialect);
        let (_, functions) = standard_environments(&options).unwrap();
        let concat = functions.get(&Id::from("CONCAT")).unwrap();
        assert_eq!(
            concat.is_extensible, options.allow_extensible_concat,
            "{dialect}"
        );
        let gt = functions.get(&Id::from("GT")).unwrap();
        assert_eq!(
            gt.is_extensible, options.allow_extensible_compare,
            "{dialect}"
        );
    }
}

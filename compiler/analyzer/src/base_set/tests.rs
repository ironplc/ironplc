use std::collections::HashSet;

use ironplc_base_sets::{BaseSet, BaseSetName, Edition};
use ironplc_dsl::{common::TypeName, core::Id};
use ironplc_parser::options::CompilerOptions;

use super::{edition_names, standard_environments};
use crate::library_definition::LibraryDefinition;

fn bundled(name: BaseSetName) -> BaseSet {
    BaseSet::bundled(name).unwrap()
}

fn options_with(base_set: BaseSetName) -> CompilerOptions {
    CompilerOptions {
        base_set,
        ..CompilerOptions::default()
    }
}

/// every bundled base set keeps only names its
/// edition's tables declare.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_006)]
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

/// `iec61131-3-ed2` keeps every name of the Edition 2
/// tables, and `iec61131-3-ed3` every name of the Edition 3 tables.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_019)]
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

/// Until what CODESYS has with no library reference is established, its
/// base set keeps every Edition 2 name, as its dialect preset gives today.
#[test]
fn bundled_when_codesys_then_keeps_every_edition_2_name() {
    let base_set = bundled(BaseSetName::Codesys);
    assert_eq!(base_set.edition(), Edition::Ed2);
    for declared in edition_names(Edition::Ed2) {
        assert!(
            base_set.keeps(&declared),
            "codesys does not keep {declared}"
        );
    }
}

/// The names `Tc2_Standard` declares, upper case.
fn tc2_standard_names() -> Vec<String> {
    let definition = LibraryDefinition::bundled("Tc2_Standard").unwrap().unwrap();
    definition
        .functions
        .iter()
        .map(|entry| entry.name.to_uppercase())
        .chain(
            definition
                .function_blocks
                .iter()
                .map(|entry| entry.name.to_uppercase()),
        )
        .collect()
}

/// Whether TwinCAT documents no operator of this Edition 2 name, per
/// `specs/design/library-interfaces/twincat-operators.md`: the typed
/// counters, the time functions with `CONCAT_DATE_TOD`, and the BCD
/// conversions.
fn twincat_lacks(name: &str) -> bool {
    name.starts_with("CTU_")
        || name.starts_with("CTD_")
        || name.starts_with("CTUD_")
        || name.contains("_BCD_TO_")
        || name.contains("_TO_BCD_")
        || name == "BCD_TO_INT"
        || name == "INT_TO_BCD"
        || name == "CONCAT_DATE_TOD"
        || ["ADD_", "SUB_", "MUL_", "DIV_"]
            .iter()
            .any(|prefix| name.starts_with(prefix))
}

/// no name the `twincat` base set keeps is declared
/// by `Tc2_Standard`. It keeps every other Edition 2 name that TwinCAT
/// documents as an operator.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_018)]
fn bundled_when_twincat_then_keeps_edition_2_names_twincat_documents_but_tc2_standards() {
    let base_set = bundled(BaseSetName::TwinCat);
    let tc2_standard = tc2_standard_names();
    assert_eq!(base_set.edition(), Edition::Ed2);
    assert!(!base_set.extensible_compare());
    for declared in edition_names(Edition::Ed2) {
        assert_eq!(
            base_set.keeps(&declared),
            !tc2_standard.contains(&declared) && !twincat_lacks(&declared),
            "twincat and {declared}"
        );
    }
    for kept in [
        "TRUNC",
        "EXPT",
        "MUX",
        "DATE_AND_TIME_TO_DATE",
        "TIME_TO_STRING",
        "DT_TO_STRING",
    ] {
        assert!(base_set.keeps(kept), "twincat does not keep {kept}");
    }
}

/// Whether the type name `name` is a date or time type's.
fn is_date_or_time(name: &str) -> bool {
    ["DATE", "DT", "TOD", "DATE_AND_TIME", "TIME_OF_DAY", "TIME"]
        .contains(&name.strip_prefix('L').unwrap_or(name))
}

/// Whether RuSTy lacks this Edition 3 name, per
/// `specs/design/library-interfaces/rusty-operators.md`: `CONCAT_DATE_TOD`,
/// the BCD conversions, two of the conversions to `STRING`, and the
/// conversions between a date or time type and a number, a bit string or a
/// `STRING`, other than those to `TIME` and `LTIME`.
fn rusty_lacks(name: &str) -> bool {
    if ["CONCAT_DATE_TOD", "SINT_TO_STRING", "WORD_TO_STRING"].contains(&name)
        || name.contains("BCD")
    {
        return true;
    }
    name.split_once("_TO_").is_some_and(|(source, target)| {
        is_date_or_time(source) != is_date_or_time(target) && !["TIME", "LTIME"].contains(&target)
    })
}

/// The `rusty` base set keeps every Edition 3 name but
/// those RuSTy lacks.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_023)]
fn bundled_when_rusty_then_keeps_edition_3_names_but_those_rusty_lacks() {
    let base_set = bundled(BaseSetName::Rusty);
    assert_eq!(base_set.edition(), Edition::Ed3);
    assert!(base_set.extensible_concat());
    assert!(base_set.extensible_compare());
    for declared in edition_names(Edition::Ed3) {
        assert_eq!(
            base_set.keeps(&declared),
            !rusty_lacks(&declared),
            "rusty and {declared}"
        );
    }
    for kept in ["ATAN2", "CTU_INT", "INT_TO_STRING", "DINT_TO_TIME"] {
        assert!(base_set.keeps(kept), "rusty does not keep {kept}");
    }
    for left_out in [
        "BCD_TO_INT",
        "TIME_TO_DINT",
        "DWORD_TO_LDT",
        "TIME_TO_STRING",
    ] {
        assert!(!base_set.keeps(left_out), "rusty keeps {left_out}");
    }
}

/// Whether the Open Industry Project (OIP) lacks this Edition 3 name, per
/// `specs/design/library-interfaces/oip-operators.md`: the conversions between
/// a calendar type and a number or bit string (not a `STRING`, which OIP
/// has), the function forms of its
/// operators, and four names it does not list.
fn oip_lacks(name: &str) -> bool {
    if [
        "AND", "OR", "XOR", "NOT", "MOD", "ATAN2", "CTU_INT", "CTD_INT", "CTUD_INT",
    ]
    .contains(&name)
    {
        return true;
    }
    let is_calendar = |name: &str| is_date_or_time(name) && !["TIME", "LTIME"].contains(&name);
    name.split_once("_TO_").is_some_and(|(source, target)| {
        target != "STRING" && is_calendar(source) != is_calendar(target)
    })
}

/// The `oip` base set keeps every Edition 3 name but those OIP lacks.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_027)]
fn bundled_when_oip_then_keeps_edition_3_names_but_those_oip_lacks() {
    let base_set = bundled(BaseSetName::Oip);
    assert_eq!(base_set.edition(), Edition::Ed3);
    assert!(base_set.extensible_concat());
    assert!(base_set.extensible_compare());
    for declared in edition_names(Edition::Ed3) {
        assert_eq!(
            base_set.keeps(&declared),
            !oip_lacks(&declared),
            "oip and {declared}"
        );
    }
    for kept in [
        "TON",
        "CTU_DINT",
        "TIME_TO_DINT",
        "DT_TO_DATE",
        "BCD_TO_INT",
        "DATE_TO_STRING",
    ] {
        assert!(base_set.keeps(kept), "oip does not keep {kept}");
    }
    for left_out in ["ATAN2", "DATE_TO_DINT", "UDINT_TO_LTOD", "MOD"] {
        assert!(!base_set.keeps(left_out), "oip keeps {left_out}");
    }
}

/// The names of the functions and function blocks a library declares,
/// upper case.
fn declared_pou_names(library: &ironplc_dsl::common::Library) -> Vec<String> {
    use ironplc_dsl::common::LibraryElementKind;
    library
        .elements
        .iter()
        .filter_map(|element| match element {
            LibraryElementKind::FunctionDeclaration(decl) => Some(decl.name.to_string()),
            LibraryElementKind::FunctionBlockDeclaration(decl) => Some(decl.name.to_string()),
            _ => None,
        })
        .map(|name| name.to_uppercase())
        .collect()
}

/// no declaration in a bundled base set's ST sources
/// has the name of a function or function block of its edition's tables.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_020)]
fn base_set_sources_when_each_base_set_then_no_name_of_its_edition() {
    for name in BaseSetName::ALL {
        let options = options_with(*name);
        let declared: HashSet<String> = edition_names(bundled(*name).edition())
            .into_iter()
            .collect();
        let sources = super::base_set_sources(&options).unwrap();
        assert_eq!(sources.len(), bundled(*name).sources().len(), "{name}");
        for source in &sources {
            for pou in declared_pou_names(source) {
                assert!(!declared.contains(&pou), "{name} declares {pou}");
            }
        }
    }
}

#[test]
fn base_set_sources_when_twincat_then_declares_bool_to_string() {
    let sources = super::base_set_sources(&options_with(BaseSetName::TwinCat)).unwrap();
    let names: Vec<String> = sources.iter().flat_map(declared_pou_names).collect();
    assert_eq!(names, ["BOOL_TO_STRING", "TIME"]);
}

/// the standard functions and function blocks are the
/// tables' names the base set keeps.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_001)]
fn standard_environments_when_ed2_base_set_then_has_edition_2_names_only() {
    let (types, functions, _) = standard_environments(&CompilerOptions::default(), &[]).unwrap();
    assert!(functions.get(&Id::from("LEN")).is_some());
    assert!(functions.get(&Id::from("ATAN2")).is_none());
    assert!(types.get(&TypeName::from("ton")).is_some());
    assert!(types.get(&TypeName::from("ctu_int")).is_none());
}

/// Edition 3's names come with the
/// `iec61131-3-ed3` base set.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_005)]
fn standard_environments_when_ed3_base_set_then_has_atan2_and_int_counters() {
    let options = options_with(BaseSetName::Iec61131_3Ed3);
    let (types, functions, _) = standard_environments(&options, &[]).unwrap();
    assert!(functions.get(&Id::from("ATAN2")).is_some());
    assert!(types.get(&TypeName::from("ctu_int")).is_some());
}

/// `__TRUNC` and `__MOD` are declared under every base
/// set, and so is `SIZEOF` when `allow_sizeof` is on.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_002)]
fn standard_environments_when_each_base_set_then_has_intrinsics() {
    for name in BaseSetName::ALL {
        let options = CompilerOptions {
            allow_sizeof: true,
            ..options_with(*name)
        };
        let (_, functions, _) = standard_environments(&options, &[]).unwrap();
        for intrinsic in ["__TRUNC", "__MOD", "SIZEOF"] {
            assert!(
                functions.get(&Id::from(intrinsic)).is_some(),
                "{name}: {intrinsic}"
            );
        }
    }
}

/// Under each base set, `CONCAT` and `GT` take the inputs its
/// `extensible_concat` and `extensible_compare` keys say
/// (REQ-CB-analyzer-056, REQ-KF-analyzer-012).
#[test]
fn standard_environments_when_each_base_set_then_arity_follows_its_keys() {
    for name in BaseSetName::ALL {
        let base_set = bundled(*name);
        let (_, functions, _) = standard_environments(&options_with(*name), &[]).unwrap();
        // The twincat base set keeps no CONCAT: Tc2_Standard declares it.
        if let Some(concat) = functions.get(&Id::from("CONCAT")) {
            assert_eq!(concat.is_extensible, base_set.extensible_concat(), "{name}");
        }
        let gt = functions.get(&Id::from("GT")).unwrap();
        assert_eq!(gt.is_extensible, base_set.extensible_compare(), "{name}");
    }
}

/// every bundled base set's entries fit their
/// operations and name functions it keeps, and the twincat entries replace
/// the tables' declarations of `TRUNC` and `EXPT`.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_021)]
fn standard_environments_when_each_base_set_then_entries_declared() {
    for name in BaseSetName::ALL {
        let environments = standard_environments(&options_with(*name), &[]);
        assert!(environments.is_ok(), "{name}: {:?}", environments.err());
    }
    let (_, functions, _) =
        standard_environments(&options_with(BaseSetName::TwinCat), &[]).unwrap();
    let trunc = functions.get(&Id::from("TRUNC")).unwrap();
    assert_eq!(trunc.parameters.len(), 1);
    assert!(
        matches!(
            &trunc.return_type,
            Some(ironplc_dsl::common::FunctionReturnType::Named(t)) if t == &TypeName::from("DINT")
        ),
        "{:?}",
        trunc.return_type
    );
}

/// A base set's file with the given keep list and one `TRUNC` entry.
fn base_set_with_trunc_entry(keep: &str, returns: &str) -> BaseSet {
    BaseSet::from_toml(
        &format!(
            "name = \"x\"\nreferences = [\"r\"]\nedition = 2\n\
             extensible_concat = true\nextensible_compare = true\nkeep = [{keep}]\n\
             [[function]]\nname = \"TRUNC\"\noperation = \"TRUNC\"\nreturns = \"{returns}\"\n\
             inputs = [{{ name = \"IN\", type = \"REAL\" }}]\n"
        ),
        "x",
    )
    .unwrap()
}

/// an entry for a name the base set does not keep, or
/// one that does not fit its operation, fails.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_021)]
fn declare_entries_when_not_kept_or_not_fitting_then_internal_error() {
    let (mut types, mut functions, _) =
        standard_environments(&options_with(BaseSetName::Iec61131_3Ed2), &[]).unwrap();

    let not_kept = base_set_with_trunc_entry("\"ABS\"", "DINT");
    assert!(super::declare_entries(&not_kept, &mut types, &mut functions).is_err());

    let not_fitting = base_set_with_trunc_entry("\"TRUNC\"", "STRING");
    assert!(super::declare_entries(&not_fitting, &mut types, &mut functions).is_err());

    let fitting = base_set_with_trunc_entry("\"TRUNC\"", "DINT");
    assert!(super::declare_entries(&fitting, &mut types, &mut functions).is_ok());
}

/// Every bundled base set's overloads name functions it has, with agreeing
/// input counts and differing input types: analysis of a program under each
/// passes the check. The `twincat` base set's `TO_STRING` stands for its 20
/// typed conversions to `STRING`.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_028)]
fn check_when_each_bundled_base_set_then_overloads_pass() {
    let program = ironplc_parser::parse_program(
        "PROGRAM main END_PROGRAM",
        &ironplc_dsl::core::FileId::default(),
        &CompilerOptions::default(),
    )
    .unwrap();
    for name in BaseSetName::ALL {
        let options = options_with(*name);
        let resolved = crate::stages::resolve_types(&[&program], &options);
        let (_, context) = resolved.unwrap_or_else(|err| panic!("{name}: {err:?}"));
        let overloads = context.functions().overloads().count();
        assert_eq!(overloads, bundled(*name).overloads().len(), "{name}");
    }
    let to_string = bundled(BaseSetName::TwinCat);
    let to_string = &to_string.overloads()[0];
    assert_eq!(to_string.name, "TO_STRING");
    assert_eq!(to_string.implementations.len(), 20);
}

/// The base set's file for the tests of the overload check: it keeps the
/// names `keep` and has one overload `name` of `implementations`.
fn base_set_with_overload(keep: &str, name: &str, implementations: &str) -> BaseSet {
    BaseSet::from_toml(
        &format!(
            "name = \"x\"\nreferences = [\"r\"]\nedition = 2\n\
             extensible_concat = true\nextensible_compare = true\nkeep = [{keep}]\n\
             [[overload]]\nname = \"{name}\"\nimplementations = [{implementations}]\n"
        ),
        "x",
    )
    .unwrap()
}

/// Declares the overload of `base_set` beside the `iec61131-3-ed2` names and
/// checks it.
fn declare_and_check(base_set: &BaseSet) -> Result<(), ironplc_dsl::diagnostic::Diagnostic> {
    let (_, mut functions, _) =
        standard_environments(&options_with(BaseSetName::Iec61131_3Ed2), &[]).unwrap();
    super::overload::declare(base_set, &mut functions)?;
    super::overload::check("x", &functions)
}

/// An overload that names a function the base set does not have, mixes
/// input counts, lists two implementations of one input type, or has the
/// name of a function the base set has, fails.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_029)]
fn check_when_overload_breaks_a_rule_then_internal_error() {
    let fitting = base_set_with_overload(
        "\"ABS\"",
        "TO_TEXT",
        "\"INT_TO_STRING\", \"REAL_TO_STRING\"",
    );
    assert!(declare_and_check(&fitting).is_ok());

    for (name, implementations) in [
        ("TO_TEXT", "\"INT_TO_STRING\", \"NOPE_TO_STRING\""),
        ("TO_TEXT", "\"INT_TO_STRING\", \"SEL\""),
        ("TO_TEXT", "\"INT_TO_STRING\", \"INT_TO_REAL\""),
        ("ABS", "\"INT_TO_STRING\""),
    ] {
        let broken = base_set_with_overload("\"ABS\"", name, implementations);
        assert!(
            declare_and_check(&broken).is_err(),
            "{name}: {implementations}"
        );
    }
}

/// A program's own function is not one the base set has, so an overload
/// cannot name it.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_029)]
fn check_when_overload_names_program_function_then_internal_error() {
    use crate::function_environment::FunctionSignature;
    use ironplc_dsl::core::{FileId, SourceSpan};

    let (_, mut functions, _) =
        standard_environments(&options_with(BaseSetName::Iec61131_3Ed2), &[]).unwrap();
    let mut program_function = functions.get(&Id::from("INT_TO_STRING")).unwrap().clone();
    program_function.name = Id::from("MY_TO_STRING");
    program_function.span = SourceSpan::range(0, 1).with_file_id(&FileId::from_string("main.st"));
    functions
        .insert(FunctionSignature {
            builtin_function: None,
            ..program_function
        })
        .unwrap();
    let base_set = base_set_with_overload("\"ABS\"", "TO_TEXT", "\"MY_TO_STRING\"");
    super::overload::declare(&base_set, &mut functions).unwrap();
    assert!(super::overload::check("x", &functions).is_err());
}

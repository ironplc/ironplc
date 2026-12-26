//! Which variables a module lists, and what the manifest says of each.

use ironplc_oip::listing::{Dir, ListedVariable};
use ironplc_oip_module::encoding::Encoding;
use ironplc_oip_module::payload::Scope;
use ironplc_vm_variables::{VarSection, Variables};
use spec_test_macro::spec_test;

use crate::common::{compile, listing, BARE, LINE};

fn listed<'a>(variables: &'a [ListedVariable], name: &str) -> &'a ListedVariable {
    variables
        .iter()
        .find(|v| v.manifest_name == name)
        .unwrap_or_else(|| panic!("{name} is not listed"))
}

#[spec_test(REQ_OIP_oip_020)]
fn list_when_elementary_and_string_variables_then_lists_both() {
    let listing = listing(&compile(LINE));
    let names: Vec<&str> = listing
        .variables
        .iter()
        .map(|v| v.manifest_name.as_str())
        .collect();
    assert!(names.contains(&"Line.Speed"));
    assert!(names.contains(&"Line.Label"));
}

#[spec_test(REQ_OIP_oip_020)]
fn list_when_listed_then_instance_variables_then_globals_in_lookup_order() {
    let compiled = compile(LINE);
    let listing = listing(&compiled);
    let all = Variables::new(&compiled.container).unwrap();
    let elementary = |_: &&ironplc_vm_variables::Variable| true;
    let expected: Vec<(Scope, String)> = all
        .iter_in(0)
        .filter(elementary)
        .map(|v| (Scope::Instance(0), v.name().to_string()))
        .chain(
            all.iter()
                .filter(|v| v.section() == Some(VarSection::Global))
                .filter(elementary)
                .map(|v| (Scope::Global, v.name().to_string())),
        )
        .collect();
    let actual: Vec<(Scope, String)> = listing
        .variables
        .iter()
        .map(|v| (v.scope, v.name.clone()))
        .collect();
    assert_eq!(actual, expected);
}

#[spec_test(REQ_OIP_oip_015)]
fn list_when_configuration_then_task_table_instance_named_as_declared() {
    assert_eq!(listing(&compile(LINE)).instances, vec!["Line".to_string()]);
}

#[spec_test(REQ_OIP_oip_015)]
fn list_when_no_configuration_then_instance_named_after_program() {
    assert_eq!(listing(&compile(BARE)).instances, vec!["Main".to_string()]);
}

#[spec_test(REQ_OIP_oip_021)]
fn list_when_global_then_global_scope() {
    let listing = listing(&compile(LINE));
    assert_eq!(listed(&listing.variables, "Alarm").scope, Scope::Global);
    assert_eq!(
        listed(&listing.variables, "Line.Eye").scope,
        Scope::Instance(0)
    );
}

#[spec_test(REQ_OIP_oip_021)]
fn list_when_program_variable_then_qualified_by_instance() {
    let listing = listing(&compile(LINE));
    let eye = listed(&listing.variables, "Line.Eye");
    assert_eq!(eye.name, "Eye");
}

#[spec_test(REQ_OIP_oip_021)]
fn list_when_global_then_own_name() {
    let listing = listing(&compile(LINE));
    assert_eq!(listed(&listing.variables, "Alarm").name, "Alarm");
}

#[spec_test(REQ_OIP_oip_021)]
fn list_when_no_configuration_then_qualified_by_program_name() {
    let listing = listing(&compile(BARE));
    assert_eq!(listed(&listing.variables, "Main.a").name, "a");
}

#[spec_test(REQ_OIP_oip_022)]
fn list_when_variable_then_encoding_of_its_type() {
    let listing = listing(&compile(LINE));
    assert_eq!(
        listed(&listing.variables, "Line.Count").encoding,
        Encoding::Dint
    );
    assert_eq!(
        listed(&listing.variables, "Line.Speed").encoding,
        Encoding::Real
    );
}

#[spec_test(REQ_OIP_oip_023)]
fn list_when_variables_then_aligned_and_disjoint() {
    let listing = listing(&compile(LINE));
    let mut spans: Vec<(u32, u32)> = listing
        .variables
        .iter()
        .map(|v| {
            let size = v.encoding.size() as u32;
            let align = match v.encoding {
                Encoding::String { .. } | Encoding::WString { .. } => 2,
                _ => size,
            };
            assert_eq!(v.offset % align, 0, "{} is not aligned", v.manifest_name);
            (v.offset, v.offset + size)
        })
        .collect();
    spans.sort();
    for pair in spans.windows(2) {
        assert!(pair[0].1 <= pair[1].0, "{pair:?} overlap");
    }
}

#[spec_test(REQ_OIP_oip_024)]
fn list_when_input_or_output_section_then_dir() {
    let listing = listing(&compile(LINE));
    assert_eq!(listed(&listing.variables, "Line.Eye").dir, Some(Dir::In));
    assert_eq!(listed(&listing.variables, "Line.Run").dir, Some(Dir::Out));
    assert_eq!(listed(&listing.variables, "Line.Speed").dir, None);
}

#[spec_test(REQ_OIP_oip_024)]
fn list_when_located_then_dir_from_area() {
    let listing = listing(&compile(LINE));
    assert_eq!(listed(&listing.variables, "Line.Start").dir, Some(Dir::In));
    assert_eq!(listed(&listing.variables, "Line.Lamp").dir, Some(Dir::Out));
    assert_eq!(listed(&listing.variables, "Line.Marker").dir, None);
    assert_eq!(listed(&listing.variables, "Sensor").dir, Some(Dir::In));
}

#[spec_test(REQ_OIP_oip_025)]
fn list_when_located_then_address_as_written() {
    let listing = listing(&compile(LINE));
    assert_eq!(
        listed(&listing.variables, "Line.Start").address.as_deref(),
        Some("%IX0.3")
    );
    assert_eq!(
        listed(&listing.variables, "Sensor").address.as_deref(),
        Some("%IW4")
    );
    assert_eq!(listed(&listing.variables, "Line.Eye").address, None);
}

const STRINGS_AND_ENUM: &str = "
TYPE
  Colour : (Red, Green, Blue);
END_TYPE
PROGRAM Main
  VAR
    colour : Colour;
    narrow : STRING[10];
    wide : WSTRING[10];
  END_VAR
  colour := Blue;
END_PROGRAM
";

#[spec_test(REQ_OIP_oip_022)]
fn list_when_enumeration_then_enumerated_encoding() {
    let listing = listing(&compile(STRINGS_AND_ENUM));
    let colour = listed(&listing.variables, "Main.colour");
    assert_eq!(colour.encoding, Encoding::Enumerated);
    assert_eq!(colour.encoding.type_name(), "DINT");
}

#[spec_test(REQ_OIP_oip_028)]
fn list_when_strings_then_length_twice_capacity_and_capacity() {
    let listing = listing(&compile(STRINGS_AND_ENUM));
    assert_eq!(
        listed(&listing.variables, "Main.narrow").encoding,
        Encoding::String { length: 20 }
    );
    assert_eq!(
        listed(&listing.variables, "Main.wide").encoding,
        Encoding::WString { length: 10 }
    );
}

#[spec_test(REQ_OIP_oip_029)]
fn list_when_string_length_past_oip_limit_then_error() {
    let compiled = compile(
        "
PROGRAM Main
  VAR huge : STRING[20000]; END_VAR
END_PROGRAM
",
    );
    assert_eq!(
        ironplc_oip::listing::list(&compiled.program, &compiled.container),
        Err(ironplc_oip::listing::ListingError::StringTooLong {
            name: "Main.huge".into()
        })
    );
}

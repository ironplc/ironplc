//! Methods and properties CODESYS stores in a POU's `<addData>`.
//!
//! TC6 has no element for a method or a property. CODESYS exports each as a
//! vendor `<data>` block in the POU's `<addData>`, after the POU's body:
//!
//! ```xml
//! <addData>
//!   <data name="http://www.3s-software.com/plcopenxml/method" handleUnknown="implementation">
//!     <Method name="Add">
//!       <interface>
//!         <returnType><INT /></returnType>
//!         <inputVars>...</inputVars>
//!         <addData>
//!           <data name="http://www.3s-software.com/plcopenxml/accessmodifiers" handleUnknown="implementation">
//!             <AccessModifiers Private="true" />
//!           </data>
//!         </addData>
//!       </interface>
//!       <body><ST><xhtml xmlns="http://www.w3.org/1999/xhtml">Add := a + b;</xhtml></ST></body>
//!     </Method>
//!   </data>
//!   <data name="http://www.3s-software.com/plcopenxml/property" handleUnknown="implementation">
//!     <Property name="Value">
//!       <interface><returnType><INT /></returnType></interface>
//!       <GetAccessor><interface /><body>...</body></GetAccessor>
//!       <SetAccessor><interface /><body>...</body></SetAccessor>
//!     </Property>
//!   </data>
//! </addData>
//! ```
//!
//! A method's `<interface>` and `<body>` have the shape a POU's have, so
//! they are read by the same functions. Other `<data>` blocks (CODESYS also
//! exports `EXTENDS` and `IMPLEMENTS` this way) are not read here.
//!
//! CODESYS also copies each member's declaration as text into an
//! `<InterfaceAsPlainText>` element. That copy is the only place it writes
//! ABSTRACT, so it is read for that keyword alone:
//!
//! ```xml
//! <InterfaceAsPlainText>
//!   <xhtml xmlns="http://www.w3.org/1999/xhtml">METHOD PUBLIC ABSTRACT Area : REAL
//! </xhtml>
//! </InterfaceAsPlainText>
//! ```

use super::super::schema::{AccessModifier, PouMethod, PouProperty, PropertyAccessor};
use super::{parse_body, parse_interface, LocatedString};

const METHOD_DATA: &str = "http://www.3s-software.com/plcopenxml/method";
const PROPERTY_DATA: &str = "http://www.3s-software.com/plcopenxml/property";
const ACCESS_MODIFIERS_DATA: &str = "http://www.3s-software.com/plcopenxml/accessmodifiers";

/// Reads the methods and properties in a POU's `<addData>` node, in
/// document order.
pub(super) fn parse_pou_add_data(
    doc: &roxmltree::Document,
    node: roxmltree::Node,
    methods: &mut Vec<PouMethod>,
    properties: &mut Vec<PouProperty>,
) -> Result<(), String> {
    for data in elements(node, "data") {
        match data.attribute("name") {
            Some(METHOD_DATA) => {
                for method in elements(data, "Method") {
                    methods.push(parse_method(doc, method)?);
                }
            }
            Some(PROPERTY_DATA) => {
                for property in elements(data, "Property") {
                    properties.push(parse_property(doc, property)?);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn parse_method(doc: &roxmltree::Document, node: roxmltree::Node) -> Result<PouMethod, String> {
    let mut method = PouMethod {
        name: LocatedString::from_node(node, "name"),
        interface: None,
        access: None,
        is_abstract: false,
        body: None,
        range: node.range(),
    };
    for child in node.children().filter(|n| n.is_element()) {
        match child.tag_name().name() {
            "interface" => {
                method.interface = Some(parse_interface(child)?);
                method.access = access_modifier(child);
            }
            "body" => method.body = Some(parse_body(doc, child)?),
            "InterfaceAsPlainText" => method.is_abstract = declares_abstract(child, "METHOD"),
            _ => {}
        }
    }
    Ok(method)
}

/// The access modifier in an interface's `<addData>`, if CODESYS wrote one.
fn access_modifier(interface: roxmltree::Node) -> Option<AccessModifier> {
    const MODIFIERS: [(&str, AccessModifier); 4] = [
        ("Public", AccessModifier::Public),
        ("Private", AccessModifier::Private),
        ("Protected", AccessModifier::Protected),
        ("Internal", AccessModifier::Internal),
    ];
    elements(interface, "addData")
        .flat_map(|add_data| elements(add_data, "data"))
        .filter(|data| data.attribute("name") == Some(ACCESS_MODIFIERS_DATA))
        .flat_map(|data| elements(data, "AccessModifiers"))
        .find_map(|modifiers| {
            MODIFIERS
                .iter()
                .find(|(attribute, _)| modifiers.attribute(*attribute) == Some("true"))
                .map(|(_, modifier)| *modifier)
        })
}

/// Whether the declaration in an `<InterfaceAsPlainText>` node says
/// ABSTRACT: its header line starts with `keyword` (`METHOD` or `PROPERTY`),
/// and ABSTRACT is one of the qualifiers before the type, as in
/// `METHOD PUBLIC ABSTRACT Area : REAL`. Lines before the header, such as
/// pragmas and comments, are skipped, and so is a comment after it.
fn declares_abstract(plain_text: roxmltree::Node, keyword: &str) -> bool {
    let text: String = plain_text
        .descendants()
        .filter(|n| n.is_text())
        .filter_map(|n| n.text())
        .collect();
    let Some(mut words) = text.lines().map(str::split_whitespace).find(|words| {
        words
            .clone()
            .next()
            .is_some_and(|first| first.eq_ignore_ascii_case(keyword))
    }) else {
        return false;
    };
    words.next();
    words
        .take_while(|word| !word.starts_with([':', '/', '(']))
        .any(|word| word.eq_ignore_ascii_case("ABSTRACT"))
}

fn parse_property(doc: &roxmltree::Document, node: roxmltree::Node) -> Result<PouProperty, String> {
    let mut property = PouProperty {
        name: LocatedString::from_node(node, "name"),
        interface: None,
        get: None,
        set: None,
        is_abstract: false,
        range: node.range(),
    };
    for child in node.children().filter(|n| n.is_element()) {
        match child.tag_name().name() {
            "interface" => property.interface = Some(parse_interface(child)?),
            "GetAccessor" => property.get = Some(parse_accessor(doc, child)?),
            "SetAccessor" => property.set = Some(parse_accessor(doc, child)?),
            "InterfaceAsPlainText" => {
                property.is_abstract = declares_abstract(child, "PROPERTY");
            }
            _ => {}
        }
    }
    Ok(property)
}

fn parse_accessor(
    doc: &roxmltree::Document,
    node: roxmltree::Node,
) -> Result<PropertyAccessor, String> {
    let mut accessor = PropertyAccessor {
        interface: None,
        body: None,
        range: node.range(),
    };
    for child in node.children().filter(|n| n.is_element()) {
        match child.tag_name().name() {
            "interface" => accessor.interface = Some(parse_interface(child)?),
            "body" => accessor.body = Some(parse_body(doc, child)?),
            _ => {}
        }
    }
    Ok(accessor)
}

/// The child elements of `node` named `name`.
fn elements<'a, 'input>(
    node: roxmltree::Node<'a, 'input>,
    name: &'static str,
) -> impl Iterator<Item = roxmltree::Node<'a, 'input>> {
    node.children()
        .filter(move |n| n.is_element() && n.tag_name().name() == name)
}

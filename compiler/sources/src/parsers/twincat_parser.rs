//! TwinCAT XML parser implementation
//!
//! This module parses TwinCAT 3 (Beckhoff) XML files (.TcPOU, .TcGVL, .TcDUT,
//! .TcIO, .TcTTO) into IronPLC's DSL. Each file's `<TcPlcObject>` root holds
//! one object, and the kind of that object decides how it is read: see
//! `st_object` for the objects whose content is Structured Text, and `task`
//! for a task file's task.

use ironplc_dsl::{
    common::Library,
    core::FileId,
    diagnostic::{Diagnostic, Label},
};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;
use log::debug;

mod st_object;
mod task;

pub(crate) use task::RESOURCE_TYPE;

/// Parse TwinCAT XML files into an IronPLC Library
///
/// # Errors
///
/// Returns a `Diagnostic` if:
/// - The XML is malformed (P0006)
/// - The XML doesn't have valid TwinCAT structure (P0009)
/// - A non-ST implementation language is used (P9003)
pub fn parse(
    content: &str,
    file_id: &FileId,
    compiler_options: &CompilerOptions,
) -> Result<Library, Diagnostic> {
    debug!("Parsing TwinCAT XML file: {}", file_id);

    let doc = roxmltree::Document::parse(content).map_err(|e| {
        Diagnostic::problem(
            Problem::XmlMalformed,
            Label::file(file_id.clone(), format!("XML parse error: {e}")),
        )
    })?;

    let root = doc.root_element();
    if root.tag_name().name() != "TcPlcObject" {
        return Err(Diagnostic::problem(
            Problem::TwinCatMalformed,
            Label::file(
                file_id.clone(),
                format!(
                    "Expected root element 'TcPlcObject', found '{}'",
                    root.tag_name().name()
                ),
            ),
        ));
    }

    // Find the POU, GVL, DUT, Itf (interface) or Task child element. Itf
    // holds a Beckhoff TwinCAT INTERFACE declaration — a separate object
    // type from POU, stored in its own .TcIO file (see
    // specs/design/beckhoff-twincat-dialect.md §1.3). Task is a task file's
    // (.TcTTO) one task (see specs/design/twincat-task-files.md).
    let object = root
        .children()
        .find(|n| {
            n.is_element() && matches!(n.tag_name().name(), "POU" | "GVL" | "DUT" | "Itf" | "Task")
        })
        .ok_or_else(|| {
            Diagnostic::problem(
                Problem::TwinCatMalformed,
                Label::file(
                    file_id.clone(),
                    "TcPlcObject must contain a POU, GVL, DUT, Itf, or Task element".to_string(),
                ),
            )
        })?;

    debug!("Found TwinCAT {} object", object.tag_name().name());

    match object.tag_name().name() {
        "Task" => task::parse(&object, file_id),
        _ => st_object::parse(&object, file_id, compiler_options),
    }
}

fn find_child_element<'a>(
    parent: &'a roxmltree::Node,
    name: &str,
) -> Option<roxmltree::Node<'a, 'a>> {
    parent
        .children()
        .find(|n| n.is_element() && n.tag_name().name() == name)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod property_tests;

#[cfg(test)]
mod interface_tests;

#[cfg(test)]
mod gvl_tests;

#[cfg(test)]
mod member_order_tests;

#[cfg(test)]
mod program_member_tests;

#[cfg(test)]
mod position_tests;

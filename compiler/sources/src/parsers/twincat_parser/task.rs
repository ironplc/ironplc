//! Reading a TwinCAT task file (`.TcTTO`): one `<Task>` element, which says
//! how often a task runs, at what priority, and which programs it calls.
//!
//! A task file holds no Structured Text. It reads as a configuration of its
//! own, named after the task, with one resource that holds the task and an
//! instance of each program it calls. A project's task files are later
//! gathered into one configuration named after the project (see
//! `crate::task_configuration`).
//!
//! See `specs/design/twincat-task-files.md`.

use std::ops::Range;

use ironplc_dsl::{
    common::{Library, LibraryElementKind},
    configuration::{
        ConfigurationDeclaration, ProgramConfiguration, ResourceDeclaration, TaskConfiguration,
    },
    core::{FileId, Id, SourceSpan},
    diagnostic::{Diagnostic, Label},
    time::DurationLiteral,
};
use ironplc_problems::Problem;
use time::Duration;

/// The resource type a TwinCAT project's resource runs on.
pub(crate) const RESOURCE_TYPE: &str = "PLC";

/// The attributes of `<Task>` that carry no meaning for when or whether the
/// task runs (REQ-TTF-sources-006).
const IGNORED_ATTRIBUTES: [&str; 1] = ["Id"];

/// The children of `<Task>` that identify TwinCAT's own objects and carry no
/// meaning for when or whether the task runs (REQ-TTF-sources-006).
const IGNORED_ELEMENTS: [&str; 6] = [
    "TaskFBGuid",
    "Fb_init",
    "Fb_exit",
    "CycleUpdate",
    "PostCycleUpdate",
    "ObjectProperties",
];

/// Parse a `<Task>` element into a library holding one configuration.
pub(super) fn parse(task: &roxmltree::Node, file_id: &FileId) -> Result<Library, Diagnostic> {
    let reader = Reader { file_id };

    let name = task.attribute_node("Name").ok_or_else(|| {
        reader.malformed_in_file("Task element is missing required 'Name' attribute")
    })?;
    let name = Id::from(name.value()).with_position(reader.span(name.range_value()));
    for attribute in task.attributes() {
        if attribute.name() != "Name" && !IGNORED_ATTRIBUTES.contains(&attribute.name()) {
            return Err(reader.malformed(
                attribute.range(),
                format!(
                    "Task has attribute '{}', which is not supported",
                    attribute.name()
                ),
            ));
        }
    }

    let mut cycle_time = None;
    let mut priority = None;
    let mut calls = Vec::new();
    for child in task.children().filter(|n| n.is_element()) {
        match child.tag_name().name() {
            "CycleTime" => {
                reader.only_once(&child, cycle_time.is_some())?;
                cycle_time = Some(reader.cycle_time(&child)?);
            }
            "Priority" => {
                reader.only_once(&child, priority.is_some())?;
                priority = Some(reader.priority(&child)?);
            }
            "PouCall" => calls.push(reader.pou_call(&child)?),
            ignored if IGNORED_ELEMENTS.contains(&ignored) => {}
            other => {
                return Err(reader.malformed(
                    child.range(),
                    format!("Task has element '{other}', which is not supported"),
                ))
            }
        }
    }
    let interval = cycle_time.ok_or_else(|| {
        reader.malformed_in_file(&format!(
            "Task '{name}' is missing required 'CycleTime' element"
        ))
    })?;
    let priority = priority.ok_or_else(|| {
        reader.malformed_in_file(&format!(
            "Task '{name}' is missing required 'Priority' element"
        ))
    })?;

    let programs = calls
        .into_iter()
        .map(|program| ProgramConfiguration {
            name: program.clone(),
            storage: None,
            task_name: Some(name.clone()),
            type_name: program,
            fb_tasks: vec![],
            sources: vec![],
            sinks: vec![],
        })
        .collect();

    let resource = ResourceDeclaration {
        name: name.clone(),
        resource: Id::from(RESOURCE_TYPE).with_position(name.span.clone()),
        global_vars: vec![],
        tasks: vec![TaskConfiguration {
            name: name.clone(),
            priority,
            interval: Some(interval),
            single: None,
        }],
        programs,
    };

    Ok(Library {
        elements: vec![LibraryElementKind::ConfigurationDeclaration(
            ConfigurationDeclaration {
                name,
                global_var: vec![],
                resource_decl: vec![resource],
                fb_inits: vec![],
                located_var_inits: vec![],
            },
        )],
    })
}

/// Reads the parts of one task file, labelling what it reports in that file.
struct Reader<'a> {
    file_id: &'a FileId,
}

impl Reader<'_> {
    /// `<CycleTime>`: the interval, in microseconds (REQ-TTF-sources-003).
    fn cycle_time(&self, element: &roxmltree::Node) -> Result<DurationLiteral, Diagnostic> {
        let (text, range) = self.text(element)?;
        let microseconds = parse_decimal::<u64>(text)
            .and_then(|value| i64::try_from(value).ok())
            .ok_or_else(|| {
                self.malformed(
                    range.clone(),
                    format!("CycleTime '{text}' is not a whole number of microseconds"),
                )
            })?;
        Ok(DurationLiteral::new(
            self.span(range),
            Duration::microseconds(microseconds),
        ))
    }

    /// `<Priority>`: the priority, unchanged (REQ-TTF-sources-004).
    fn priority(&self, element: &roxmltree::Node) -> Result<u32, Diagnostic> {
        let (text, range) = self.text(element)?;
        parse_decimal::<u32>(text).ok_or_else(|| {
            self.malformed(
                range,
                format!(
                    "Priority '{text}' is not a whole number from 0 to {}",
                    u32::MAX
                ),
            )
        })
    }

    /// `<PouCall>`: the program it names in its `<Name>`
    /// (REQ-TTF-sources-005).
    fn pou_call(&self, element: &roxmltree::Node) -> Result<Id, Diagnostic> {
        let mut name = None;
        for child in element.children().filter(|n| n.is_element()) {
            match child.tag_name().name() {
                "Name" => {
                    self.only_once(&child, name.is_some())?;
                    let (text, range) = self.text(&child)?;
                    name = Some(Id::from(text).with_position(self.span(range)));
                }
                other => {
                    return Err(self.malformed(
                        child.range(),
                        format!("PouCall has element '{other}', which is not supported"),
                    ))
                }
            }
        }
        name.ok_or_else(|| {
            self.malformed(
                element.range(),
                "PouCall is missing required 'Name' element".to_string(),
            )
        })
    }

    /// Reports a second `element` where the task holds only one.
    fn only_once(&self, element: &roxmltree::Node, seen: bool) -> Result<(), Diagnostic> {
        if seen {
            return Err(self.malformed(
                element.range(),
                format!(
                    "Task has more than one '{}' element",
                    element.tag_name().name()
                ),
            ));
        }
        Ok(())
    }

    /// The text of `element`, without surrounding whitespace, and where that
    /// text is in the file. An element with no text is malformed.
    fn text<'n>(
        &self,
        element: &roxmltree::Node<'n, '_>,
    ) -> Result<(&'n str, Range<usize>), Diagnostic> {
        let empty = || {
            self.malformed(
                element.range(),
                format!("'{}' element has no value", element.tag_name().name()),
            )
        };
        let node = element.children().find(|n| n.is_text()).ok_or_else(empty)?;
        let raw = node.text().unwrap_or("");
        let text = raw.trim();
        if text.is_empty() {
            return Err(empty());
        }
        let start = node.range().start + (raw.len() - raw.trim_start().len());
        Ok((text, start..start + text.len()))
    }

    fn span(&self, range: Range<usize>) -> SourceSpan {
        SourceSpan {
            start: range.start,
            end: range.end,
            file_id: self.file_id.clone(),
        }
    }

    fn malformed(&self, range: Range<usize>, message: String) -> Diagnostic {
        Diagnostic::problem(
            Problem::TwinCatMalformed,
            Label::span(self.span(range), message),
        )
    }

    fn malformed_in_file(&self, message: &str) -> Diagnostic {
        Diagnostic::problem(
            Problem::TwinCatMalformed,
            Label::file(self.file_id.clone(), message.to_string()),
        )
    }
}

/// A decimal number of ASCII digits only: no sign, no spaces inside.
fn parse_decimal<T: std::str::FromStr>(text: &str) -> Option<T> {
    if text.bytes().all(|b| b.is_ascii_digit()) {
        text.parse().ok()
    } else {
        None
    }
}

#[cfg(test)]
mod tests;

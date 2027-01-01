//! The messages a program logs, read from the message buffer a library keeps
//! in the program's own memory (`specs/design/ironplcc-test.md`, "The
//! Message Buffer").
//!
//! The buffer is a ring: global arrays that hold the latest messages, and a
//! count of all of them. Nothing here names the library or the vendor whose
//! function logs.

use std::fmt::{self, Write as _};

use ironplc_vm::VariableView;
use ironplc_vm_variables::{AccessError, Value, Variable, Variables};

/// How many messages the buffer holds.
const CAPACITY: u32 = 128;

const COUNT: &str = "__LOG_COUNT";
const SEVERITY: &str = "__LOG_SEVERITY";
const TEXT: &str = "__LOG_TEXT";
const ARGUMENT: &str = "__LOG_ARGUMENT";

/// The mark in a message's text that its argument replaces.
const ARGUMENT_MARK: &str = "%s";

/// One message a program logged. Its [`Display`](fmt::Display) form is
/// the line that is printed for it, without the line break.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogMessage {
    severity: String,
    text: String,
}

impl fmt::Display for LogMessage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] ", self.severity)?;
        for character in self.text.chars() {
            match character {
                '\t' => f.write_char(character)?,
                // A line break would split the message over two lines, and
                // another control character could drive the terminal.
                _ if character.is_control() => write!(f, "{}", character.escape_default())?,
                _ => f.write_char(character)?,
            }
        }
        Ok(())
    }
}

/// The messages a program logged since the last read.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct NewMessages {
    /// How many messages the buffer no longer holds, all older than
    /// `messages`.
    pub lost: u32,
    /// The messages, in the order the program logged them.
    pub messages: Vec<LogMessage>,
}

/// Reads the messages a program logs, each one once.
pub struct LogReader {
    /// `None` for a program with no message buffer, which logs nothing.
    buffer: Option<Buffer>,
    /// The count as of the last read.
    seen: u32,
}

/// The variables of the message buffer.
struct Buffer {
    count: Variable,
    severity: Variable,
    text: Variable,
    argument: Variable,
}

impl LogReader {
    /// A reader of the messages of the program whose variables are
    /// `variables`, of which none is read yet.
    pub fn new(variables: &Variables) -> Self {
        let find = |name| variables.find(name).ok();
        let buffer = find(COUNT)
            .zip(find(SEVERITY))
            .zip(find(TEXT))
            .zip(find(ARGUMENT))
            .map(|(((count, severity), text), argument)| Buffer {
                count,
                severity,
                text,
                argument,
            });
        LogReader { buffer, seen: 0 }
    }

    /// The messages logged since the last read, from a VM in any state.
    pub fn read_new(&mut self, vm: &impl VariableView) -> Result<NewMessages, AccessError> {
        let Some(buffer) = &self.buffer else {
            return Ok(NewMessages::default());
        };
        let count = buffer.count(vm)?;
        // The count wraps, as the program's own addition does.
        let logged = count.wrapping_sub(self.seen);
        let held = logged.min(CAPACITY);
        let messages = (0..held)
            .map(|n| buffer.message(vm, count.wrapping_sub(held).wrapping_add(n) % CAPACITY))
            .collect::<Result<_, _>>()?;
        self.seen = count;
        Ok(NewMessages {
            lost: logged - held,
            messages,
        })
    }
}

impl Buffer {
    /// How many messages the program has logged, modulo 2^32.
    fn count(&self, vm: &impl VariableView) -> Result<u32, AccessError> {
        match self.count.read(vm)? {
            Value::Int(count) => u32::try_from(count).ok(),
            _ => None,
        }
        .ok_or_else(|| AccessError::Unsupported {
            variable: self.count.name().to_string(),
            declared_type: self.count.type_name().to_string(),
        })
    }

    /// The message at `index` of the buffer, with its argument in place of
    /// the first mark.
    fn message(&self, vm: &impl VariableView, index: u32) -> Result<LogMessage, AccessError> {
        let argument = self.argument.read_string_element(vm, index)?;
        let text = self.text.read_string_element(vm, index)?;
        Ok(LogMessage {
            severity: self.severity.read_string_element(vm, index)?,
            text: text.replacen(ARGUMENT_MARK, &argument, 1),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> String {
        LogMessage {
            severity: "hint".to_string(),
            text: text.to_string(),
        }
        .to_string()
    }

    #[test]
    fn display_when_plain_text_then_severity_and_text() {
        assert_eq!(line("| Tests: 3\t\u{e9}"), "[hint] | Tests: 3\t\u{e9}");
    }

    #[test]
    fn display_when_control_characters_then_escaped_on_one_line() {
        assert_eq!(line("a\r\nb\u{1b}[31m"), "[hint] a\\r\\nb\\u{1b}[31m");
    }
}

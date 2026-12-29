//! Reading and writing the variables of a program running in the IronPLC VM,
//! by value.
//!
//! A caller finds a variable by name, then reads a [`Value`] from it or writes
//! one to it:
//!
//! ```ignore
//! let vars = Variables::new(&container)?;
//! let cmd = vars.find("cmd")?;        // STRING[10]
//! cmd.write(&mut running, &Value::String("START".into()))?;
//! running.run_round(uptime, &mut clock)?;
//! let state = vars.find("state")?.read(&running)?;
//! ```
//!
//! How each value is stored (slots, data-region offsets, string headers, the
//! debug section's sub-tables) stays private to IronPLC, so it can change
//! without breaking a caller. Every IronPLC surface that reads or writes a
//! variable's value goes through this crate.
//!
//! A [`History`] records what the variables hold at the end of each scan, and
//! answers what changed over the last ones.
//!
//! See `specs/design/vm-variable-access.md` (`REQ-VA-vm-variables-*`) and
//! `specs/design/variable-history.md`.

mod chart_number;
mod error;
mod history;
mod string_contents;
mod variable;
mod variables;

pub use chart_number::ChartNumber;
pub use error::{AccessError, ReadOnlyReason};
pub use history::{CurrentValue, History, Point, RecordedScan, ScanNumber};
pub use ironplc_container::debug_format::{RenderedValue, Value, ValueType};
/// The `time` crate, whose types the date and time-of-day values are.
pub use time;
pub use variable::{VarSection, Variable};
pub use variables::Variables;

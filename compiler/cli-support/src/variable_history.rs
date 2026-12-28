//! The recent history of a program's variables, as the servers that run
//! programs for VS Code give it (`specs/design/variable-history.md` §3).
//!
//! The language server and the debug server each keep a [`ProgramHistory`] of
//! the program they run. Its answers have the same bodies from both, so the
//! extension has one client.

use std::num::NonZeroUsize;
use std::time::Duration;

use ironplc_container::Container;
use ironplc_vm::VariableView;
use ironplc_vm_variables::{
    AccessError, ChartNumber, History, Point, RecordedScan, ScanNumber, ValueType, Variable,
    Variables,
};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Identifies one history among all that a server has started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct HistoryId(u64);

impl HistoryId {
    /// The identifier of the history a server starts after this one.
    pub fn next(self) -> Self {
        HistoryId(self.0 + 1)
    }
}

/// The history a server keeps of the program it runs.
pub struct ProgramHistory {
    id: HistoryId,
    variables: Variables,
    history: History,
}

impl ProgramHistory {
    /// A history of the program in `container`, which starts with the initial
    /// values that `vm` holds, as scan 0.
    ///
    /// [`AccessError::NoDebugSection`] for a container without a debug
    /// section, whose variables have no names.
    pub fn new(
        id: HistoryId,
        container: &Container,
        vm: &impl VariableView,
    ) -> Result<Self, AccessError> {
        let mut history = History::new(container, History::DEFAULT_SCANS)?;
        history.record(vm, ScanNumber::INITIAL_VALUES, Duration::ZERO);
        Ok(ProgramHistory {
            id,
            variables: Variables::new(container)?,
            history,
        })
    }

    /// Records the values `vm` holds as those at the end of `scan`, which ran
    /// at `program_time`. A scan recorded before is left out.
    pub fn record(&mut self, vm: &impl VariableView, scan: ScanNumber, program_time: Duration) {
        self.history.record(vm, scan, program_time);
    }

    /// The answer to `ironplc/variableList`.
    pub fn list(&self) -> VariableList {
        VariableList {
            history_id: self.id,
            capacity: self.history.capacity(),
            variables: self.variables.iter().map(ListedVariable::new).collect(),
        }
    }

    /// The answer to `ironplc/variableHistory`. `vm` holds the current values.
    ///
    /// A name that [`list`](Self::list) does not have is left out.
    pub fn recent(
        &self,
        vm: &impl VariableView,
        arguments: &VariableHistoryArguments,
    ) -> VariableHistory {
        let after = arguments.after;
        VariableHistory {
            history_id: self.id,
            first_scan: self
                .history
                .scans(None)
                .next()
                .map_or(ScanNumber::INITIAL_VALUES, |oldest| oldest.scan),
            scans: self.history.scans(after).map(ScanAndTime::new).collect(),
            variables: arguments
                .evaluate_names
                .iter()
                .filter_map(|name| self.variables.find(name).ok())
                .map(|variable| self.recent_of(&variable, vm, after))
                .collect(),
        }
    }

    fn recent_of(
        &self,
        variable: &Variable,
        vm: &impl VariableView,
        after: Option<ScanNumber>,
    ) -> RecentValues {
        let current = self.history.current(variable, vm);
        let points = self.history.changes(variable, after);
        RecentValues {
            evaluate_name: variable.name().to_string(),
            value: current.text,
            points: points.map(ChartPoint::from).collect(),
            current: current.number,
        }
    }
}

/// The answer to `ironplc/variableList`: the variables a program has.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VariableList {
    history_id: HistoryId,
    /// The most scans the history keeps.
    capacity: NonZeroUsize,
    variables: Vec<ListedVariable>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ListedVariable {
    /// Identifies the variable in every message.
    evaluate_name: String,
    /// What the display shows.
    name: String,
    type_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    chart: Option<Chart>,
}

impl ListedVariable {
    fn new(variable: &Variable) -> Self {
        ListedVariable {
            evaluate_name: variable.name().to_string(),
            name: variable.name().to_string(),
            type_name: variable.type_name().to_string(),
            chart: variable.value_type().map(Chart::of),
        }
    }
}

/// How a chart connects the points of a variable.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
enum Chart {
    /// The values have nothing between them.
    Stepped,
    Line,
}

impl Chart {
    fn of(value_type: ValueType) -> Self {
        match value_type {
            ValueType::Bool
            | ValueType::Enumerated
            | ValueType::String { .. }
            | ValueType::WString { .. } => Chart::Stepped,
            _ => Chart::Line,
        }
    }
}

/// The arguments of `ironplc/variableHistory`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VariableHistoryArguments {
    evaluate_names: Vec<String>,
    /// The last scan the client already has, or `None` for every scan.
    #[serde(default, deserialize_with = "read_scan")]
    after: Option<ScanNumber>,
}

/// The answer to `ironplc/variableHistory`: the scans after the last one the
/// client has, and what changed in them.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VariableHistory {
    history_id: HistoryId,
    /// The oldest recorded scan. The client drops what is older.
    #[serde(serialize_with = "write_scan")]
    first_scan: ScanNumber,
    scans: Vec<ScanAndTime>,
    variables: Vec<RecentValues>,
}

/// A recorded scan and the program time it ran at, in milliseconds.
#[derive(Debug, Serialize)]
struct ScanAndTime(#[serde(serialize_with = "write_scan")] ScanNumber, f64);

impl ScanAndTime {
    fn new(recorded: RecordedScan) -> Self {
        let milliseconds = recorded.program_time.as_nanos() as f64 / 1e6;
        ScanAndTime(recorded.scan, milliseconds)
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RecentValues {
    evaluate_name: String,
    /// The text of the current value.
    value: String,
    points: Vec<ChartPoint>,
    /// The number of the current value.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "write_number"
    )]
    current: Option<ChartNumber>,
}

#[derive(Debug, Serialize)]
struct ChartPoint {
    #[serde(serialize_with = "write_scan")]
    scan: ScanNumber,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "write_number"
    )]
    number: Option<ChartNumber>,
    text: String,
}

impl From<Point> for ChartPoint {
    fn from(point: Point) -> Self {
        ChartPoint {
            scan: point.scan,
            number: point.number,
            text: point.text,
        }
    }
}

fn write_scan<S: Serializer>(scan: &ScanNumber, serializer: S) -> Result<S::Ok, S::Error> {
    scan.raw().serialize(serializer)
}

fn read_scan<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<ScanNumber>, D::Error> {
    Ok(Option::deserialize(deserializer)?.map(ScanNumber::new))
}

fn write_number<S: Serializer>(
    number: &Option<ChartNumber>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    number.map(ChartNumber::get).serialize(serializer)
}

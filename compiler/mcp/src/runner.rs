//! VM execution helper for the `run` MCP tool.
//!
//! This module owns everything that touches the IronPLC VM: it builds the
//! symbol map from a freshly-compiled container, reads variables through
//! `ironplc-vm-variables` and encodes their values as JSON (REQ-TOL-mcp-043),
//! and drives the execution loop under the resource limits specified in the
//! design doc (REQ-ARC-mcp-030..035).
//!
//! The module is deliberately independent of the MCP transport so that the
//! unit tests can exercise it without spawning a JSON-RPC client.
//!
//! `max_fuel` is the VM's own fuel (`specs/design/vm-instruction-budget.md`):
//! set once per invocation, spent by every taken jump and call, and checked by
//! the VM at each one, so it also ends a round that never finishes.

use std::collections::HashMap;
use std::time::Duration;

use ironplc_analyzer::symbol_environment::ScopeKind;
use ironplc_analyzer::SemanticContext;
use ironplc_cli_support::clock::InstantClock;
use ironplc_container::debug_format::temporal_literal;
use ironplc_container::debug_section::{DebugSection, VarNameEntry};
use ironplc_container::Container;
use ironplc_vm::error::Trap;
use ironplc_vm::{resolve_cycle_time, VariableView, Vm, VmBuffers};
use ironplc_vm_variables::{self as variables, ValueType, Variable, Variables};
use serde_json::Value;

use crate::cache::{CachedContainer, ResolvedVar, VariableSymbolMap};

/// Resource limits enforced on a single `run` invocation.
/// Defaults mirror REQ-ARC-mcp-030.
#[derive(Clone, Copy, Debug)]
pub struct EffectiveLimits {
    pub max_duration_ms: u64,
    pub max_fuel: u64,
    pub max_wall_clock_ms: u64,
    pub max_samples: usize,
    pub max_variables_per_run: usize,
}

impl EffectiveLimits {
    /// Server defaults (REQ-ARC-mcp-030).
    pub const DEFAULTS: Self = Self {
        max_duration_ms: 60_000,
        max_fuel: 5_000_000,
        max_wall_clock_ms: 5_000,
        max_samples: 1_000,
        max_variables_per_run: 64,
    };
}

/// Builds the `VariableSymbolMap` that the `run` tool uses to resolve
/// fully-qualified variable names (REQ-ARC-mcp-020, REQ-ARC-mcp-070).
///
/// The container's debug section lists the variables, keyed by bare
/// variable name. The analyzer's `SemanticContext` owns the scope
/// information needed to build qualified names. This function joins the
/// two: for each program in the context, walk its variables and pair each
/// one with the matching debug entry, emitting a `Main.Counter`-style
/// canonical name. Globals get a bare canonical name.
pub fn build_symbol_map(context: &SemanticContext, container: &Container) -> VariableSymbolMap {
    let mut map = VariableSymbolMap::new();
    let Some(debug) = container.debug_section.as_ref() else {
        return map;
    };

    let bare_index = index_debug_entries_by_name(debug);

    // Program-scoped variables: qualify as `<program>.<var>`.
    for (program_name, _) in context.symbols().get_programs() {
        let program = program_name.original().to_string();
        let scope = ScopeKind::Named((*program_name).clone().into());
        for (var_name, info) in context.symbols().get_variables_in_scope(&scope) {
            let bare = var_name.original().as_str();
            let Some(entries) = bare_index.get(bare) else {
                continue;
            };
            // Today every debug entry uses GLOBAL_SCOPE (see
            // codegen::layout), so a bare-name collision across two
            // programs is resolved at lookup time via ambiguity detection.
            // Pick the first matching entry — each program's qualified name
            // is still registered, so `Main.x` and `Other.x` are both
            // queryable even if the debug entries are indistinguishable.
            let entry = entries[0];
            map.insert(ResolvedVar {
                var_section: entry.var_section,
                address: info.address_text(),
                program: Some(program.clone()),
                canonical_name: format!("{}.{}", program, bare),
            });
        }
    }

    // Global variables: canonical name is the bare name.
    for (var_name, info) in context.symbols().get_variables_in_scope(&ScopeKind::Global) {
        let bare = var_name.original().as_str();
        let Some(entries) = bare_index.get(bare) else {
            continue;
        };
        let entry = entries[0];
        map.insert(ResolvedVar {
            var_section: entry.var_section,
            address: info.address_text(),
            program: None,
            canonical_name: bare.to_string(),
        });
    }

    map
}

fn index_debug_entries_by_name(debug: &DebugSection) -> HashMap<&str, Vec<&VarNameEntry>> {
    let mut by_bare: HashMap<&str, Vec<&VarNameEntry>> = HashMap::new();
    for entry in &debug.var_names {
        by_bare.entry(entry.name.as_str()).or_default().push(entry);
    }
    by_bare
}

/// The variables of a trace set, found once before the run, each with the
/// name the trace reports it under. A variable the container does not list
/// is `None` and reads as `null`.
fn find_traced(
    container: &Container,
    trace_set: &[ResolvedVar],
) -> Vec<(String, Option<Variable>)> {
    let variables = Variables::new(container).ok();
    trace_set
        .iter()
        .map(|v| {
            let variable = variables
                .as_ref()
                .and_then(|variables| variables.find(v.declared_name()).ok());
            (v.canonical_name.clone(), variable)
        })
        .collect()
}

/// The value of each traced variable in `vm`, as JSON.
fn read_traced(
    traced: &[(String, Option<Variable>)],
    vm: &impl VariableView,
) -> Vec<(String, Value)> {
    traced
        .iter()
        .map(|(name, variable)| {
            let value = variable
                .as_ref()
                .and_then(|variable| {
                    let value = variable.read(vm).ok()?;
                    Some(json_value(
                        variable.value_type()?,
                        variable.type_name(),
                        value,
                    ))
                })
                .unwrap_or(Value::Null);
            (name.clone(), value)
        })
        .collect()
}

/// Encodes `value`, read from a variable of `value_type` whose declared type
/// is named `type_name`, as REQ-TOL-mcp-043 gives it.
///
/// A 64-bit integer or bit string is a decimal string, to keep its precision;
/// a duration, date or time of day is its IEC literal; a member of a named
/// enumeration is `TYPE.MEMBER` and of an inline one, which has no type name,
/// the bare `MEMBER`. The names are upper case, as the container records
/// them. A value with no encoding yet is `null`.
pub fn json_value(value_type: ValueType, type_name: &str, value: variables::Value) -> Value {
    use variables::Value as V;
    match value {
        V::Bool(b) => Value::Bool(b),
        V::Int(i) if matches!(value_type, ValueType::Lint | ValueType::Ulint) => {
            Value::String(i.to_string())
        }
        V::Int(i) => i64::try_from(i)
            .map(Value::from)
            .or_else(|_| u64::try_from(i).map(Value::from))
            .unwrap_or_else(|_| Value::String(i.to_string())),
        V::Bits(bits) if value_type == ValueType::Lword => Value::String(bits.to_string()),
        V::Bits(bits) => Value::from(bits),
        V::Real(r) => finite_or_special(r),
        V::String(text) => Value::String(text),
        // An inline enumeration's debug name starts with a parenthesis, which
        // no declared type's can (REQ-EN-codegen-092).
        V::Enumerated(member) if type_name.starts_with('(') => Value::String(member),
        V::Enumerated(member) => Value::String(format!("{type_name}.{member}")),
        other => temporal_literal(value_type, &other)
            .map(Value::String)
            .unwrap_or(Value::Null),
    }
}

fn finite_or_special(v: f64) -> Value {
    if v.is_nan() {
        Value::String("NaN".into())
    } else if v.is_infinite() && v.is_sign_positive() {
        Value::String("Infinity".into())
    } else if v.is_infinite() {
        Value::String("-Infinity".into())
    } else {
        serde_json::Number::from_f64(v)
            .map(Value::Number)
            .unwrap_or(Value::Null)
    }
}

/// A trace sample emitted by the inner execution loop.
#[derive(Clone, Debug)]
pub struct TraceSample {
    pub time_ms: u64,
    pub task: String,
    /// `(canonical_name, value)` in the order the trace set was supplied.
    pub variables: Vec<(String, Value)>,
}

/// Outcome of executing a compiled container.
#[derive(Debug)]
pub struct RunOutcome {
    pub trace: Vec<TraceSample>,
    pub final_values: Vec<(String, Value)>,
    pub completed_cycles: Vec<(String, u64)>,
    pub terminated_reason: TerminatedReason,
    /// True when the trace was truncated at `max_samples`.
    pub truncated: bool,
    /// Diagnostic message when `terminated_reason == Error`.
    pub error_message: Option<String>,
    /// The cycle time the run executed at — the task's declared `INTERVAL`, or
    /// the assumed one for a task that declares none.
    pub interval: Duration,
}

/// Why the run stopped (REQ-TOL-mcp-047).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminatedReason {
    Completed,
    Duration,
    Fuel,
    WallClock,
    SampleCap,
    Error,
}

impl TerminatedReason {
    pub fn as_str(self) -> &'static str {
        match self {
            TerminatedReason::Completed => "completed",
            TerminatedReason::Duration => "duration",
            TerminatedReason::Fuel => "fuel",
            TerminatedReason::WallClock => "wall_clock",
            TerminatedReason::SampleCap => "sample_cap",
            TerminatedReason::Error => "error",
        }
    }
}

/// Executes a cached container for `trace_set` variables for `duration_ms` of
/// simulated time, under `limits`.
///
/// This is the core of the `run` tool. Control flow:
/// 1. Deserialize bytes → `Container`.
/// 2. Build VM buffers, load, start.
/// 3. Round loop: check limits, step one round, snapshot any task that
///    advanced its `scan_count`, append to trace.
/// 4. On trap: capture diagnostic, drain final values from `VmFaulted`.
/// 5. On clean stop: drain final values from `VmStopped`.
///
/// `duration_ms` is what the agent asked for (REQ-TOL-mcp-040); reaching it is
/// a clean finish. `limits.max_duration_ms` is the sandbox ceiling
/// (REQ-ARC-mcp-030); being cut short by it is not, and reports
/// [`TerminatedReason::Duration`].
///
/// `freewheeling_interval` is the cycle time to assume for tasks that declare
/// no `INTERVAL` (REQ-TOL-mcp-049), and is applied by rewriting the task table
/// before the VM loads it. Whichever cycle time the run ended up executing at
/// comes back as [`RunOutcome::interval`].
///
/// `None` means the caller supplied no cycle time, which is only valid when
/// every task declares an `INTERVAL`. A freewheeling task with no rate cannot
/// be run under simulated time — nothing would advance the clock, so
/// `duration_ms` could never end the run — and is an error rather than a rate
/// this module picks. The `run` tool rejects that combination up front with a
/// diagnostic naming the task (REQ-TOL-mcp-049); the check here keeps the
/// invariant with the code that depends on it.
pub fn execute(
    cached: &CachedContainer,
    trace_set: &[ResolvedVar],
    duration_ms: u64,
    freewheeling_interval: Option<Duration>,
    limits: EffectiveLimits,
) -> Result<RunOutcome, String> {
    let mut bytes = cached.iplc_bytes.as_slice();
    let mut container =
        Container::read_from(&mut bytes).map_err(|e| format!("container read error: {e}"))?;

    // Applying the caller's assumed rate to the task table means every
    // downstream step — `next_due()`, the round loop, `time_ms` stamping —
    // works off it as usual, with no freewheeling special case. `None` means
    // nothing named a rate, which this tool treats as an error rather than
    // invent one the agent never chose.
    let interval = resolve_cycle_time(&mut container, freewheeling_interval)
        .ok_or("container has a freewheeling task but no cycle time to run it at")?;

    let task_names: Vec<String> = cached.tasks.iter().map(|t| t.name.clone()).collect();
    let traced = find_traced(&container, trace_set);

    let mut bufs = VmBuffers::from_container(&container);

    // Fuel is one total for the whole invocation, init included
    // (REQ-ARC-mcp-033).
    let running = Vm::new().load(&container, &mut bufs).and_then(|mut ready| {
        ready.set_fuel(Some(limits.max_fuel));
        ready.start().map_err(|ctx| ctx.trap)
    });
    let mut running = match running {
        Ok(r) => r,
        Err(trap) => {
            // Load- or start-time fault (e.g. invalid call depth, or an init
            // function trapped or ran out of fuel).
            let (terminated_reason, error_message) = if trap == Trap::OutOfFuel {
                (TerminatedReason::Fuel, None)
            } else {
                (
                    TerminatedReason::Error,
                    Some(format!("VM start fault: {trap}")),
                )
            };
            return Ok(RunOutcome {
                trace: vec![],
                final_values: vec![],
                completed_cycles: vec![],
                terminated_reason,
                truncated: false,
                error_message,
                interval,
            });
        }
    };

    // The traced values as of the most recent completed cycle (or of init,
    // before the first). A run that runs out of fuel stops mid-cycle; it
    // reports these rather than the partial writes of the cycle it stopped in
    // (REQ-ARC-mcp-032).
    let mut last_completed = read_traced(&traced, &running);

    let wall_start = std::time::Instant::now();
    let mut execution_clock = InstantClock::new();
    let mut simulated = Duration::ZERO;
    let mut trace: Vec<TraceSample> = Vec::new();
    let mut prev_scan_counts: Vec<u64> = vec![0; task_names.len()];
    let mut truncated = false;

    // The run stops at whichever comes first: the simulated duration the agent
    // asked for, or the sandbox ceiling. Which one it was decides the reason —
    // reaching the request is a clean finish, being clamped by the ceiling is
    // an early termination (REQ-TOL-mcp-047).
    let run_duration_ms = duration_ms.min(limits.max_duration_ms);
    let duration_stop = if duration_ms > limits.max_duration_ms {
        TerminatedReason::Duration
    } else {
        TerminatedReason::Completed
    };

    let terminated_reason = loop {
        // Between-rounds limit gates (REQ-ARC-mcp-032/035).
        if whole_millis(simulated) >= run_duration_ms {
            break duration_stop;
        }
        if wall_start.elapsed().as_millis() as u64 >= limits.max_wall_clock_ms {
            break TerminatedReason::WallClock;
        }
        if trace.len() >= limits.max_samples {
            truncated = true;
            break TerminatedReason::SampleCap;
        }

        // Advance simulated time to the next cycle that's due.
        let next_due = running.next_due().unwrap_or(simulated);
        let uptime = simulated.max(next_due);

        // Re-check the duration gate against `uptime` so a cyclic task
        // due after the deadline doesn't execute.
        if whole_millis(uptime) >= run_duration_ms {
            break duration_stop;
        }

        // Snapshot scan counts before the round so we can tell which tasks
        // ran (TaskState.scan_count is the VM's source of truth).
        //
        // Borrow gymnastics: bufs is borrowed by `running`, so we read
        // scan_count via the running VM's internal state indirectly by
        // re-running this step after observing the delta. The cleanest
        // path here is to rely on `scan_count()` (which currently returns
        // an aggregate) — the VM does not expose per-task scan_count while
        // running. We work around it with a pre/post diff on a reference
        // we hold via `running.next_due()` changes.
        //
        // Simpler: just read from `running.scan_count()` (total) and
        // attribute the delta to the task the scheduler ran. The scheduler
        // runs at most one task per round at the chosen `uptime`, so
        // this attribution is accurate.
        let before_total = running.scan_count();

        if let Err(ctx) = running.run_round(uptime, &mut execution_clock) {
            // Per-task scan_count is not reachable from VmFaulted; report
            // totals that we tracked outside.
            let completed_cycles = task_names
                .iter()
                .cloned()
                .zip(prev_scan_counts.iter().copied())
                .collect();
            // Running out of fuel is a limit, not a fault in the program: the
            // run ends at the last completed cycle (REQ-ARC-mcp-032).
            if ctx.trap == Trap::OutOfFuel {
                return Ok(RunOutcome {
                    trace,
                    final_values: last_completed,
                    completed_cycles,
                    terminated_reason: TerminatedReason::Fuel,
                    truncated,
                    error_message: None,
                    interval,
                });
            }
            let trap_msg = ctx.trap.to_string();
            let faulted = running.fault(ctx);
            let final_values = read_traced(&traced, &faulted);
            return Ok(RunOutcome {
                trace,
                final_values,
                completed_cycles,
                terminated_reason: TerminatedReason::Error,
                truncated,
                error_message: Some(trap_msg),
                interval,
            });
        }

        let after_total = running.scan_count();
        // Attribute each executed round to task 0. Single-task programs
        // (the common MVP shape — `compile` synthesizes a single task
        // when no CONFIGURATION is declared) are unambiguous. Phase 11
        // will add per-task attribution by tracking each TaskState's
        // scan_count delta; the VM API does not currently expose that
        // per-task snapshot from VmRunning.
        if after_total > before_total {
            let task_idx = 0;
            let task_name = task_names
                .get(task_idx)
                .cloned()
                .unwrap_or_else(|| format!("task_{task_idx}"));

            if let Some(slot) = prev_scan_counts.get_mut(task_idx) {
                *slot += 1;
            }

            let variables = read_traced(&traced, &running);
            last_completed = variables.clone();
            trace.push(TraceSample {
                time_ms: whole_millis(uptime),
                task: task_name,
                variables,
            });
        }

        // Advance simulated time past this cycle. Every task has a cycle time
        // by now — declared or supplied — so `None` means the container has
        // nothing that can ever be scheduled; break rather than spin.
        match running.next_due() {
            Some(next) if next > uptime => simulated = next,
            Some(_) => simulated = uptime.saturating_add(Duration::from_micros(1)),
            None => break TerminatedReason::Completed,
        }
    };

    let stopped = running.stop();
    let final_values = read_traced(&traced, &stopped);
    let completed_cycles = task_names
        .iter()
        .cloned()
        .zip(prev_scan_counts.iter().copied())
        .collect();

    Ok(RunOutcome {
        trace,
        final_values,
        completed_cycles,
        terminated_reason,
        truncated,
        error_message: None,
        interval,
    })
}

/// `t` in whole milliseconds, the unit the trace and the duration limit use,
/// saturating at `u64::MAX`.
fn whole_millis(t: Duration) -> u64 {
    u64::try_from(t.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironplc_vm_variables::time::{Date, Month};
    use variables::Value as V;

    /// The JSON of `value`, read from a variable of `value_type` whose type
    /// is an elementary one.
    fn json(value_type: ValueType, value: V) -> Value {
        json_value(value_type, "", value)
    }

    #[test]
    fn json_value_when_bool_then_json_bool() {
        assert_eq!(json(ValueType::Bool, V::Bool(true)), Value::Bool(true));
        assert_eq!(json(ValueType::Bool, V::Bool(false)), Value::Bool(false));
    }

    #[test]
    fn json_value_when_negative_int_then_json_number() {
        assert_eq!(json(ValueType::Int, V::Int(-1)), Value::from(-1i64));
    }

    #[test]
    fn json_value_when_udint_all_ones_then_unsigned_number() {
        assert_eq!(
            json(ValueType::Udint, V::Int(0xFFFF_FFFF)),
            Value::from(0xFFFF_FFFF_u64)
        );
    }

    #[test]
    fn json_value_when_lint_or_ulint_then_decimal_string() {
        assert_eq!(
            json(ValueType::Lint, V::Int(i64::MAX.into())),
            Value::String(i64::MAX.to_string())
        );
        assert_eq!(
            json(ValueType::Ulint, V::Int(u64::MAX.into())),
            Value::String(u64::MAX.to_string())
        );
    }

    #[test]
    fn json_value_when_bit_string_then_number_and_lword_decimal_string() {
        assert_eq!(
            json(ValueType::Word, V::Bits(0xFF00)),
            Value::from(0xFF00_u64)
        );
        assert_eq!(
            json(ValueType::Lword, V::Bits(u64::MAX)),
            Value::String(u64::MAX.to_string())
        );
    }

    #[test]
    fn json_value_when_real_finite_then_number() {
        assert_eq!(json(ValueType::Real, V::Real(1.5)), Value::from(1.5_f64));
    }

    #[test]
    fn json_value_when_real_special_then_named_string() {
        assert_eq!(
            json(ValueType::Real, V::Real(f64::NAN)),
            Value::String("NaN".into())
        );
        assert_eq!(
            json(ValueType::Lreal, V::Real(f64::INFINITY)),
            Value::String("Infinity".into())
        );
        assert_eq!(
            json(ValueType::Lreal, V::Real(f64::NEG_INFINITY)),
            Value::String("-Infinity".into())
        );
    }

    #[test]
    fn json_value_when_time_then_iec_duration_literal() {
        assert_eq!(
            json(ValueType::Time, V::Duration(250_000_000)),
            Value::String("T#250ms".into())
        );
    }

    #[test]
    fn json_value_when_date_then_iec_date_literal() {
        assert_eq!(
            json(
                ValueType::Date,
                V::Date(Date::from_calendar_date(2025, Month::January, 1).unwrap())
            ),
            Value::String("D#2025-01-01".into())
        );
    }

    #[test]
    fn json_value_when_string_then_json_string() {
        assert_eq!(
            json(ValueType::String { capacity: 10 }, V::String("hi".into())),
            Value::String("hi".into())
        );
    }

    #[test]
    fn json_value_when_named_enumeration_then_type_dot_member() {
        assert_eq!(
            json_value(
                ValueType::Enumerated,
                "MOTORSTATE",
                V::Enumerated("RUNNING".into())
            ),
            Value::String("MOTORSTATE.RUNNING".into())
        );
    }

    #[test]
    fn json_value_when_inline_enumeration_then_bare_member() {
        assert_eq!(
            json_value(
                ValueType::Enumerated,
                "(ANONYMOUS ENUMERATION 7)",
                V::Enumerated("B".into())
            ),
            Value::String("B".into())
        );
    }
}

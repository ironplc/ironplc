//! Implements the command line behavior.

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use ironplc_cli_support::clock::{time_of_day, InstantClock};
use ironplc_container::debug_format::VariableRenderer;
use ironplc_container::Container;
use ironplc_vm::{FaultLocation, VariableView, Vm, VmBuffers};
use serde_json::json;

use crate::error::{self, VmError};

const BUILD_OPT_LEVEL: &str = env!("BUILD_OPT_LEVEL");

/// Loads a container file and executes it.
///
/// When `scans` is `Some(n)`, runs exactly `n` scheduling rounds.
/// When `scans` is `None`, runs continuously until Ctrl+C.
/// When `dump_vars` is `Some(path)`, writes variable values after stopping.
/// A path of "-" writes to stdout; any other path writes to a file.
pub fn run(path: &Path, dump_vars: Option<&Path>, scans: Option<u64>) -> Result<(), VmError> {
    let mut file = File::open(path).map_err(|e| {
        VmError::io(
            error::FILE_OPEN,
            format!("Unable to open {}: {}", path.display(), e),
        )
    })?;

    let container = ironplc_container::Container::read_from(&mut file).map_err(|e| {
        VmError::io(
            error::CONTAINER_READ,
            format!("Unable to read container {}: {e}", path.display()),
        )
    })?;

    let mut bufs = VmBuffers::from_container(&container);

    let mut running = Vm::new()
        .load(&container, &mut bufs)
        .map_err(|trap| VmError::from_load_trap(&trap))?
        .start()
        .map_err(|ctx| {
            VmError::from_trap(
                &ctx.trap,
                FaultLocation::new(&container, ctx.task_id, ctx.instance_id),
            )
        })?;

    // Install signal handler for clean shutdown
    let stop_flag = Arc::new(AtomicBool::new(false));
    let handle = stop_flag.clone();
    ctrlc::set_handler(move || handle.store(true, Ordering::Relaxed)).map_err(|e| {
        VmError::io(
            error::SIGNAL_HANDLER,
            format!("Failed to set signal handler: {e}"),
        )
    })?;

    let start = Instant::now();
    // Read once, so that the time of day advances with the uptime and never
    // jumps when the computer's clock is adjusted.
    running.set_start_time_of_day(time_of_day());
    let mut execution_clock = InstantClock::new();
    let mut rounds = 0u64;
    loop {
        if stop_flag.load(Ordering::Relaxed) {
            running.request_stop();
        }
        if running.stop_requested() {
            break;
        }
        if let Some(max) = scans {
            if rounds >= max {
                break;
            }
        }

        if let Err(ctx) = running.run_round(start.elapsed(), &mut execution_clock) {
            let faulted = running.fault(ctx);
            let err = VmError::from_trap(
                faulted.trap(),
                FaultLocation::new(&container, faulted.task_id(), faulted.instance_id()),
            );
            if let Some(dump_path) = dump_vars {
                dump_variables(&faulted, &container, dump_path)?;
            }
            return Err(err);
        }
        rounds += 1;

        // Sleep until the next cyclic task is due to avoid burning CPU.
        // Freewheeling-only programs (next_due returns None) run every round.
        if let Some(due) = running.next_due() {
            let sleep = due.saturating_sub(start.elapsed());
            if !sleep.is_zero() {
                std::thread::sleep(sleep);
            }
        }
    }

    let stopped = running.stop();

    if let Some(dump_path) = dump_vars {
        dump_variables(&stopped, &container, dump_path)?;
    }

    Ok(())
}

/// Benchmarks a bytecode container by running it for `cycles` scan rounds,
/// preceded by `warmup` unmeasured rounds, then prints JSON timing statistics.
pub fn benchmark(path: &Path, cycles: u64, warmup: u64) -> Result<(), VmError> {
    let mut file = File::open(path).map_err(|e| {
        VmError::io(
            error::FILE_OPEN,
            format!("Unable to open {}: {}", path.display(), e),
        )
    })?;

    let container = ironplc_container::Container::read_from(&mut file).map_err(|e| {
        VmError::io(
            error::CONTAINER_READ,
            format!("Unable to read container {}: {e}", path.display()),
        )
    })?;

    let mut bufs = VmBuffers::from_container(&container);

    let mut running = Vm::new()
        .load(&container, &mut bufs)
        .map_err(|trap| VmError::from_load_trap(&trap))?
        .start()
        .map_err(|ctx| {
            VmError::from_trap(
                &ctx.trap,
                FaultLocation::new(&container, ctx.task_id, ctx.instance_id),
            )
        })?;

    let clock = Instant::now();
    let mut execution_clock = InstantClock::new();

    // Warmup phase (unmeasured)
    for _ in 0..warmup {
        if let Err(ctx) = running.run_round(clock.elapsed(), &mut execution_clock) {
            let faulted = running.fault(ctx);
            return Err(VmError::from_trap(
                faulted.trap(),
                FaultLocation::new(&container, faulted.task_id(), faulted.instance_id()),
            ));
        }
    }

    // Measured phase — record each round's duration
    let mut durations_us = Vec::with_capacity(cycles as usize);
    for _ in 0..cycles {
        let round_start = Instant::now();
        if let Err(ctx) = running.run_round(clock.elapsed(), &mut execution_clock) {
            let faulted = running.fault(ctx);
            return Err(VmError::from_trap(
                faulted.trap(),
                FaultLocation::new(&container, faulted.task_id(), faulted.instance_id()),
            ));
        }
        let elapsed = round_start.elapsed().as_nanos() as f64 / 1000.0;
        durations_us.push(elapsed);
    }

    running.stop();

    // Compute statistics
    durations_us.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let count = durations_us.len() as f64;
    let mean = durations_us.iter().sum::<f64>() / count;
    let variance = durations_us.iter().map(|d| (d - mean).powi(2)).sum::<f64>() / count;
    let stddev = variance.sqrt();
    let max = durations_us.last().copied().unwrap_or(0.0);
    let p99 = percentile(&durations_us, 99.0);

    let program_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    // Build per-task metadata from task_states (borrow released by stop()).
    let tasks_json: Vec<serde_json::Value> = bufs
        .tasks
        .iter()
        .map(|ts| {
            let mut task = json!({
                "task_id": ts.task_id.raw(),
                "task_type": ts.task_type.as_str(),
                "interval_us": ts.interval_us,
                "scan_count": ts.scan_count,
                "overruns": ts.overrun_count,
            });
            if ts.task_type == ironplc_container::TaskType::Cyclic && ts.interval_us > 0 {
                let interval = ts.interval_us as f64;
                task["budget_pct"] = json!({
                    "mean": round3(mean / interval * 100.0),
                    "p99": round3(p99 / interval * 100.0),
                    "max": round3(max / interval * 100.0),
                });
            }
            task
        })
        .collect();

    let result = json!({
        "program": program_name,
        "opt_level": BUILD_OPT_LEVEL,
        "cycles": cycles,
        "warmup": warmup,
        "scan_us": {
            "mean": round3(mean),
            "stddev": round3(stddev),
            "p99": round3(p99),
            "max": round3(max),
        },
        "tasks": tasks_json,
    });

    println!(
        "{}",
        serde_json::to_string_pretty(&result).unwrap_or_default()
    );
    Ok(())
}

/// Returns the value at the given percentile (0–100) using nearest-rank.
fn percentile(sorted: &[f64], pct: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = (pct / 100.0 * sorted.len() as f64).ceil() as usize;
    sorted[rank.saturating_sub(1).min(sorted.len() - 1)]
}

/// Rounds to 3 decimal places.
fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// Opens the dump output destination: stdout for "-", otherwise a file.
fn open_dump_output(dump_path: &Path) -> Result<Box<dyn Write>, VmError> {
    if dump_path == Path::new("-") {
        Ok(Box::new(std::io::stdout().lock()))
    } else {
        let file = File::create(dump_path).map_err(|e| {
            VmError::io(
                error::DUMP_CREATE,
                format!("Unable to create dump file {}: {e}", dump_path.display()),
            )
        })?;
        Ok(Box::new(file))
    }
}

/// Writes every variable slot to the dump destination.
///
/// Takes the VM as a [`VariableView`] so the clean-stop and post-trap dumps
/// share one body: the two differ only in which state the VM ended in.
fn dump_variables(
    vm: &dyn VariableView,
    container: &Container,
    dump_path: &Path,
) -> Result<(), VmError> {
    let renderer = VariableRenderer::new(container);
    let mut out = open_dump_output(dump_path)?;
    write_variable_lines(&mut *out, vm, &renderer)
}

/// Writes one `<name>: <value>` line per variable slot.
///
/// Rendering goes through [`VariableRenderer`], the one place that formats a
/// variable for display (`specs/design/variable-value-rendering.md`), so the
/// dump agrees line for line with the debugger and the playground — including
/// for STRING, whose content lives in the data region rather than in the slot.
fn write_variable_lines(
    out: &mut dyn Write,
    vm: &dyn VariableView,
    renderer: &VariableRenderer,
) -> Result<(), VmError> {
    let data_region = vm.data_region();
    for i in 0..vm.num_variables() {
        let raw = vm
            .read_variable_raw(ironplc_container::VarIndex::new(i))
            .map_err(|e| {
                VmError::io(error::VAR_READ, format!("Unable to read variable {i}: {e}"))
            })?;
        writeln!(out, "{}", renderer.line(i, raw, data_region)).map_err(|e| {
            VmError::io(
                error::DUMP_WRITE,
                format!("Unable to write dump output: {e}"),
            )
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironplc_container::debug_section::{iec_type_tag, var_section, VarNameEntry};
    use ironplc_container::{ContainerBuilder, FunctionId, StringLayoutEntry, VarIndex};
    use ironplc_vm::error::Trap;
    use spec_test_macro::spec_test;

    /// REQ-VC-vm-cli-013: percentile of an empty sample returns 0 so benchmark can
    /// still emit a valid JSON stats object when `--cycles 0` is supplied.
    #[spec_test(REQ_VC_vm_cli_013)]
    fn percentile_when_empty_then_zero() {
        let empty: Vec<f64> = Vec::new();
        assert_eq!(percentile(&empty, 99.0), 0.0);
        assert_eq!(percentile(&empty, 50.0), 0.0);
    }

    #[test]
    fn percentile_when_single_value_then_returns_that_value() {
        let sorted = vec![42.0];
        assert_eq!(percentile(&sorted, 50.0), 42.0);
        assert_eq!(percentile(&sorted, 99.0), 42.0);
    }

    #[test]
    fn percentile_when_many_values_then_nearest_rank() {
        // 10 values 1.0..=10.0; p50 → rank 5 → 5.0, p100 → rank 10 → 10.0
        let sorted: Vec<f64> = (1..=10).map(|v| v as f64).collect();
        assert_eq!(percentile(&sorted, 50.0), 5.0);
        assert_eq!(percentile(&sorted, 100.0), 10.0);
    }

    #[test]
    fn round3_rounds_to_three_decimals() {
        assert_eq!(round3(1.23456), 1.235);
        assert_eq!(round3(0.0005), 0.001);
        assert_eq!(round3(0.0004), 0.0);
    }

    /// A VM state holding the given raw slots and data region, so the dump
    /// path can be exercised without running a program.
    struct FakeVm {
        slots: Vec<u64>,
        data_region: Vec<u8>,
    }

    impl VariableView for FakeVm {
        fn num_variables(&self) -> u16 {
            self.slots.len() as u16
        }

        fn read_variable_raw(&self, index: ironplc_container::VarIndex) -> Result<u64, Trap> {
            Ok(self.slots[index.raw() as usize])
        }

        fn data_region(&self) -> &[u8] {
            &self.data_region
        }
    }

    /// Dumps a one-variable program whose only variable has the given tag.
    fn dump_line(tag: u8, raw: u64) -> String {
        let container = ContainerBuilder::new()
            .add_var_name(VarNameEntry {
                var_index: VarIndex::new(0),
                function_id: FunctionId::GLOBAL_SCOPE,
                var_section: var_section::VAR,
                iec_type_tag: tag,
                name: "v".into(),
                type_name: String::new(),
            })
            .build();
        let vm = FakeVm {
            slots: vec![raw],
            data_region: vec![],
        };
        let mut buf = Vec::new();
        let renderer = VariableRenderer::new(&container);
        assert!(write_variable_lines(&mut buf, &vm, &renderer).is_ok());
        String::from_utf8(buf).unwrap()
    }

    /// REQ-VC-vm-cli-009: the dump line's `<value>` is formatted per the IEC type
    /// tag from debug info — one representative per format family. The full
    /// rendering table and its per-width cases are owned by
    /// `ironplc_container::debug_format`.
    #[spec_test(REQ_VC_vm_cli_009)]
    fn write_variable_lines_when_debug_type_tag_then_formats_per_iec_type() {
        assert_eq!(dump_line(iec_type_tag::BOOL, 1), "v: TRUE\n");
        assert_eq!(dump_line(iec_type_tag::SINT, 0xFF), "v: -1\n");
        assert_eq!(dump_line(iec_type_tag::USINT, 0xFF), "v: 255\n");
        assert_eq!(
            dump_line(iec_type_tag::REAL, 1.5_f32.to_bits() as u64),
            "v: 1.5\n"
        );
        assert_eq!(dump_line(iec_type_tag::WORD, 0xABCD), "v: 16#ABCD\n");
        assert_eq!(dump_line(iec_type_tag::TIME, 250), "v: T#250ms\n");
        assert_eq!(
            dump_line(iec_type_tag::DATE, 1_705_276_800),
            "v: D#2024-01-15\n"
        );
        assert_eq!(dump_line(iec_type_tag::OTHER, 0xFFFF_FFFF), "v: -1\n");
    }

    /// A STRING's slot is unused, so a dump that reads it prints a plausible
    /// `0`. The value has to come from the data region instead.
    #[spec_test(REQ_VC_vm_cli_009)]
    fn write_variable_lines_when_string_then_prints_content_not_slot() {
        let container = ContainerBuilder::new()
            .add_var_name(VarNameEntry {
                var_index: VarIndex::new(0),
                function_id: FunctionId::GLOBAL_SCOPE,
                var_section: var_section::VAR,
                iec_type_tag: iec_type_tag::STRING,
                name: "msg".into(),
                type_name: "STRING".into(),
            })
            .add_string_layout(StringLayoutEntry {
                var_index: VarIndex::new(0),
                data_offset: 0,
                max_length: 20,
            })
            .build();
        let mut data_region = Vec::new();
        data_region.extend_from_slice(&20u16.to_le_bytes());
        data_region.extend_from_slice(&5u16.to_le_bytes());
        data_region.extend_from_slice(&1u16.to_le_bytes());
        data_region.extend_from_slice(b"hello");
        let vm = FakeVm {
            slots: vec![0],
            data_region,
        };
        let mut buf = Vec::new();
        let renderer = VariableRenderer::new(&container);
        assert!(write_variable_lines(&mut buf, &vm, &renderer).is_ok());
        assert_eq!(String::from_utf8(buf).unwrap(), "msg: 'hello'\n");
    }

    /// REQ-VC-vm-cli-008: without debug info, lines use the `var[i]: <i32>` fallback.
    #[spec_test(REQ_VC_vm_cli_008)]
    fn write_variable_lines_when_no_debug_then_indexed_format() {
        let vm = FakeVm {
            slots: vec![10, 0xFFFF_FFFF],
            data_region: vec![],
        };
        let mut buf = Vec::new();
        let renderer = VariableRenderer::from_debug_section(None);
        assert!(write_variable_lines(&mut buf, &vm, &renderer).is_ok());
        assert_eq!(String::from_utf8(buf).unwrap(), "var[0]: 10\nvar[1]: -1\n");
    }

    /// REQ-VC-vm-cli-008: with debug info, lines use `name: <typed value>`.
    #[spec_test(REQ_VC_vm_cli_008)]
    fn write_variable_lines_when_debug_then_named_and_typed() {
        assert_eq!(dump_line(iec_type_tag::DINT, 42), "v: 42\n");
    }

    /// A Write impl that always fails, used to cover the write-error branch in
    /// `write_variable_lines`.
    struct FailingWriter;
    impl Write for FailingWriter {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("simulated write failure"))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// REQ-VC-vm-cli-005: dump write failures produce a V6006 error.
    #[spec_test(REQ_VC_vm_cli_005)]
    fn write_variable_lines_when_writer_errors_then_v6006() {
        let vm = FakeVm {
            slots: vec![0],
            data_region: vec![],
        };
        let mut sink = FailingWriter;
        let renderer = VariableRenderer::from_debug_section(None);
        let err = write_variable_lines(&mut sink, &vm, &renderer).unwrap_err();
        assert!(
            err.to_string().starts_with("V6006"),
            "expected V6006 (dump write), got {err}"
        );
    }
}

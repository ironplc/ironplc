//! The options of `ironplcc test` that say how to run the program, and its
//! exit status.

use std::io::Write;
use std::process::ExitCode;
use std::time::Duration;

use ironplc_cli::test_command::{
    parse_duration, RunEnd, RunOptions, TestError, DEFAULT_FUEL_PER_SCAN,
};

/// The exit status when the output cannot be written, or the options do not
/// let the program run. A source file that cannot be read is a compile
/// problem instead.
const INPUT_OUTPUT_ERROR: u8 = 2;

/// How to run a program on simulated time.
#[derive(clap::Args, Debug)]
pub struct RunArgs {
    /// The simulated time to run for, such as 500ms, 10s or 5m. The run
    /// usually takes far less time than that.
    #[arg(long, value_parser = parse_duration)]
    duration: Duration,

    /// The time between the scans of a task that declares no interval, such
    /// as 10ms. Required for a program with such a task, including one with
    /// no CONFIGURATION. Other tasks keep their own interval.
    #[arg(long, value_name = "DURATION", value_parser = parse_duration)]
    freewheeling_interval: Option<Duration>,

    /// The most jumps and calls one scan may make. A scan that makes more,
    /// such as one in an endless loop, ends the run with V4010.
    #[arg(
        long,
        value_name = "COUNT",
        default_value_t = DEFAULT_FUEL_PER_SCAN,
        value_parser = clap::value_parser!(u64).range(1..)
    )]
    fuel_per_scan: u64,
}

impl RunArgs {
    /// Runs `test` with these options, writing to standard output, and
    /// returns its exit status (REQ-TC-cli-032). `Err` is a project that did
    /// not compile, which fails as it does for `compile`.
    pub fn exit_code(
        &self,
        test: impl FnOnce(RunOptions, &mut dyn Write) -> Result<RunEnd, TestError>,
    ) -> Result<ExitCode, String> {
        let options = RunOptions {
            duration: self.duration,
            freewheeling_interval: self.freewheeling_interval,
            fuel_per_scan: self.fuel_per_scan,
        };
        match test(options, &mut std::io::stdout()) {
            Ok(RunEnd::Completed) => Ok(ExitCode::SUCCESS),
            Ok(RunEnd::Trapped) => Ok(ExitCode::FAILURE),
            Err(TestError::DidNotCompile(error)) => Err(error),
            Err(TestError::InputOutput(error)) => {
                eprintln!("Error: {error:?}");
                Ok(ExitCode::from(INPUT_OUTPUT_ERROR))
            }
        }
    }
}

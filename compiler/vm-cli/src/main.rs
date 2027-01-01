use std::path::PathBuf;
use std::process::ExitCode;

use clap::error::ErrorKind;
use clap::{CommandFactory, Parser};
use ironplc_cli_support::problem_report::{ErrorArgs, ErrorFormat, Reporter};

mod cli;
mod error;
mod logger;

#[cfg(test)]
mod spec_requirements {
    include!(concat!(env!("OUT_DIR"), "/spec_requirements.rs"));
}

#[cfg(test)]
#[ctor::ctor(unsafe)]
fn init_test_logger() {
    let _ = env_logger::builder()
        .is_test(true)
        .filter_level(log::LevelFilter::Trace)
        .try_init();
}

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// How `ironplcvm` names itself to a program that reads its errors.
const REPORTER: Reporter = Reporter {
    name: "ironplcvm",
    version: VERSION,
    channel: "vm",
};

#[derive(Parser, Debug)]
#[command(name = "ironplcvm", about = "IronPLC bytecode virtual machine")]
struct Args {
    /// Turn on verbose logging. Repeat to increase verbosity.
    #[arg(short, long, action = clap::ArgAction::Count)]
    verbose: u8,

    /// Sets the logging to write to a file.
    #[arg(short, long)]
    log_file: Option<PathBuf>,

    /// Selects the subcommand.
    #[command(subcommand)]
    action: Action,
}

#[derive(clap::Subcommand, Debug)]
enum Action {
    /// Loads and executes a bytecode container file.
    Run {
        /// Path to the bytecode container file (.iplc).
        file: PathBuf,

        /// Dump variable values after execution. Without a path, prints to
        /// stdout. With a path, writes to the specified file.
        #[arg(long, num_args = 0..=1, default_missing_value = "-")]
        dump_vars: Option<PathBuf>,

        /// Run N scheduling rounds then stop (default: continuous until Ctrl+C).
        #[arg(long)]
        scans: Option<u64>,

        #[command(flatten)]
        error_args: ErrorArgs,
    },
    /// Benchmarks a bytecode container by running it many times and reporting timing statistics.
    Benchmark {
        /// Path to the bytecode container file (.iplc).
        file: PathBuf,

        /// Number of measured scan cycles (default: 10000).
        #[arg(long, default_value_t = 10000)]
        cycles: u64,

        /// Number of warmup scan cycles before measurement (default: 1000).
        #[arg(long, default_value_t = 1000)]
        warmup: u64,

        #[command(flatten)]
        error_args: ErrorArgs,
    },
    /// Prints the version number of the virtual machine.
    Version,
}

impl Action {
    /// How the command reports errors.
    fn error_format(&self) -> ErrorFormat {
        match self {
            Action::Run { error_args, .. } | Action::Benchmark { error_args, .. } => {
                error_args.error_format
            }
            Action::Version => ErrorFormat::default(),
        }
    }

    /// Returns true if the command writes variables to standard output.
    fn dumps_to_stdout(&self) -> bool {
        matches!(self, Action::Run { dump_vars: Some(path), .. } if path.as_os_str() == "-")
    }
}

pub fn main() -> ExitCode {
    let args = Args::parse();
    let error_format = args.action.error_format();
    if error_format == ErrorFormat::Sarif && args.action.dumps_to_stdout() {
        // Both on one stream would be readable as neither.
        Args::command()
            .error(
                ErrorKind::ArgumentConflict,
                "--error-format sarif and --dump-vars both write to standard output; \
                 give --dump-vars a file",
            )
            .exit();
    }

    let result = logger::configure(args.verbose, args.log_file).and_then(|()| match args.action {
        Action::Run {
            file,
            dump_vars,
            scans,
            ..
        } => cli::run(&file, dump_vars.as_deref(), scans),
        Action::Benchmark {
            file,
            cycles,
            warmup,
            ..
        } => cli::benchmark(&file, cycles, warmup),
        Action::Version => {
            println!("ironplcvm version {VERSION}");
            Ok(())
        }
    });

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            match error_format {
                ErrorFormat::Text => eprintln!("Error: {e}"),
                ErrorFormat::Sarif => REPORTER.write_sarif(&[e.to_problem()]),
            }
            ExitCode::from(e.exit_code())
        }
    }
}

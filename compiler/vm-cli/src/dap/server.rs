//! The DAP server up to a launched program.
//!
//! [`serve`] handles `initialize` / `disconnect` and the `launch` preconditions
//! with nothing borrowed; once preconditions pass it hands the owned
//! [`Container`] to [`session::run`], which runs the program and answers the
//! requests about it. Every request is gated through the [`state::legal`]
//! table; an illegal or not-yet-supported request is answered with a DAP error
//! whose message is `requestNotApplicable`.

use std::io::{self, BufRead, Write};
use std::num::NonZeroU64;
use std::path::Path;

use ironplc_container::Container;

use super::client::Client;
use super::launch;
use super::session;
use super::state::{self, Command, Phase};
use super::types::{Capabilities, LaunchRequestArguments, Request};

/// Runs the DAP server over `reader`/`writer` until the client disconnects or
/// the stream ends.
///
/// This is the pre-launch loop: it services `initialize` and `disconnect`,
/// evaluates the `launch` preconditions, and — on a satisfied `launch` — hands
/// off to [`session::run`] and returns whatever that returns. A launch that
/// fails a precondition is answered with an error and the loop continues, so
/// the client may retry or disconnect.
pub fn serve<R: BufRead, W: Write>(reader: &mut R, writer: &mut W) -> io::Result<()> {
    let mut client = Client::new(reader, writer);
    let mut phase = Phase::Initialized;

    while let Some(request) = client.next_request()? {
        let command =
            Command::from_request(&request.command).filter(|command| state::legal(phase, *command));
        match command {
            Some(Command::Initialize) => {
                let caps = Capabilities {
                    supports_configuration_done_request: true,
                };
                client.success(&request, serde_json::to_value(caps).ok())?;
                // DAP: the `initialized` event follows the initialize response.
                client.event("initialized", None)?;
                phase = Phase::Configuring;
            }
            Some(Command::Launch) => match load_and_check(&request) {
                // Preconditions hold: own the container and run the rest of the
                // session against a live VM.
                Ok((container, args, scan_limit)) => {
                    return session::run(&mut client, container, args, scan_limit, &request);
                }
                Err(message) => client.error(&request, message)?,
            },
            Some(Command::Disconnect) => return client.success(&request, None),
            // Illegal in this phase, an unknown command, or a request that
            // needs a launched program.
            _ => client.not_applicable(&request)?,
        }
    }
    Ok(())
}

/// Parses the `launch` arguments, loads the container, and checks the launch
/// preconditions. Returns the loaded container, the parsed arguments, and the
/// validated scan bound on success, or the DAP error message to report on
/// failure.
///
/// The scan bound is validated here rather than in the session so an
/// unsatisfiable `scanLimit` fails the `launch` request itself, before the VM
/// starts and before any event is sent.
fn load_and_check(
    request: &Request,
) -> Result<(Container, LaunchRequestArguments, Option<NonZeroU64>), String> {
    // A value no argument's type can hold (a fractional `scanLimit`, say)
    // fails the whole parse and lands here too. The VS Code schema types
    // `scanLimit` as an integer, so the editor flags that before launch.
    let args: LaunchRequestArguments = request
        .arguments
        .as_ref()
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .ok_or_else(|| launch::LaunchError::ProgramArgMissing.to_string())?;

    let scan_limit = launch::check_scan_limit(args.scan_limit).map_err(|e| e.to_string())?;
    let container = launch::load_container(Path::new(&args.program)).map_err(|e| e.to_string())?;
    launch::check_preconditions(&container).map_err(|e| e.to_string())?;
    Ok((container, args, scan_limit))
}

#[cfg(test)]
mod tests;

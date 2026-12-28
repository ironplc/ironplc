//! Debug Adapter Protocol server for IronPLC.
//!
//! Built into the dedicated `ironplcvmd` binary. The production `ironplcvm`
//! binary does not include this module.
//!
//! See `specs/design/debugger-support.md` §"Layer 3: DAP Server". The
//! [`server`] answers the `initialize`/`launch`/`disconnect` handshake, and a
//! [`session`] runs the launched program and answers the requests about it.
//! Both talk to the [`client`], which uses the wire [`framing`] layer and the
//! hand-rolled message [`types`]. They rely on the request [`state`] legality
//! table, the [`launch`] preconditions, the isolated [`debug_info`] resolver,
//! the [`breakpoints`] of each source, and the [`scopes`] a frame's variables
//! are grouped into.

pub mod breakpoints;
pub mod client;
pub mod debug_info;
pub mod framing;
pub mod launch;
pub mod problem_codes;
pub mod scopes;
pub mod server;
pub mod session;
pub mod state;
pub mod types;

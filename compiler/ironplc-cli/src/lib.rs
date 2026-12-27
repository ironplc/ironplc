// Allow large errors because this is a compiler - we expect large errors.
#![allow(clippy::result_large_err)]

extern crate ironplc_dsl;
extern crate ironplc_parser;

pub mod cli;
pub mod logger;
pub mod lsp;
mod lsp_custom_requests;
mod lsp_libraries;
pub mod lsp_project;
pub mod lsp_runner;
mod semantic_tokens;

#[cfg(test)]
mod test_helpers;
#[cfg(test)]
mod variable_history_tests;

// Spec conformance requirements generated from the design docs this crate
// owns requirements in (see build.rs). The completeness meta-test is in
// `tests/ignore_library.rs`.
#[cfg(test)]
#[allow(dead_code)]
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

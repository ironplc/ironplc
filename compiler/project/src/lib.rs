// Allow large errors because this is a compiler - we expect large errors.
#![allow(clippy::result_large_err)]

pub mod compile;
#[cfg(test)]
mod container_diff;
pub mod disassemble;
pub mod project;
pub mod tokenizer;

pub use compile::{compile, CompileOutput};

// Spec conformance testing infrastructure (test-only).
#[cfg(test)]
mod spec_requirements {
    include!(concat!(env!("OUT_DIR"), "/spec_requirements.rs"));
}
pub use project::{FileBackedProject, MemoryBackedProject, PreparsedLibrary, Project};

#[cfg(test)]
#[ctor::ctor(unsafe)]
fn init_test_logger() {
    let _ = env_logger::builder()
        .is_test(true)
        .filter_level(log::LevelFilter::Trace)
        .try_init();
}

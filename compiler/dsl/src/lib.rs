//! Provides definitions of objects from the IEC 61131-3 language elements
//! and base implementations of common patterns for working with libraries.

#[cfg(test)]
mod address_assignment_tests;
pub mod common;
pub mod configuration;
#[cfg(test)]
mod constant_display_tests;
pub mod core;
pub mod diagnostic;
pub mod direct_address;
pub mod extension;
pub mod fold;
pub mod global_variable_list;
#[cfg(test)]
mod global_variables_tests;
pub mod member_qualifier;
pub mod oop;
pub mod scope;
pub mod sfc;
pub mod string_escape;
pub mod temporal_storage;
pub mod textual;
pub mod time;
pub mod type_id;
pub mod visitor;

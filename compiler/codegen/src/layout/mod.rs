//! The layout: which variable-table slot and which run of the data region
//! each variable's storage takes, decided before any instruction that reads
//! it is emitted (`specs/design/lowered-program.md`, "Existing Structures").
//!
//! The layout is built from the lowered declarations (`declarations.rs`), in
//! the order the variable table numbers them, and gives each body where
//! its variables are (`bodies.rs`). `instance_run.rs` decides how large the
//! run of a function block instance is and where each field and what it
//! holds is in it. `limits.rs` checks each declaration
//! within the limits of the bytecode format first, and `var_table.rs`
//! checks each slot handed out against the variable table's limit.

mod bodies;
mod calls;
mod copies;
mod debug_vars;
pub(crate) mod declarations;
mod descriptors;
mod entries;
mod field_storage;
mod instance_run;
mod limits;
mod members;
pub(crate) mod names;
pub(crate) mod pous;
mod region;
mod shape;
pub(crate) mod var_table;

pub(crate) use bodies::{BlockLayout, FunctionLayout, MethodCopy, MethodLayout, Relocation};
pub(crate) use instance_run::{array_slots, element_offset, field_offset, run_slots};
pub(crate) use members::field_slots;
pub(crate) use region::{elements, instance_array_shape, slots, string_shape};
pub(crate) use shape::ArrayShape;

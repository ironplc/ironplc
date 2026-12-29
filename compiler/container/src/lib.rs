#![no_std]
#![allow(clippy::result_large_err)]
// Production code must have no reachable panic path (compiler-standards.md,
// Rust Best Practices). The lints are off under `test-support`, whose
// helpers are meant to panic; `just lint` enforces them with a `--lib`
// pass, which builds without that feature.
#![cfg_attr(
    not(feature = "test-support"),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented,
        clippy::panic_in_result_fn
    )
)]

#[cfg(feature = "std")]
extern crate std;

// Always available (no_std)
pub mod builtin;
mod char_width;
pub mod cmp_op;
mod const_type;
mod container_ref;
mod error;
pub mod fb_type;
mod header;
pub mod id_types;
mod instruction;
pub mod integrity;
pub mod opcode;
pub mod policy;
pub mod reference;
mod slot;
mod string_layout;
mod task_type;

// Only available with std
#[cfg(feature = "std")]
mod builder;
#[cfg(feature = "std")]
mod cfg;
#[cfg(feature = "std")]
mod code_section;
#[cfg(feature = "std")]
mod constant_pool;
#[cfg(feature = "std")]
mod container;
#[cfg(feature = "std")]
pub mod debug_format;
#[cfg(feature = "std")]
pub mod debug_section;
#[cfg(feature = "std")]
mod program_variables;
#[cfg(feature = "std")]
pub mod task_table;
// Shared container fixtures. Compiled for this crate's own tests, and for
// downstream test suites via the `test-support` feature.
#[cfg(feature = "std")]
mod object_place;
#[cfg(feature = "std")]
mod object_table;
#[cfg(all(feature = "std", any(test, feature = "test-support")))]
pub mod test_support;
#[cfg(feature = "std")]
mod type_section;
#[cfg(feature = "std")]
pub mod verify;
#[cfg(feature = "std")]
pub mod verify_temp_bufs;

// Always-available re-exports
pub use char_width::CharWidth;
pub use const_type::ConstType;
pub use container_ref::{ContainerRef, ProgramEntryRef, TaskEntryRef};
pub use error::ContainerError;
pub use header::{
    FileHeader, FLAG_HAS_DEBUG_SECTION, FLAG_HAS_SYSTEM_TIME_OF_DAY, FLAG_HAS_SYSTEM_UPTIME,
    FLAG_HAS_TYPE_SECTION, FORMAT_VERSION, HEADER_SIZE, MAGIC,
};
pub use id_types::{
    ConstantIndex, FbTypeId, FunctionId, InstanceId, SlotIndex, SourceColumn, SourceFileId,
    SourceLine, TaskId, VarIndex,
};
pub use opcode::Opcode;
pub use slot::Slot;
pub use string_layout::{
    string_region_size, StoredString, StringReadError, StringRef, STRING_HEADER_BYTES,
};
pub use task_type::TaskType;

// std-only re-exports
#[cfg(feature = "std")]
pub use builder::ContainerBuilder;
#[cfg(feature = "std")]
pub use code_section::{CodeSection, FuncEntry};
#[cfg(feature = "std")]
pub use constant_pool::{ConstEntry, ConstantPool};
#[cfg(feature = "std")]
pub use container::Container;
#[cfg(feature = "std")]
pub use debug_format::{
    RenderedValue, VarDebugInfo, VariableRenderer, VALUE_INVALID, VALUE_UNAVAILABLE,
};
#[cfg(feature = "std")]
pub use debug_section::{
    DebugSection, EnumDefEntry, FuncNameEntry, LineMapEntry, ReadOnlyVarEntry, SourceFileEntry,
    StringLayoutEntry, TaskNameEntry, VarNameEntry, SOURCE_FILE_HASH_LEN,
};
#[cfg(feature = "std")]
pub use object_place::{Leaf, Strings, ValueForm};
#[cfg(feature = "std")]
pub use object_table::{
    HeldField, HeldType, ObjectTable, ObjectTableDefect, RunObject, ScalarForm, SlotObject,
};
#[cfg(feature = "std")]
pub use task_table::{ProgramInstanceEntry, TaskEntry, TaskTable};
#[cfg(feature = "std")]
pub use type_section::{
    ArrayDescriptor, FbTypeDescriptor, FieldEntry, FieldType, TypeSection, UserFbDescriptor,
    SLOT_BYTES,
};
#[cfg(feature = "std")]
pub use verify::{verify_stack_balance, StackImbalance};
#[cfg(feature = "std")]
pub use verify_temp_bufs::{verify_temp_buffer_bound, TempBufferOverrun};

// Spec conformance testing infrastructure (test-only)
#[cfg(test)]
mod spec_requirements {
    include!(concat!(env!("OUT_DIR"), "/spec_requirements.rs"));
}
#[cfg(test)]
mod debug_section_bytes;
#[cfg(test)]
mod enum_values_tests;
#[cfg(test)]
mod long_names_tests;
#[cfg(test)]
mod object_place_tests;
#[cfg(test)]
mod object_table_tests;
#[cfg(test)]
mod read_only_vars_tests;
#[cfg(test)]
mod spec_conformance;
#[cfg(test)]
mod spec_conformance_behavior_policies;
#[cfg(test)]
mod task_names_tests;

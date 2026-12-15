//! Tests of the renderer, split into focused modules to keep merge
//! conflicts local. Shared imports and helpers live in `common`; each
//! feature area has its own file. Adding tests for a new feature area =
//! a new file here plus one `mod` line.

mod common;

mod adr;
mod array_bound_expressions;
mod array_of_array_initializers;
mod array_of_structure_initializers;
mod array_subrange_element;
mod array_type_initializers;
mod case;
mod conditional_return;
mod configuration_globals;
mod constant_initializers;
mod constant_name_bounds;
mod constant_name_initializers;
mod continue_statement;
mod corpus;
mod declarations;
mod direct_address;
mod dotted_enum_value;
mod edge_inputs;
mod enable_names;
mod enum_value_expressions;
mod enums;
mod exit_return;
mod expression_types;
mod fb_inheritance;
mod function_call_statement;
mod function_without_return_type;
mod global_references;
mod global_variable_list;
mod inline_subrange;
mod interfaces;
mod keyword_names;
mod list_qualified_bounds;
mod method_call_expression;
mod methods;
mod mixed_vars;
mod named_array_initializers;
mod partial_access;
mod persistent_var;
mod pointer_to;
mod positional_prefix_call;
mod pou_header_semicolon;
mod program_members;
mod property;
mod qualified_function_names;
mod qualified_type_names;
mod radix_subrange_bound;
mod reference_to;
mod set_reset_bind;
mod sfc_action_qualifiers;
mod short_circuit;
mod string_literals;
mod struct_init_expressions;
mod subrange_return_type;
mod tc2_builtins_types;
mod tc2_math_calls;
mod tc2_utilities_calls;
mod this_super;
mod time_and_sizeof;
mod unary_plus;
mod union;
mod var_inst;

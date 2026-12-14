//! Tests of the parser, split into focused modules to keep merge
//! conflicts local. Shared imports and helpers live in `common`; each
//! feature area has its own file. Adding tests for a new feature area =
//! a new file here plus one `mod` line.

mod common;

mod array_bound_expressions;
mod array_of_array_initializers;
mod array_of_structure_initializers;
mod arrays;
mod base_body_call;
mod case;
mod comments_and_errors;
mod conditional_return;
mod constant_initializers;
mod constant_name_initializers;
mod continue_statement;
mod corpus;
mod daytime_fraction;
mod dialect_flags;
mod direct_address;
mod dotted_enum_value;
mod duration;
mod edge_inputs;
mod enum_value_expressions;
mod enums;
mod expression_spans;
mod fb_inheritance;
mod fb_member_order;
mod function_calls;
mod function_without_return_type;
mod global_initializers;
mod inline_subrange;
mod interfaces;
mod keyword_identifiers;
mod late_resolved_initializers;
mod literals;
mod located_globals;
mod member_qualifiers;
mod method_call_expression;
mod methods;
mod named_array_initializers;
mod partial_access;
mod persistent;
mod pointer_to;
mod pou_header_semicolon;
mod pragmas;
mod program_members;
mod property;
mod qualified_type_names;
mod radix_subrange_bound;
mod reference_to;
mod set_reset_bind;
mod sfc;
mod short_circuit;
mod struct_init_expressions;
mod tasks;
mod this_super;
mod time_functions;
mod type_alias;
mod types_and_returns;
mod unary_plus;
mod union;
mod var_declarations;
mod var_inst;
mod variable_spans;
mod whitespace;

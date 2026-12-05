//! Checks, before a container runs, that every `FB_CALL` in its code names a
//! function block the VM can run.
//!
//! An `FB_CALL` that names no block traps with `InvalidFbTypeId` when it runs,
//! which may be rounds after the program started, or never. A container
//! compiled for a VM that runs more standard blocks than this one, such as a
//! counter width this VM lacks, would then fail part way through a run. This
//! check makes it fail at load instead.

use ironplc_container::opcode::{self, decode_body};
use ironplc_container::{Container, FbTypeId};

use crate::error::Trap;
use crate::intrinsic_id::Intrinsic;

/// Checks that every `FB_CALL` in `container`'s code names a standard block
/// the VM runs natively, or a user-defined block in the container's type
/// section.
///
/// Returns `Err(Trap::InvalidFbTypeId)` naming the first type id that is
/// neither.
///
/// The walk of a function body stops at the first byte that does not decode
/// as an instruction, since the offsets after it are unknown. That byte traps
/// when it runs, as it would without this check.
pub(crate) fn validate_fb_call_types(container: &Container) -> Result<(), Trap> {
    let user_fb_types = container
        .type_section
        .as_ref()
        .map(|types| types.user_fb_types.as_slice())
        .unwrap_or_default();
    let is_known = |type_id: u16| {
        Intrinsic::of(type_id).is_some()
            || user_fb_types
                .iter()
                .any(|block| block.type_id == FbTypeId::new(type_id))
    };

    for function in &container.code.functions {
        let Some(bytecode) = container
            .code
            .get_function_bytecode(function.function_id)
        else {
            continue;
        };
        for instruction in decode_body(bytecode).map_while(Result::ok) {
            if instruction.opcode != opcode::FB_CALL {
                continue;
            }
            let Some(type_id) = instruction.operand(0).and_then(|id| u16::try_from(id).ok())
            else {
                continue;
            };
            if !is_known(type_id) {
                return Err(Trap::InvalidFbTypeId(FbTypeId::new(type_id)));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironplc_container::{fb_type, ContainerBuilder, FunctionId, UserFbDescriptor};

    /// A container whose scan function is `bytecode`, with a user-defined
    /// block of type id `0x1000` whose body is function 2.
    fn container_with_scan(bytecode: &[u8]) -> Container {
        ContainerBuilder::new()
            .num_variables(1)
            .data_region_bytes(80)
            .add_function(FunctionId::INIT, &[opcode::RET_VOID], 0, 1, 0)
            .add_function(FunctionId::SCAN, bytecode, 16, 1, 0)
            .add_function(FunctionId::new(2), &[opcode::RET_VOID], 0, 1, 0)
            .add_user_fb_type(UserFbDescriptor {
                type_id: FbTypeId::new(0x1000),
                function_id: FunctionId::new(2),
                var_offset: 0,
                num_fields: 1,
            })
            .init_function_id(FunctionId::INIT)
            .entry_function_id(FunctionId::SCAN)
            .max_call_depth(2)
            .build()
    }

    /// The bytecode of a call of the block of type id `type_id`.
    fn call_of(type_id: u16) -> Vec<u8> {
        let [low, high] = type_id.to_le_bytes();
        vec![
            opcode::FB_LOAD_INSTANCE,
            0x00,
            0x00,
            opcode::FB_CALL,
            low,
            high,
            opcode::POP,
            opcode::RET_VOID,
        ]
    }

    #[test]
    fn validate_fb_call_types_when_no_fb_call_then_ok() {
        let container = container_with_scan(&[opcode::RET_VOID]);

        assert_eq!(validate_fb_call_types(&container), Ok(()));
    }

    #[test]
    fn validate_fb_call_types_when_standard_or_user_block_then_ok() {
        for type_id in [fb_type::TON, fb_type::CTU_INT, fb_type::CTUD_ULINT, 0x1000] {
            let container = container_with_scan(&call_of(type_id));

            assert_eq!(validate_fb_call_types(&container), Ok(()), "{type_id:#06X}");
        }
    }

    #[test]
    fn validate_fb_call_types_when_no_block_has_type_then_invalid_fb_type_id() {
        let container = container_with_scan(&call_of(0x002F));

        assert_eq!(
            validate_fb_call_types(&container),
            Err(Trap::InvalidFbTypeId(FbTypeId::new(0x002F)))
        );
    }

    #[test]
    fn validate_fb_call_types_when_unknown_type_after_undecodable_byte_then_ok() {
        let mut bytecode = vec![0xFF];
        bytecode.extend(call_of(0x002F));
        let container = container_with_scan(&bytecode);

        assert_eq!(validate_fb_call_types(&container), Ok(()));
    }
}

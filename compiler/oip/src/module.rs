//! Composing the module: the prebuilt wrapper, with the payload placed in
//! the region it reserves for it (`specs/design/oip-controller-module.md`
//! §2.2).
//!
//! The wrapper reserves the payload's region and the I/O image as zeroed
//! statics, and exports the address of each as a global. Composing adds one
//! active data segment that writes the payload into its region when OIP
//! instantiates the module; nothing else in the wrapper changes.

use ironplc_oip_module::PAYLOAD_REGION_SIZE;
use wasmparser::{ExternalKind, Operator, Parser, Payload as Section};

/// The export that holds the address of the payload's region.
pub const PAYLOAD_EXPORT: &str = "oip_payload_region";
/// The export that holds the address of the I/O image.
pub const IMAGE_EXPORT: &str = "oip_image_region";

/// The largest `.wasm` file OIP loads.
pub const MAX_MODULE_SIZE: usize = 16 << 20;

const DATA_SECTION: u8 = 11;
const DATA_COUNT_SECTION: u8 = 12;
const CODE_SECTION: u8 = 10;

/// Why a module cannot be composed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModuleError {
    /// The wrapper is not a module this composer understands. A compiler
    /// defect: the wrapper is built with the compiler.
    Wrapper(String),
    /// The payload is larger than the region the wrapper reserves for it.
    PayloadTooLarge { size: usize },
    /// The composed module is larger than OIP loads.
    ModuleTooLarge { size: usize },
}

/// Where the wrapper's regions are in its memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Regions {
    pub payload: u32,
    pub image: u32,
}

/// The addresses of the regions `wrapper` reserves.
pub fn regions(wrapper: &[u8]) -> Result<Regions, ModuleError> {
    let bad = |e: wasmparser::BinaryReaderError| ModuleError::Wrapper(e.to_string());
    let mut globals: Vec<Option<u32>> = Vec::new();
    let mut exports: Vec<(String, u32)> = Vec::new();
    for section in Parser::new(0).parse_all(wrapper) {
        match section.map_err(bad)? {
            Section::ImportSection(reader) => {
                for imports in reader {
                    for import in imports.map_err(bad)? {
                        let (_, import) = import.map_err(bad)?;
                        if let wasmparser::TypeRef::Global(_) = import.ty {
                            globals.push(None);
                        }
                    }
                }
            }
            Section::GlobalSection(reader) => {
                for global in reader {
                    let global = global.map_err(bad)?;
                    let mut ops = global.init_expr.get_operators_reader();
                    let value = match ops.read().map_err(bad)? {
                        Operator::I32Const { value } => u32::try_from(value).ok(),
                        _ => None,
                    };
                    globals.push(value);
                }
            }
            Section::ExportSection(reader) => {
                for export in reader {
                    let export = export.map_err(bad)?;
                    if export.kind == ExternalKind::Global {
                        exports.push((export.name.to_string(), export.index));
                    }
                }
            }
            _ => {}
        }
    }
    let address = |name: &str| {
        exports
            .iter()
            .find(|(n, _)| n == name)
            .and_then(|(_, index)| globals.get(*index as usize).copied().flatten())
            .ok_or_else(|| ModuleError::Wrapper(format!("the wrapper does not export {name}")))
    };
    Ok(Regions {
        payload: address(PAYLOAD_EXPORT)?,
        image: address(IMAGE_EXPORT)?,
    })
}

/// `wrapper` with `payload` written into its payload region.
pub fn compose(wrapper: &[u8], payload: &[u8]) -> Result<Vec<u8>, ModuleError> {
    if payload.len() > PAYLOAD_REGION_SIZE {
        return Err(ModuleError::PayloadTooLarge {
            size: payload.len(),
        });
    }
    let regions = regions(wrapper)?;

    let mut segment = Vec::with_capacity(payload.len() + 16);
    // An active segment for memory 0, at `i32.const payload`.
    segment.push(0x00);
    segment.push(0x41);
    write_sleb(&mut segment, i64::from(regions.payload));
    segment.push(0x0B);
    write_uleb(&mut segment, payload.len() as u64);
    segment.extend_from_slice(payload);

    let sections = split_sections(wrapper)?;
    let mut out = wrapper[..8].to_vec();
    let mut added = false;
    for (id, content) in &sections {
        match *id {
            DATA_SECTION => {
                let (count, rest) = read_uleb(content)?;
                let mut body = Vec::with_capacity(content.len() + segment.len() + 5);
                write_uleb(&mut body, count + 1);
                body.extend_from_slice(rest);
                body.extend_from_slice(&segment);
                write_section(&mut out, DATA_SECTION, &body);
                added = true;
            }
            DATA_COUNT_SECTION => {
                let (count, _) = read_uleb(content)?;
                let mut body = Vec::new();
                write_uleb(&mut body, count + 1);
                write_section(&mut out, DATA_COUNT_SECTION, &body);
            }
            _ => {
                write_section(&mut out, *id, content);
                if *id == CODE_SECTION && !sections.iter().any(|(id, _)| *id == DATA_SECTION) {
                    let mut body = Vec::new();
                    write_uleb(&mut body, 1);
                    body.extend_from_slice(&segment);
                    write_section(&mut out, DATA_SECTION, &body);
                    added = true;
                }
            }
        }
    }
    if !added {
        return Err(ModuleError::Wrapper(
            "the wrapper has no code section".into(),
        ));
    }
    if out.len() > MAX_MODULE_SIZE {
        return Err(ModuleError::ModuleTooLarge { size: out.len() });
    }
    Ok(out)
}

/// The module's sections as (id, content), after its 8-byte header.
fn split_sections(wasm: &[u8]) -> Result<Vec<(u8, &[u8])>, ModuleError> {
    if wasm.len() < 8 || &wasm[..4] != b"\0asm" {
        return Err(ModuleError::Wrapper("not a WebAssembly module".into()));
    }
    let mut sections = Vec::new();
    let mut rest = &wasm[8..];
    while let Some((&id, after_id)) = rest.split_first() {
        let (size, after_size) = read_uleb(after_id)?;
        let size = usize::try_from(size)
            .ok()
            .filter(|size| *size <= after_size.len())
            .ok_or_else(|| ModuleError::Wrapper("a section runs past the end".into()))?;
        sections.push((id, &after_size[..size]));
        rest = &after_size[size..];
    }
    Ok(sections)
}

fn write_section(out: &mut Vec<u8>, id: u8, content: &[u8]) {
    out.push(id);
    write_uleb(out, content.len() as u64);
    out.extend_from_slice(content);
}

fn read_uleb(bytes: &[u8]) -> Result<(u64, &[u8]), ModuleError> {
    let mut value = 0u64;
    for (i, byte) in bytes.iter().enumerate().take(10) {
        value |= u64::from(byte & 0x7F) << (7 * i);
        if byte & 0x80 == 0 {
            return Ok((value, &bytes[i + 1..]));
        }
    }
    Err(ModuleError::Wrapper("a length is not LEB128".into()))
}

fn write_uleb(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let byte = (value & 0x7F) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn write_sleb(out: &mut Vec<u8>, mut value: i64) {
    loop {
        let byte = (value & 0x7F) as u8;
        value >>= 7;
        let done = (value == 0 && byte & 0x40 == 0) || (value == -1 && byte & 0x40 != 0);
        if done {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_uleb_when_read_back_then_same_value() {
        for value in [0u64, 1, 127, 128, 300, 16_777_216, u64::from(u32::MAX)] {
            let mut bytes = Vec::new();
            write_uleb(&mut bytes, value);
            assert_eq!(read_uleb(&bytes).unwrap().0, value);
        }
    }

    #[test]
    fn write_sleb_when_positive_with_high_bit_then_extra_byte() {
        let mut bytes = Vec::new();
        write_sleb(&mut bytes, 64);
        assert_eq!(bytes, [0xC0, 0x00]);
    }

    #[test]
    fn compose_when_not_wasm_then_wrapper_error() {
        assert!(matches!(
            compose(b"not wasm", b""),
            Err(ModuleError::Wrapper(_))
        ));
    }

    #[test]
    fn compose_when_payload_larger_than_region_then_payload_too_large() {
        let payload = vec![0u8; PAYLOAD_REGION_SIZE + 1];
        assert_eq!(
            compose(b"\0asm\x01\0\0\0", &payload),
            Err(ModuleError::PayloadTooLarge {
                size: PAYLOAD_REGION_SIZE + 1
            })
        );
    }
}

//! The payload `ironplcc` places in the module: the program's container and
//! the variables the I/O image holds.
//!
//! The format is the module's own (`specs/design/oip-controller-module.md`
//! §3). OIP never reads it, and the wrapper that decodes it is always the one
//! built with the `ironplcc` that encoded it, so it carries a version only to
//! fail plainly on a mismatch.

use crate::encoding::Encoding;

/// The payload's first four bytes.
pub const MAGIC: [u8; 4] = *b"IOPL";

/// The payload format this crate reads and writes.
pub const VERSION: u16 = 1;

/// The scope code of a global in the payload.
const GLOBAL_SCOPE: u16 = 0xFFFF;

/// Where a listed variable is declared, which says how the module finds it
/// (REQ-OIP-oip-module-052).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// A program variable of the program instance at this position in the
    /// task table, found with
    /// [`Variables::find_in`](ironplc_vm_variables::Variables::find_in).
    Instance(u16),
    /// A global, found with
    /// [`Variables::find`](ironplc_vm_variables::Variables::find).
    Global,
}

impl Scope {
    fn code(self) -> Result<u16, PayloadError> {
        match self {
            Scope::Global => Ok(GLOBAL_SCOPE),
            Scope::Instance(GLOBAL_SCOPE) => Err(PayloadError::TooLarge),
            Scope::Instance(position) => Ok(position),
        }
    }

    fn from_code(code: u16) -> Scope {
        if code == GLOBAL_SCOPE {
            Scope::Global
        } else {
            Scope::Instance(code)
        }
    }
}

/// A variable the I/O image holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageVariable {
    /// Where the variable is declared.
    pub scope: Scope,
    /// The variable's own name, which the lookup its scope names accepts.
    pub name: String,
    /// The offset of the variable's bytes from the start of the image.
    pub offset: u32,
    /// How the variable's value is stored there.
    pub encoding: Encoding,
}

/// The decoded payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Payload {
    /// The fuel the module gives initialization and each scan.
    pub fuel_per_scan: u64,
    /// The program's `.iplc` container.
    pub container: Vec<u8>,
    /// The variables the image holds, in manifest order.
    pub variables: Vec<ImageVariable>,
}

/// Why bytes are not a payload this version reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PayloadError {
    BadMagic,
    UnsupportedVersion(u16),
    Truncated,
    UnknownEncoding(u8),
    InvalidName,
    /// The payload holds more variables, or a longer name or container, than
    /// its length fields can count.
    TooLarge,
}

impl core::fmt::Display for PayloadError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            PayloadError::BadMagic => write!(f, "the payload does not start with IOPL"),
            PayloadError::UnsupportedVersion(v) => write!(f, "payload version {v} is not 1"),
            PayloadError::Truncated => write!(f, "the payload ends early"),
            PayloadError::UnknownEncoding(c) => write!(f, "unknown variable encoding {c}"),
            PayloadError::InvalidName => write!(f, "a variable name is not UTF-8"),
            PayloadError::TooLarge => write!(f, "the payload is too large to encode"),
        }
    }
}

impl Payload {
    /// The payload as bytes.
    pub fn encode(&self) -> Result<Vec<u8>, PayloadError> {
        let mut out = Vec::with_capacity(self.container.len() + 64);
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&VERSION.to_le_bytes());
        out.extend_from_slice(&self.fuel_per_scan.to_le_bytes());
        let container_len =
            u32::try_from(self.container.len()).map_err(|_| PayloadError::TooLarge)?;
        out.extend_from_slice(&container_len.to_le_bytes());
        out.extend_from_slice(&self.container);
        let count = u16::try_from(self.variables.len()).map_err(|_| PayloadError::TooLarge)?;
        out.extend_from_slice(&count.to_le_bytes());
        for variable in &self.variables {
            out.extend_from_slice(&variable.scope.code()?.to_le_bytes());
            let name_len =
                u16::try_from(variable.name.len()).map_err(|_| PayloadError::TooLarge)?;
            out.extend_from_slice(&name_len.to_le_bytes());
            out.extend_from_slice(variable.name.as_bytes());
            out.extend_from_slice(&variable.offset.to_le_bytes());
            let (code, length) = variable.encoding.code();
            out.push(code);
            out.extend_from_slice(&length.to_le_bytes());
        }
        Ok(out)
    }

    /// Decodes a payload. Bytes after its end are ignored, since the region
    /// that holds it is larger than any payload.
    pub fn decode(bytes: &[u8]) -> Result<Payload, PayloadError> {
        let mut r = Reader { bytes, at: 0 };
        if r.take(4)? != MAGIC {
            return Err(PayloadError::BadMagic);
        }
        let version = r.u16()?;
        if version != VERSION {
            return Err(PayloadError::UnsupportedVersion(version));
        }
        let fuel_per_scan = r.u64()?;
        let container_len = r.u32()? as usize;
        let container = r.take(container_len)?.to_vec();
        let count = r.u16()?;
        let mut variables = Vec::with_capacity(usize::from(count));
        for _ in 0..count {
            let scope = Scope::from_code(r.u16()?);
            let name_len = usize::from(r.u16()?);
            let name = core::str::from_utf8(r.take(name_len)?)
                .map_err(|_| PayloadError::InvalidName)?
                .to_string();
            let offset = r.u32()?;
            let code = r.take(1)?[0];
            let length = r.u16()?;
            let encoding =
                Encoding::from_code(code, length).ok_or(PayloadError::UnknownEncoding(code))?;
            variables.push(ImageVariable {
                scope,
                name,
                offset,
                encoding,
            });
        }
        Ok(Payload {
            fuel_per_scan,
            container,
            variables,
        })
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], PayloadError> {
        let end = self.at.checked_add(n).ok_or(PayloadError::Truncated)?;
        let slice = self
            .bytes
            .get(self.at..end)
            .ok_or(PayloadError::Truncated)?;
        self.at = end;
        Ok(slice)
    }

    fn u16(&mut self) -> Result<u16, PayloadError> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u64(&mut self) -> Result<u64, PayloadError> {
        let b = self.take(8)?;
        Ok(u64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn u32(&mut self) -> Result<u32, PayloadError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spec_test_macro::spec_test;

    fn payload() -> Payload {
        Payload {
            fuel_per_scan: 1234,
            container: vec![1, 2, 3, 4, 5],
            variables: vec![
                ImageVariable {
                    scope: Scope::Instance(0),
                    name: "Eye".into(),
                    offset: 0,
                    encoding: Encoding::Bool,
                },
                ImageVariable {
                    scope: Scope::Global,
                    name: "x".repeat(300),
                    offset: 8,
                    encoding: Encoding::Lreal,
                },
            ],
        }
    }

    #[spec_test(REQ_OIP_oip_module_050)]
    fn decode_when_encoded_then_same_payload() {
        let bytes = payload().encode().unwrap();
        assert_eq!(Payload::decode(&bytes).unwrap(), payload());
    }

    #[spec_test(REQ_OIP_oip_module_050)]
    fn decode_when_followed_by_zeros_then_same_payload() {
        let mut bytes = payload().encode().unwrap();
        bytes.extend_from_slice(&[0; 32]);
        assert_eq!(Payload::decode(&bytes).unwrap(), payload());
    }

    #[spec_test(REQ_OIP_oip_module_051)]
    fn decode_when_wrong_magic_then_error() {
        let mut bytes = payload().encode().unwrap();
        bytes[0] = b'X';
        assert_eq!(Payload::decode(&bytes), Err(PayloadError::BadMagic));
    }

    #[spec_test(REQ_OIP_oip_module_051)]
    fn decode_when_other_version_then_error() {
        let mut bytes = payload().encode().unwrap();
        bytes[4] = 2;
        assert_eq!(
            Payload::decode(&bytes),
            Err(PayloadError::UnsupportedVersion(2))
        );
    }

    #[spec_test(REQ_OIP_oip_module_051)]
    fn decode_when_length_past_end_then_truncated() {
        let bytes = payload().encode().unwrap();
        assert_eq!(
            Payload::decode(&bytes[..bytes.len() - 1]),
            Err(PayloadError::Truncated)
        );
    }

    #[spec_test(REQ_OIP_oip_module_051)]
    fn decode_when_all_zero_then_error() {
        assert_eq!(Payload::decode(&[0; 16]), Err(PayloadError::BadMagic));
    }

    #[spec_test(REQ_OIP_oip_module_052)]
    fn decode_when_scopes_encoded_then_instance_and_global_kept() {
        let decoded = Payload::decode(&payload().encode().unwrap()).unwrap();
        assert_eq!(decoded.variables[0].scope, Scope::Instance(0));
        assert_eq!(decoded.variables[1].scope, Scope::Global);
    }

    #[test]
    fn encode_when_instance_position_is_global_code_then_too_large() {
        let mut p = payload();
        p.variables[0].scope = Scope::Instance(0xFFFF);
        assert_eq!(p.encode(), Err(PayloadError::TooLarge));
    }
}

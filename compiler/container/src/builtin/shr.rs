//! The func_id block of `SHR` of a signed integer (ADR-0049): the operation
//! width and what a negative value does.
//!
//! See the sixth application in `specs/design/behavior-policies.md`.

use crate::policy::{BehaviorPolicy, ShrNegative};

/// The first func_id of the block.
const BASE: u16 = 0x0520;

/// The func_ids between one operation width and the next: the alternatives of
/// [`ShrNegative`], and two spare.
const WIDTH_STRIDE: u16 = 4;

/// The width a signed integer is shifted at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    /// `SINT`, `INT` and `DINT`.
    W32 = 0,
    /// `LINT`.
    W64 = 1,
}

/// The func_id of `SHR` of a signed integer of the operation width `width`,
/// a negative one handled as `negative` says.
pub fn func_id(width: Width, negative: ShrNegative) -> u16 {
    BASE + width as u16 * WIDTH_STRIDE + negative.index()
}

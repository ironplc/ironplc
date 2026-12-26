//! The storage of a temporal [`SemanticType`]: what its count is in, and the
//! bits that hold it.
//!
//! [`TemporalStorage::of`] decides the storage of every temporal type; this
//! only finds the family and width a semantic type is, so that analysis and
//! lowering read the storage from the one place.

use ironplc_dsl::common::ConstantKind;
use ironplc_dsl::temporal_storage::{TemporalFamily, TemporalPolicies, TemporalStorage};
use ironplc_dsl::time::{StoredCount, TemporalWidth};

use crate::semantic_type::{ByteSized, SemanticType};

impl SemanticType {
    /// The storage of the type under `policies`, when it is a time or a
    /// date.
    pub fn temporal_storage(&self, policies: TemporalPolicies) -> Option<TemporalStorage> {
        let (family, size) = match self {
            SemanticType::Time { size } => (TemporalFamily::Duration, size),
            SemanticType::TimeOfDay { size } => (TemporalFamily::TimeOfDay, size),
            SemanticType::Date { size } => (TemporalFamily::Date, size),
            SemanticType::DateAndTime { size } => (TemporalFamily::DateAndTime, size),
            _ => return None,
        };
        Some(TemporalStorage::of(family, width(size), policies))
    }

    /// The count a place of this type stores for the temporal literal
    /// `constant` under `policies`, when the type is a time or a date of the
    /// literal's family.
    pub fn temporal_count(
        &self,
        constant: &ConstantKind,
        policies: TemporalPolicies,
    ) -> Option<StoredCount> {
        let storage = self.temporal_storage(policies)?;
        let (family, nanoseconds) = constant.temporal_value()?;
        (family == storage.family).then(|| storage.count(nanoseconds))
    }
}

/// The member of a temporal family a type of `size` is.
pub(crate) fn width(size: &ByteSized) -> TemporalWidth {
    match size {
        ByteSized::B64 => TemporalWidth::Long,
        ByteSized::B8 | ByteSized::B16 | ByteSized::B32 => TemporalWidth::Short,
    }
}

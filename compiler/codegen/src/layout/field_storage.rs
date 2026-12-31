//! How the body of a user function block reaches the fields that have a
//! run of the data region of their own in each instance
//! (`held_instances.rs`), and the scratch slot each scope takes for a copy
//! into one (`declarations.rs`). Where each run is in an instance is
//! `instance_run.rs`'s to say; a body reaches it at the offset the field's
//! copy slot holds.

use ironplc_container::VarIndex;
use ironplc_ir::lowered::{TypeId, TypeKind};

use super::declarations::{needs_scratch, Layout, Placed, Storage};
use super::names::ScopeId;
use crate::access::Stored;
use crate::compile::FbFieldIndex;
use crate::held_instances::RegionField;

impl Layout {
    /// Records how each of `fields`, a string, structure or array field of
    /// the block whose body is compiled in `scope`, with its type and copy
    /// slot, is reached: in the run of the data region each instance keeps
    /// for it, at no one offset, whose offset the copy slot holds
    /// (`held_instances.rs`), with its array descriptors and, when it takes
    /// one, a scratch slot from `next` on, after the frame's other slots. A
    /// string is reached as the one element of an array of strings.
    /// The block's copy slots start at `field_var_off`. Returns each field's
    /// [`RegionField`] and the slot after the last scratch slot.
    pub(super) fn insert_field_storage(
        &mut self,
        storage: &mut Storage,
        scope: ScopeId,
        fields: Vec<(Stored, TypeId, VarIndex)>,
        field_var_off: VarIndex,
        mut next: VarIndex,
    ) -> Option<(Vec<RegionField>, VarIndex)> {
        let types = storage.region.lowering().types();
        let mut regions = Vec::with_capacity(fields.len());
        for (stored, ty, index) in fields {
            let Stored::Field(_, field) = stored else {
                return None;
            };
            let index_in_block =
                FbFieldIndex::try_from(index.raw().checked_sub(field_var_off.raw())?).ok()?;
            if let Some(TypeKind::String(shape)) = types.kind(ty) {
                let string = storage.descriptors.string_field(*shape)?;
                regions.push(RegionField {
                    field,
                    index: index_in_block,
                    desc_index: string.desc_index,
                    string: true,
                });
                self.string_fields.insert(scope, stored, string);
                continue;
            }
            let scratch = if needs_scratch(types, ty) {
                let scratch = self.counter.slot(usize::from(next.raw()));
                next = self.counter.after(next);
                Some(scratch)
            } else {
                None
            };
            let placed = Placed {
                index,
                start: None,
                scratch,
            };
            self.insert_storage(storage, scope, stored, ty, placed)?;
            let desc_index = match (
                self.struct_vars.get(&stored),
                self.struct_array_vars.get(&stored),
                self.array_vars.get(&stored),
            ) {
                (Some(structure), _, _) => structure.desc_index,
                (None, Some(array), _) => array.desc_index,
                (None, None, Some(array)) => array.desc_index,
                (None, None, None) => return None,
            };
            regions.push(RegionField {
                field,
                index: index_in_block,
                desc_index,
                string: false,
            });
        }
        Some((regions, next))
    }

    /// Gives `scope` the scratch slot a copy into the structure or array a
    /// field of an instance holds takes the field's data offset in, at
    /// `next`, when `region_fields` says a reachable block has such a field;
    /// and returns the slot after it.
    pub(super) fn insert_region_scratch(
        &mut self,
        scope: ScopeId,
        region_fields: bool,
        next: VarIndex,
    ) -> VarIndex {
        if !region_fields {
            return next;
        }
        let scratch = self.counter.slot(usize::from(next.raw()));
        self.region_scratch.insert(scope, scratch);
        self.counter.after(next)
    }

    /// The scratch slot a copy of an inherited method takes at `next`, as
    /// its method takes one of its own ([`Self::insert_region_scratch`]),
    /// and the slot after it; none, and `next`, when no scope takes one.
    /// The program's scope, which is laid out first, takes one when every
    /// scope does.
    pub(super) fn copy_region_scratch(&mut self, next: VarIndex) -> (Option<VarIndex>, VarIndex) {
        if !self.region_scratch.contains_key(&self.program) {
            return (None, next);
        }
        let scratch = self.counter.slot(usize::from(next.raw()));
        (Some(scratch), self.counter.after(next))
    }
}

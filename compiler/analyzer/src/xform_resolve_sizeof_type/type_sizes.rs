//! The size in bytes that `SIZEOF` gives a type, elementary or declared by
//! the program.
//!
//! The size is the one TwinCAT gives, so that an array sized from it
//! matches TwinCAT's (ADR-0036). It is computed from the type declarations
//! themselves, because an array's bound is resolved before the type
//! environment exists. IronPLC's own storage (an 8-byte slot per structure
//! field, ADR-0026) plays no part.
//!
//! A structure is laid out as CODESYS and TwinCAT document
//! (`specs/design/pointer-memory-model.md`): each member starts at a multiple
//! of its alignment, which is an elementary type's size, and the structure
//! is padded to a multiple of its largest member's. The structure's
//! `{attribute 'pack_mode'}` limits the alignment, to
//! [`DEFAULT_PACKING`] without one.
//!
//! The vendors do not document two alignments, which [`Alignment`] keeps as
//! a range: a `WSTRING`'s, and that of a structure with a `pack_mode` inside
//! one that is packed less closely. A structure whose layout depends on which
//! it is has no size here. Nor has a type whose size IronPLC does not know
//! for certain: a `BIT`, a `UNION`, a reference, a function block. Each is
//! reported as not supported rather than given a size that might differ from
//! TwinCAT's.
//!
//! A `STRING` without a length has the default length that the behavior
//! policy selects (ADR-0049), 80 characters under the `twincat` profile, as
//! it does where it is stored.

use std::collections::HashMap;

use ironplc_dsl::common::*;
use ironplc_dsl::core::Id;
use ironplc_parser::options::CompilerOptions;

use crate::semantic_type::SemanticType;
use crate::type_environment::elementary_type;
use crate::xform_resolve_constant_expressions;

/// How deeply type declarations may name one another before the sizing
/// gives up, as a guard against a cycle the toposort reports later.
const MAX_DEPTH: usize = 32;

/// Why a type has no size here: the part of the type that IronPLC does not
/// size, to follow "SIZEOF of".
pub(crate) type UnsizedPart = String;

/// The most bytes that the start of a member is aligned to in a structure
/// without a `pack_mode`: 8 in TwinCAT 3. In CODESYS it is 4 or 8 "depending
/// on the device description", and a program for a device where it is 4 can
/// say so with the attribute.
const DEFAULT_PACKING: u128 = 8;

/// A type's size and what its start is aligned to in a structure.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Layout {
    size: u128,
    align: Alignment,
}

impl Layout {
    fn scalar(size: u128) -> Self {
        Layout {
            size,
            align: Alignment::exactly(size),
        }
    }
}

/// What a value starts at a multiple of, in bytes: a power of two between
/// `least` and `most`, which are the same where the vendors document it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Alignment {
    least: u128,
    most: u128,
}

impl Alignment {
    fn exactly(align: u128) -> Self {
        Alignment {
            least: align,
            most: align,
        }
    }

    /// The alignment in a structure that aligns to at most `packing` bytes.
    fn within(self, packing: u128) -> Self {
        Alignment {
            least: self.least.min(packing),
            most: self.most.min(packing),
        }
    }

    /// The alignment of what holds a value of each.
    fn max(self, other: Self) -> Self {
        Alignment {
            least: self.least.max(other.least),
            most: self.most.max(other.most),
        }
    }

    /// The first aligned offset from `offset`, or `None` if it depends on
    /// which alignment it is.
    fn next(self, offset: u128) -> Option<u128> {
        let aligned = offset.checked_next_multiple_of(self.least)?;
        aligned.is_multiple_of(self.most).then_some(aligned)
    }
}

fn unsupported<T>(reason: impl Into<UnsizedPart>) -> Result<T, UnsizedPart> {
    Err(reason.into())
}

/// The type declarations of a library, by name, for sizing.
#[derive(Debug, Default)]
pub(crate) struct TypeSizes {
    /// The declarations, with the string lengths and array bounds that name
    /// constants resolved to literals. One that is not a literal is not
    /// known here.
    types: HashMap<Id, DataTypeDeclarationKind>,
    /// How many characters a string declared without a length holds.
    default_string_length: u16,
}

impl TypeSizes {
    /// The sizes of what `declarations` (see [`type_declarations`]) declares,
    /// compiled with `options`.
    pub(super) fn of(declarations: &Library, options: &CompilerOptions) -> Self {
        let types = resolved(declarations.clone(), options)
            .elements
            .into_iter()
            .filter_map(|element| match element {
                LibraryElementKind::DataTypeDeclaration(decl) => {
                    Some((decl.type_name().id.clone(), decl))
                }
                _ => None,
            })
            .collect();
        TypeSizes {
            types,
            default_string_length: options.policy_default_string_length,
        }
    }

    /// Whether `name` is a type the program declares.
    pub(super) fn declares(&self, name: &Id) -> bool {
        self.types.contains_key(name)
    }

    /// The size in bytes TwinCAT gives `type_name`.
    pub(crate) fn size_of(&self, type_name: &TypeName) -> Result<i128, UnsizedPart> {
        let layout = self.named(type_name, 0)?;
        i128::try_from(layout.size).or_else(|_| too_large())
    }

    fn named(&self, type_name: &TypeName, depth: usize) -> Result<Layout, UnsizedPart> {
        if let Ok(elementary) = ElementaryTypeName::try_from(&type_name.id) {
            return self.elementary(&elementary);
        }
        match self.types.get(&type_name.id) {
            Some(decl) => self.declaration(decl, depth + 1),
            // A function block, an interface or a type IronPLC provides.
            None => unsupported(format!("'{}', which IronPLC does not size", type_name.id)),
        }
    }

    fn declaration(
        &self,
        decl: &DataTypeDeclarationKind,
        depth: usize,
    ) -> Result<Layout, UnsizedPart> {
        if depth > MAX_DEPTH {
            return unsupported("types that name one another too deeply");
        }
        match decl {
            DataTypeDeclarationKind::Enumeration(decl) => {
                match (&decl.spec_init.underlying_type, &decl.spec_init.spec) {
                    (Some(underlying), _) => self.elementary(underlying),
                    (None, SpecificationKind::Named(other)) => self.named(other, depth),
                    (None, SpecificationKind::Inline(_)) => Ok(default_enumeration()),
                }
            }
            DataTypeDeclarationKind::Subrange(decl) => match &decl.spec {
                SpecificationKind::Inline(spec) => self.elementary(&spec.type_name),
                SpecificationKind::Named(other) => self.named(other, depth),
            },
            DataTypeDeclarationKind::Simple(decl) => self.initializer(&decl.spec_and_init, depth),
            DataTypeDeclarationKind::Array(decl) => self.array(&decl.spec, depth),
            DataTypeDeclarationKind::Structure(decl) => match decl.layout {
                MemberLayout::Sequential => self.structure(decl, depth),
                MemberLayout::Overlapping => {
                    unsupported(format!("the union '{}'", decl.type_name.id))
                }
            },
            DataTypeDeclarationKind::StructureInitialization(decl) => {
                self.named(&decl.init.type_name, depth)
            }
            DataTypeDeclarationKind::String(decl) => self.string(&decl.width, Some(&decl.length)),
            DataTypeDeclarationKind::Reference(decl) => {
                unsupported(format!("the reference type '{}'", decl.type_name.id))
            }
            DataTypeDeclarationKind::LateBound(decl) => self.named(&decl.base_type_name, depth),
        }
    }

    /// The layout of the type a declaration's initializer gives it.
    fn initializer(
        &self,
        init: &InitialValueAssignmentKind,
        depth: usize,
    ) -> Result<Layout, UnsizedPart> {
        match init {
            InitialValueAssignmentKind::Simple(init) => self.named(&init.type_name, depth),
            InitialValueAssignmentKind::SimpleExpr(init) => self.named(&init.type_name, depth),
            InitialValueAssignmentKind::String(init) => {
                self.string(&init.width, init.length.as_ref())
            }
            InitialValueAssignmentKind::StringExpr(init) => {
                self.string(&init.width, init.length.as_ref())
            }
            InitialValueAssignmentKind::EnumeratedValues(_) => Ok(default_enumeration()),
            InitialValueAssignmentKind::EnumeratedType(init) => self.named(&init.type_name, depth),
            InitialValueAssignmentKind::Subrange(init) => match &init.spec {
                SpecificationKind::Inline(spec) => self.elementary(&spec.type_name),
                SpecificationKind::Named(other) => self.named(other, depth),
            },
            InitialValueAssignmentKind::Structure(init) => self.named(&init.type_name, depth),
            InitialValueAssignmentKind::Array(init) => self.array(&init.spec, depth),
            InitialValueAssignmentKind::LateResolvedType(init) => {
                self.named(&init.type_name, depth)
            }
            InitialValueAssignmentKind::FunctionBlock(_)
            | InitialValueAssignmentKind::FunctionBlockCall(_) => unsupported("a function block"),
            InitialValueAssignmentKind::Interface(_) => unsupported("an interface"),
            InitialValueAssignmentKind::Reference(_) => unsupported("a reference"),
            InitialValueAssignmentKind::None(_) => unsupported("a member without a type"),
        }
    }

    fn array(&self, spec: &ArraySpecificationKind, depth: usize) -> Result<Layout, UnsizedPart> {
        let subranges = match spec {
            SpecificationKind::Named(other) => return self.named(other, depth),
            SpecificationKind::Inline(subranges) => subranges,
        };
        if subranges.ref_to.is_some() {
            return unsupported("a reference");
        }
        let element = match &subranges.type_name {
            ArrayElementType::Named(name) => self.named(name, depth)?,
            ArrayElementType::String(spec) => self.string(&spec.width, spec.length.as_ref())?,
            ArrayElementType::WString(spec) => self.string(&spec.width, spec.length.as_ref())?,
            ArrayElementType::Subrange(spec) => self.elementary(&spec.type_name)?,
        };
        let ArrayBounds::Fixed(ranges) = &subranges.bounds else {
            return unsupported("a variable-length array");
        };
        let mut size = element.size;
        for range in ranges {
            let count = bound(&range.end)?
                .checked_sub(bound(&range.start)?)
                .and_then(|last| last.checked_add(1))
                .map_or_else(too_large, Ok)?;
            let count =
                u128::try_from(count).or_else(|_| unsupported("an array with no elements"))?;
            size = size.checked_mul(count).map_or_else(too_large, Ok)?;
        }
        Ok(Layout {
            size,
            align: element.align,
        })
    }

    /// The layout of an elementary type: the bytes of the width it states,
    /// and one byte for a `BOOL`.
    fn elementary(&self, elementary: &ElementaryTypeName) -> Result<Layout, UnsizedPart> {
        match elementary {
            ElementaryTypeName::BOOL => Ok(Layout::scalar(1)),
            ElementaryTypeName::STRING => self.string(&StringType::String, None),
            ElementaryTypeName::WSTRING => self.string(&StringType::WString, None),
            ElementaryTypeName::BIT => unsupported("a BIT member"),
            with_width => {
                let name = TypeName::from_id(&with_width.as_id());
                match elementary_type(&name).and_then(SemanticType::bit_width) {
                    Some(bits) => Ok(Layout::scalar(u128::from(bits / 8))),
                    None => unsupported(format!("'{name}', which IronPLC does not size")),
                }
            }
        }
    }

    fn string(
        &self,
        width: &StringType,
        length: Option<&IntegerRef>,
    ) -> Result<Layout, UnsizedPart> {
        let length = match length {
            Some(IntegerRef::Literal(literal)) => literal.value,
            Some(IntegerRef::Constant(_)) => {
                return unsupported("a string length that is not known")
            }
            None => u128::from(self.default_string_length),
        };
        let unit = match width {
            StringType::String => 1,
            StringType::WString => 2,
        };
        let size = length
            .checked_add(1)
            .and_then(|units| units.checked_mul(unit))
            .map_or_else(too_large, Ok)?;
        // The vendors document that strings are "always at byte addresses",
        // and not whether that includes a `WSTRING`.
        let align = Alignment {
            least: 1,
            most: unit,
        };
        Ok(Layout { size, align })
    }

    fn structure(&self, decl: &StructureDeclaration, depth: usize) -> Result<Layout, UnsizedPart> {
        let name = &decl.type_name.id;
        let packing = packing(decl)?;
        let mut size: u128 = 0;
        let mut align = Alignment::exactly(1);
        for element in &decl.elements {
            let member = self.initializer(&element.init, depth)?;
            let Some(start) = member.align.within(packing).next(size) else {
                return unsupported(format!(
                    "the structure '{name}', where IronPLC does not know the padding before '{}'",
                    element.name
                ));
            };
            size = start.checked_add(member.size).map_or_else(too_large, Ok)?;
            align = align.max(member.align);
        }
        let Some(size) = align.within(packing).next(size) else {
            return unsupported(format!(
                "the structure '{name}', where IronPLC does not know the padding at the end"
            ));
        };
        // Inside a structure that is packed less closely, a `pack_mode` might
        // or might not limit where this one starts.
        let align = Alignment {
            least: align.least.min(packing),
            ..align
        };
        Ok(Layout { size, align })
    }
}

/// The most bytes that the start of a member of `decl` is aligned to, by the
/// values that CODESYS and TwinCAT document for `pack_mode`.
fn packing(decl: &StructureDeclaration) -> Result<u128, UnsizedPart> {
    match decl.pack_mode.as_deref() {
        None => Ok(DEFAULT_PACKING),
        Some("0" | "1") => Ok(1),
        Some("2") => Ok(2),
        Some("4") => Ok(4),
        Some("8") => Ok(8),
        Some(other) => unsupported(format!(
            "the structure '{}', whose pack_mode '{other}' IronPLC does not know",
            decl.type_name.id
        )),
    }
}

/// The type declarations of `lib` and the declarations of the constants that
/// they can name, which are those outside every POU.
pub(super) fn type_declarations(lib: &Library) -> Library {
    let elements = lib
        .elements
        .iter()
        .filter(|element| {
            matches!(
                element,
                LibraryElementKind::DataTypeDeclaration(_)
                    | LibraryElementKind::GlobalVarDeclarations(_)
                    | LibraryElementKind::GlobalVariableList(_)
                    | LibraryElementKind::ConfigurationDeclaration(_)
            )
        })
        .cloned()
        .collect();
    Library { elements }
}

/// `declarations` with the lengths and bounds that name constants resolved by
/// the pass that resolves them everywhere else. What that pass reports is
/// dropped, as it reports the same of the whole library.
fn resolved(declarations: Library, options: &CompilerOptions) -> Library {
    let options = CompilerOptions {
        allow_constant_type_params: true,
        ..*options
    };
    xform_resolve_constant_expressions::apply(declarations, &options)
        .map(|(resolved, _)| resolved)
        .unwrap_or_default()
}

fn too_large<T>() -> Result<T, UnsizedPart> {
    unsupported("a type too large to size")
}

fn bound(bound: &SignedIntegerRef) -> Result<i128, UnsizedPart> {
    let SignedIntegerRef::Literal(literal) = bound else {
        return unsupported("an array bound that is not known");
    };
    let value = i128::try_from(literal.value.value).or_else(|_| too_large())?;
    Ok(if literal.is_neg { -value } else { value })
}

/// An enumeration that names no underlying type is an `INT`, in TwinCAT
/// and in IronPLC (REQ-LOW-lowering-190).
fn default_enumeration() -> Layout {
    Layout::scalar(2)
}

#[cfg(test)]
mod tests;

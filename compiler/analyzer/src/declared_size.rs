//! The size in bytes that `SIZEOF` gives a type named in a constant
//! expression: an array bound (`ARRAY[0..SIZEOF(ST_Rec) - 1] OF BYTE`) or a
//! `VAR CONSTANT` initializer (`K : UDINT := SIZEOF(LREAL);`). The type is
//! one the program declares or an elementary one.
//!
//! The size is the one TwinCAT gives, so that an array sized from it
//! matches TwinCAT's (ADR-0036). It is computed from the type declarations
//! themselves, because a bound is resolved before the type environment
//! exists. IronPLC's own storage (an 8-byte slot per structure field,
//! ADR-0026) plays no part.
//!
//! A structure is sized only when its layout needs no padding: every
//! member starts at a multiple of its natural alignment (its size, for an
//! elementary type; one byte for a `STRING`, two for a `WSTRING`; the
//! element's, for an array; the largest member's, for a structure), and
//! the size is a multiple of the structure's alignment. Such a layout is
//! the same under every `{attribute 'pack_mode'}`, since each packing
//! aligns to a divisor of the natural alignment, so the attribute, which
//! IronPLC does not read, cannot change the size. A structure that would
//! need padding is not sized; neither is a type whose TwinCAT size IronPLC
//! does not know for certain: a `BIT`, a `UNION`, a reference, a function
//! block. Each is reported as not supported rather than given a size that
//! might differ from TwinCAT's.
//!
//! A `STRING` without a length has the default length that the behavior
//! policy selects (ADR-0049), 80 characters under the `twincat` profile, as
//! it does where it is stored.

use std::collections::HashMap;

use ironplc_dsl::common::*;
use ironplc_dsl::core::Id;
use ironplc_dsl::textual::*;
use ironplc_parser::options::CompilerOptions;

use crate::constant_reference::ConstantReference;
use crate::semantic_type::SemanticType;
use crate::symbol_environment::{ScopeKind, SymbolEnvironment};
use crate::type_environment::elementary_type;
use crate::xform_resolve_symbol_and_function_environment::declared_names;

/// How deeply type declarations may name one another before the sizing
/// gives up, as a guard against a cycle the toposort reports later.
const MAX_DEPTH: usize = 32;

/// What a `SIZEOF` that may be a constant asks the size of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SizeofOperand<'a> {
    /// A bare name (`ST_Rec`), which means a type unless a variable hides it.
    Name(&'a Id),
    /// An elementary type (`LREAL`), whose name is a keyword.
    Type(&'a TypeName),
}

/// What `kind` asks the size of, when `kind` is exactly `SIZEOF` of a bare
/// name or of an elementary type, written without a library prefix.
pub(crate) fn sizeof_operand(kind: &ExprKind) -> Option<SizeofOperand<'_>> {
    let ExprKind::Function(function) = kind else {
        return None;
    };
    if function.qualifier.is_some() || function.name != Id::from("SIZEOF") {
        return None;
    }
    match function.param_assignment.as_slice() {
        [ParamAssignmentKind::PositionalInput(input)] => match &input.expr.kind {
            ExprKind::TypeName(type_name) => Some(SizeofOperand::Type(type_name)),
            kind => match ConstantReference::of(kind)? {
                ConstantReference::Bare(name) => Some(SizeofOperand::Name(name)),
                ConstantReference::InList { .. } | ConstantReference::Field { .. } => None,
            },
        },
        _ => None,
    }
}

/// The constants that a string length or an array bound of a type
/// declaration can name, as the pass that asks for a size knows them.
pub(crate) trait ConstantValues {
    /// The value of `constant`, when it is known.
    fn value(&self, constant: &ConstantRef) -> Option<u128>;
}

/// Why a type has no size here.
#[derive(Debug, PartialEq)]
pub(crate) enum SizeError {
    /// The name does not mean a type the program declares, where it is
    /// written.
    NotAType,
    /// The type's TwinCAT size is not one IronPLC computes; the reason says
    /// which part of the type it is.
    Unsupported(String),
}

/// A type's size and the alignment its natural layout gives it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Layout {
    size: u128,
    align: u128,
}

impl Layout {
    fn scalar(size: u128) -> Self {
        Layout { size, align: size }
    }
}

fn signed(value: &SignedInteger) -> i128 {
    let magnitude = value.value.value as i128;
    if value.is_neg {
        -magnitude
    } else {
        magnitude
    }
}

fn unsupported<T>(reason: impl Into<String>) -> Result<T, SizeError> {
    Err(SizeError::Unsupported(reason.into()))
}

/// The type declarations of a library, by name, for sizing.
pub(crate) struct DeclaredSizes {
    types: HashMap<Id, DataTypeDeclarationKind>,
    /// What each scope declares, as a variable hides a type of its name
    /// (`specs/design/variable-binding.md`, section 6).
    names: SymbolEnvironment,
    /// How many characters a string declared without a length holds.
    default_string_length: u16,
}

impl DeclaredSizes {
    /// The type declarations `lib` holds, compiled with `options`.
    pub(crate) fn of(lib: &Library, options: &CompilerOptions) -> Self {
        let types = lib
            .elements
            .iter()
            .filter_map(|element| match element {
                LibraryElementKind::DataTypeDeclaration(decl) => {
                    Some((decl.type_name().id.clone(), decl.clone()))
                }
                _ => None,
            })
            .collect();
        DeclaredSizes {
            types,
            names: declared_names(lib),
            default_string_length: options.policy_default_string_length,
        }
    }

    /// The size in bytes TwinCAT gives the type that `operand`, written in
    /// the scope `from`, means.
    pub(crate) fn size_of(
        &self,
        operand: SizeofOperand,
        from: &ScopeKind,
        constants: &dyn ConstantValues,
    ) -> Result<u128, SizeError> {
        let sizer = Sizer {
            types: &self.types,
            constants,
            default_string_length: self.default_string_length,
        };
        let layout = match operand {
            SizeofOperand::Type(type_name) => sizer.named(type_name, 0)?,
            SizeofOperand::Name(name) => {
                if self.names.resolve_variable(name, from).declared().is_some() {
                    return Err(SizeError::NotAType);
                }
                let decl = self.types.get(name).ok_or(SizeError::NotAType)?;
                sizer.declaration(decl, 0)?
            }
        };
        Ok(layout.size)
    }
}

struct Sizer<'a> {
    types: &'a HashMap<Id, DataTypeDeclarationKind>,
    constants: &'a dyn ConstantValues,
    default_string_length: u16,
}

impl Sizer<'_> {
    fn named(&self, type_name: &TypeName, depth: usize) -> Result<Layout, SizeError> {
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
    ) -> Result<Layout, SizeError> {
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
    ) -> Result<Layout, SizeError> {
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

    fn array(&self, spec: &ArraySpecificationKind, depth: usize) -> Result<Layout, SizeError> {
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
            let count = self.bound(&range.end)? - self.bound(&range.start)? + 1;
            let count = u128::try_from(count)
                .map_err(|_| SizeError::Unsupported("an array with no elements".into()))?;
            size = size
                .checked_mul(count)
                .ok_or_else(|| SizeError::Unsupported("an array too large to size".into()))?;
        }
        Ok(Layout {
            size,
            align: element.align,
        })
    }

    fn bound(&self, bound: &SignedIntegerRef) -> Result<i128, SizeError> {
        let value = match bound {
            SignedIntegerRef::Literal(literal) => Some(signed(literal)),
            SignedIntegerRef::Typed(typed) => Some(signed(&typed.value)),
            SignedIntegerRef::Constant(constant) => {
                self.constants.value(constant).map(|value| value as i128)
            }
            // Evaluated by the pass that asks, in the order of the library.
            SignedIntegerRef::Expression(_) => None,
        };
        value.ok_or_else(|| SizeError::Unsupported("an array bound that is not known".into()))
    }

    /// The layout of an elementary type: the bytes of the width it states,
    /// and one byte for a `BOOL`.
    fn elementary(&self, elementary: &ElementaryTypeName) -> Result<Layout, SizeError> {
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

    fn string(&self, width: &StringType, length: Option<&IntegerRef>) -> Result<Layout, SizeError> {
        let length = match length {
            Some(IntegerRef::Literal(literal)) => literal.value,
            Some(IntegerRef::Constant(constant)) => {
                self.constants.value(constant).ok_or_else(|| {
                    SizeError::Unsupported("a string length that is not known".into())
                })?
            }
            // Evaluated by the pass that asks, in the order of the library.
            Some(IntegerRef::Expression(_)) => {
                return unsupported("a string length written as an expression")
            }
            None => u128::from(self.default_string_length),
        };
        let unit = match width {
            StringType::String => 1,
            StringType::WString => 2,
        };
        Ok(Layout {
            size: unit * (length + 1),
            align: unit,
        })
    }

    fn structure(&self, decl: &StructureDeclaration, depth: usize) -> Result<Layout, SizeError> {
        let mut size: u128 = 0;
        let mut align: u128 = 1;
        for element in &decl.elements {
            let member = self.initializer(&element.init, depth)?;
            if !size.is_multiple_of(member.align) {
                return unsupported(format!(
                    "the structure '{}', whose member '{}' needs padding before it",
                    decl.type_name.id, element.name
                ));
            }
            size += member.size;
            align = align.max(member.align);
        }
        if !size.is_multiple_of(align) {
            return unsupported(format!(
                "the structure '{}', which needs padding at its end",
                decl.type_name.id
            ));
        }
        Ok(Layout { size, align })
    }
}

/// An enumeration that names no underlying type is an `INT`, in TwinCAT
/// and in IronPLC (REQ-LOW-lowering-190).
fn default_enumeration() -> Layout {
    Layout::scalar(2)
}

#[cfg(test)]
mod tests;

//! Transformation rule that resolves declarations and builds
//! a type environment for all types in the source. This rule
//! handles types that are:
//!
//! * defined in the language
//! * defined by particular implementations
//! * defined by users
//!
//! This rules also transforms late bound declarations (those
//! that are ambiguous during parsing).
//!
//! The transformation succeeds when all data type declarations
//! resolve to a declared type.
use crate::intermediates::*;
use crate::semantic_type::SemanticType;
use crate::type_environment::TypeEnvironment;
use ironplc_dsl::common::*;
use ironplc_dsl::core::Located;
use ironplc_dsl::diagnostic::{Diagnostic, Label};
use ironplc_dsl::fold::Fold;
use ironplc_problems::Problem;

/// Populates the type environment (this also transforms late bound
/// declarations).
///
/// Problems are returned as diagnostics alongside the library rather than
/// failing the pass, so that every other declaration still resolves. A
/// declaration that cannot be resolved is left as written and its type is not
/// registered. For a repeated type or function block name the environment
/// keeps the first declaration.
pub fn apply(
    lib: Library,
    type_environment: &mut TypeEnvironment,
) -> Result<(Library, Vec<Diagnostic>), Vec<Diagnostic>> {
    let mut diagnostics = vec![];
    let elements = lib
        .elements
        .into_iter()
        .map(|element| {
            type_environment
                .fold_library_element_kind(element.clone())
                .unwrap_or_else(|diagnostic| {
                    diagnostics.push(diagnostic);
                    element
                })
        })
        .collect();
    diagnostics.extend(type_environment.take_duplicates());
    Ok((Library { elements }, diagnostics))
}

impl TypeEnvironment {
    fn transform_late_bound_declaration(
        &mut self,
        node: LateBoundDeclaration,
    ) -> Result<DataTypeDeclarationKind, Diagnostic> {
        // At this point we should have a type for the late bound declaration
        // so we can replace the late bound declaration with the correct type
        let existing = self.get(&node.base_type_name).ok_or_else(|| {
            Diagnostic::problem(
                Problem::ParentTypeNotDeclared,
                Label::span(node.data_type_name.span(), "Type alias"),
            )
            .with_secondary(Label::span(node.base_type_name.span(), "Base type"))
        })?;

        if existing.representation.is_primitive() {
            Ok(DataTypeDeclarationKind::Simple(SimpleDeclaration {
                type_name: node.data_type_name,
                spec_and_init: InitialValueAssignmentKind::Simple(SimpleInitializer {
                    type_name: node.base_type_name,
                    initial_value: None,
                }),
            }))
        } else {
            match existing.representation {
                SemanticType::Enumeration { .. } => Ok(DataTypeDeclarationKind::Enumeration(
                    EnumerationDeclaration {
                        type_name: node.data_type_name,
                        spec_init: EnumeratedSpecificationInit {
                            spec: SpecificationKind::Named(node.base_type_name),
                            default: None,
                            underlying_type: None,
                        },
                    },
                )),
                // A name for a structure or a union is a structure
                // initialization with no element values either way; the
                // layout comes with the base type.
                SemanticType::Structure {
                    fields: _,
                    layout: _,
                } => Ok(DataTypeDeclarationKind::StructureInitialization(
                    StructureInitializationTypeDeclaration {
                        type_name: node.data_type_name,
                        init: StructureInitializationDeclaration {
                            type_name: node.base_type_name,
                            elements_init: vec![],
                        },
                    },
                )),
                SemanticType::Array { .. } | SemanticType::VariableLengthArray { .. } => {
                    Ok(DataTypeDeclarationKind::Array(ArrayDeclaration {
                        type_name: node.data_type_name,
                        spec: SpecificationKind::Named(node.base_type_name),
                        init: vec![],
                    }))
                }
                SemanticType::Subrange { .. } => {
                    Ok(DataTypeDeclarationKind::Subrange(SubrangeDeclaration {
                        type_name: node.data_type_name,
                        spec: SpecificationKind::Named(node.base_type_name),
                        default: None,
                    }))
                }
                SemanticType::Reference { .. } => {
                    // Reference type alias: treat as a simple alias
                    Ok(DataTypeDeclarationKind::Reference(
                        ironplc_dsl::common::ReferenceDeclaration {
                            type_name: node.data_type_name,
                            target: ironplc_dsl::common::ReferenceTarget::Named(
                                node.base_type_name,
                            ),
                            // Resolved alias; original surface keyword not preserved.
                            syntax: ironplc_dsl::common::RefSyntax::RefTo,
                        },
                    ))
                }
                // A function block is a POU (Program Organization Unit), not a TYPE
                // declaration, so it should never appear here.
                // If we reach this branch, it indicates a bug in the compiler.
                SemanticType::FunctionBlock { .. } => Err(Diagnostic::internal_error()),
                // An alias of an interface type (`TYPE T : I_X; END_TYPE`)
                // is not supported yet.
                SemanticType::Interface { .. } => {
                    Err(Diagnostic::todo_with_type(&node.base_type_name))
                }
                // Primitive types are handled by the is_primitive() check above,
                // so reaching this branch indicates a bug in the compiler
                SemanticType::Bool
                | SemanticType::Int { .. }
                | SemanticType::UInt { .. }
                | SemanticType::Real { .. }
                | SemanticType::Bytes { .. }
                | SemanticType::Time { .. }
                | SemanticType::Date { .. }
                | SemanticType::TimeOfDay { .. }
                | SemanticType::DateAndTime { .. }
                | SemanticType::String { .. } => Err(Diagnostic::internal_error()),
            }
        }
    }
}

/// Declares `alias` as an alias of `base`, a type that must already be
/// known: the alias has the same attributes as its base.
fn insert_alias_of_known(
    env: &mut TypeEnvironment,
    alias: &TypeName,
    base: &TypeName,
) -> Result<(), Diagnostic> {
    if env.get(base).is_none() {
        return Err(Diagnostic::problem(
            Problem::ParentTypeNotDeclared,
            Label::span(alias.span(), "Derived type"),
        )
        .with_secondary(Label::span(base.span(), "Base type")));
    }
    env.insert_alias(alias, base)
}

impl Fold<Diagnostic> for TypeEnvironment {
    fn fold_simple_declaration(
        &mut self,
        node: SimpleDeclaration,
    ) -> Result<SimpleDeclaration, Diagnostic> {
        // A simple declaration consists of a type name followed by specification/initialization.
        match &node.spec_and_init {
            InitialValueAssignmentKind::None(source_span) => {
                // Simple declarations must have a type specification
                // Example: TYPE MY_TYPE : INT; END_TYPE (valid)
                // Example: TYPE MY_TYPE; END_TYPE (invalid - this case)
                return Err(Diagnostic::problem(
                    Problem::InvalidSimpleTypeDecl,
                    Label::span(node.type_name.span(), "Type declaration"),
                )
                .with_secondary(Label::span(
                    source_span.clone(),
                    "Type specification required (e.g., ': INT')",
                )));
            }
            InitialValueAssignmentKind::Simple(simple_initializer) => {
                insert_alias_of_known(self, &node.type_name, &simple_initializer.type_name)?;
            }
            // A default written as a constant expression (`TYPE MyInt :
            // UDINT := C;`) names its base type as a literal default does.
            // The fold, which runs after this pass, settles the value.
            InitialValueAssignmentKind::SimpleExpr(simple_expr_initializer) => {
                insert_alias_of_known(self, &node.type_name, &simple_expr_initializer.type_name)?;
            }
            InitialValueAssignmentKind::String(string_initializer) => {
                self.insert_type(&node.type_name, string::from(string_initializer));
            }
            InitialValueAssignmentKind::EnumeratedValues(enumerated_values_initializer) => {
                let default = enumerated_values_initializer
                    .initial_value
                    .as_ref()
                    .map(|value| &value.value);
                let attributes =
                    enumeration::try_from_values(enumerated_values_initializer, default, None)?;
                self.insert_type(&node.type_name, attributes);
            }
            InitialValueAssignmentKind::EnumeratedType(_enumerated_initial_value_assignment) => {
                // I don't think this is needed because this should refer to a declared type, not declare a type.
            }
            InitialValueAssignmentKind::FunctionBlock(fb_init) => {
                // Handle function block type aliases like: TYPE MyFBAlias : ExistingFB := (input := 10); END_TYPE
                // This creates an alias to an existing function block type
                if self.get(&fb_init.type_name).is_none() {
                    return Err(Diagnostic::problem(
                        Problem::ParentTypeNotDeclared,
                        Label::span(node.type_name.span(), "Function block type alias"),
                    )
                    .with_secondary(Label::span(fb_init.type_name.span(), "Base type")));
                }
                self.insert_alias(&node.type_name, &fb_init.type_name)?;
            }
            // Only the type resolver produces an interface initializer, and
            // only for variables, so a type declaration never has one.
            InitialValueAssignmentKind::Interface(_) => return Err(Diagnostic::internal_error()),
            InitialValueAssignmentKind::FunctionBlockCall(fb_call) => {
                // The call-style FB initializer (`X : FB(args)`) is only
                // produced by the parser for VAR declarations, not type
                // declarations, so this arm is effectively unreachable here.
                // Handle it like the FunctionBlock alias arm for robustness:
                // treat it as an alias to the referenced FB type, ignoring
                // the (codegen-unsupported) constructor arguments.
                if self.get(&fb_call.type_name).is_none() {
                    return Err(Diagnostic::problem(
                        Problem::ParentTypeNotDeclared,
                        Label::span(node.type_name.span(), "Function block type alias"),
                    )
                    .with_secondary(Label::span(fb_call.type_name.span(), "Base type")));
                }
                self.insert_alias(&node.type_name, &fb_call.type_name)?;
            }
            InitialValueAssignmentKind::Subrange(subrange) => {
                // Handle subrange specifications like: TYPE MY_RANGE : INT (1..100); END_TYPE
                let result = subrange::try_from(&node.type_name, &subrange.spec, self)?;
                match result {
                    TypeResolution::Type(attributes) => {
                        self.insert_type(&node.type_name, attributes);
                    }
                    TypeResolution::Alias(base_type_name) => {
                        self.insert_alias(&node.type_name, &base_type_name)?;
                    }
                }
            }
            InitialValueAssignmentKind::Structure(structure_init) => {
                // Handle structure type aliases like: TYPE MyAlias : ExistingStruct := (field := 10); END_TYPE
                // This creates an alias to an existing structure type
                if self.get(&structure_init.type_name).is_none() {
                    return Err(Diagnostic::problem(
                        Problem::ParentTypeNotDeclared,
                        Label::span(node.type_name.span(), "Structure type alias"),
                    )
                    .with_secondary(Label::span(structure_init.type_name.span(), "Base type")));
                }
                self.insert_alias(&node.type_name, &structure_init.type_name)?;
            }
            InitialValueAssignmentKind::Array(array_init) => {
                // Handle array specifications like: TYPE MY_ARRAY : ARRAY [1..10] OF INT; END_TYPE
                let result = array::try_from(&node.type_name, &array_init.spec, self)?;
                match result {
                    TypeResolution::Type(attributes) => {
                        self.insert_type(&node.type_name, attributes);
                        self.record_declared_array_element(&node.type_name, &array_init.spec);
                    }
                    TypeResolution::Alias(base_type_name) => {
                        self.insert_alias(&node.type_name, &base_type_name)?;
                    }
                }
            }
            InitialValueAssignmentKind::Reference(_) => {
                // Reference types are not resolved through simple declarations
            }
            InitialValueAssignmentKind::LateResolvedType(_type_name) => {
                return Err(Diagnostic::internal_error());
            }
            // A string type is declared through `StringDeclaration`, so a
            // simple declaration never holds a string initializer written
            // as an expression.
            InitialValueAssignmentKind::StringExpr(_) => {
                return Err(Diagnostic::internal_error());
            }
        }

        Ok(node)
    }

    fn fold_enumeration_declaration(
        &mut self,
        node: EnumerationDeclaration,
    ) -> Result<EnumerationDeclaration, Diagnostic> {
        // Enumeration declaration can define a set of values
        // or rename another enumeration.
        match &node.spec_init.spec {
            SpecificationKind::Named(base_type_name) => {
                // Alias of another enumeration: base must already exist because we sort the items
                let Some(base) = self.get(base_type_name) else {
                    return Err(Diagnostic::problem(
                        Problem::ParentEnumNotDeclared,
                        Label::span(node.type_name.span(), "Enumeration"),
                    )
                    .with_secondary(Label::span(base_type_name.span(), "Base type name")));
                };
                let default = node.spec_init.default.as_ref().map(|value| &value.value);
                let attributes = enumeration::alias_of(base, default);
                self.insert_alias_with(&node.type_name, base_type_name, attributes);
            }
            SpecificationKind::Inline(spec_values) => {
                let attributes = enumeration::try_from_values(
                    spec_values,
                    node.spec_init.default.as_ref().map(|value| &value.value),
                    node.spec_init.underlying_type.as_ref(),
                )?;
                self.insert_type(&node.type_name, attributes);
            }
        }

        Ok(node)
    }

    fn fold_string_declaration(
        &mut self,
        node: StringDeclaration,
    ) -> Result<StringDeclaration, Diagnostic> {
        self.insert_type(&node.type_name, string::from_decl(&node));
        Ok(node)
    }

    fn fold_structure_declaration(
        &mut self,
        node: StructureDeclaration,
    ) -> Result<StructureDeclaration, Diagnostic> {
        // Use the structure processing module to create the structure type
        let attrs = crate::intermediates::structure::try_from(&node, self)?;
        self.insert_type(&node.type_name, attrs);
        Ok(node)
    }

    fn fold_structure_initialization_type_declaration(
        &mut self,
        node: StructureInitializationTypeDeclaration,
    ) -> Result<StructureInitializationTypeDeclaration, Diagnostic> {
        // The declared type has the fields of its base; the element values
        // it gives are defaults, which the initial value resolver applies.
        insert_alias_of_known(self, &node.type_name, &node.init.type_name)?;
        Ok(node)
    }

    fn fold_subrange_declaration(
        &mut self,
        node: SubrangeDeclaration,
    ) -> Result<SubrangeDeclaration, Diagnostic> {
        let result = subrange::try_from(&node.type_name, &node.spec, self)?;

        match result {
            TypeResolution::Type(attributes) => {
                self.insert_type(&node.type_name, attributes);
            }
            TypeResolution::Alias(base_type_name) => {
                self.insert_alias(&node.type_name, &base_type_name)?;
            }
        }

        Ok(node)
    }

    fn fold_array_declaration(
        &mut self,
        node: ArrayDeclaration,
    ) -> Result<ArrayDeclaration, Diagnostic> {
        // Use the array processing module to create the array type
        let result = array::try_from(&node.type_name, &node.spec, self)?;

        match result {
            TypeResolution::Type(attributes) => {
                self.insert_type(&node.type_name, attributes);
                self.record_declared_array_element(&node.type_name, &node.spec);
            }
            TypeResolution::Alias(base_type_name) => {
                self.insert_alias(&node.type_name, &base_type_name)?;
            }
        }

        Ok(node)
    }

    fn fold_reference_declaration(
        &mut self,
        node: ReferenceDeclaration,
    ) -> Result<ReferenceDeclaration, Diagnostic> {
        let target_type = self.resolve_reference_target(&node.type_name, &node.target)?;

        let attrs = crate::type_attributes::TypeAttributes::new(SemanticType::Reference {
            target_type: Box::new(target_type),
        });
        self.insert_type(&node.type_name, attrs);
        // The target by id, for a target the representation does not
        // identify: a reference type (`TYPE RR : REF_TO IntRef`) or one
        // spelled in place (`TYPE RR : REF_TO REF_TO INT`).
        if let Some(target) = self.reference_target_id(&node.target) {
            self.record_declared_reference_target(&node.type_name, target);
        }
        Ok(node)
    }

    fn fold_function_block_declaration(
        &mut self,
        node: FunctionBlockDeclaration,
    ) -> Result<FunctionBlockDeclaration, Diagnostic> {
        // Register the user-defined function block in the type environment
        // so that variable declarations like `myFb : MY_FB` resolve to
        // SemanticType::FunctionBlock, just like stdlib FBs. Its fields are
        // its variables, whose types are not resolved yet:
        // `xform_resolve_decl_types` records them in the environment once
        // they are, never in the block's type.
        let attrs = crate::type_attributes::TypeAttributes::new(SemanticType::FunctionBlock {
            name: node.name.to_string(),
        });
        self.insert_type(&node.name, attrs);
        if let Some(oop) = &node.oop {
            let supertypes = oop.base.iter().chain(&oop.implements).cloned().collect();
            self.insert_supertypes(&node.name, supertypes);
        }

        Ok(node)
    }

    fn fold_interface_declaration(
        &mut self,
        node: InterfaceDeclaration,
    ) -> Result<InterfaceDeclaration, Diagnostic> {
        // Register the interface name as a known type so that variables
        // declared with an interface type (e.g. `comm : I_Comm;`) resolve.
        let attrs = crate::type_attributes::TypeAttributes::new(SemanticType::Interface {
            name: node.name.to_string(),
        });
        self.insert_supertypes(&TypeName::from_id(&node.name), node.extends.clone());
        self.insert_type(&TypeName::from_id(&node.name), attrs);
        Ok(node)
    }

    fn fold_data_type_declaration_kind(
        &mut self,
        node: DataTypeDeclarationKind,
    ) -> Result<DataTypeDeclarationKind, Diagnostic> {
        // Although most of the folding is handled by element-specific methods,
        // we need to handle folding of late bound at declaration kind level
        // because this will change the type of the declaration.
        match node {
            DataTypeDeclarationKind::LateBound(lb) => {
                let result = self.transform_late_bound_declaration(lb)?;
                result.recurse_fold(self)
            }
            _ => node.recurse_fold(self),
        }
    }

    fn fold_library_element_kind(
        &mut self,
        node: LibraryElementKind,
    ) -> Result<LibraryElementKind, Diagnostic> {
        match node {
            LibraryElementKind::DataTypeDeclaration(kind) => {
                let kind = self.fold_data_type_declaration_kind(kind)?;
                Ok(LibraryElementKind::DataTypeDeclaration(kind))
            }
            LibraryElementKind::FunctionBlockDeclaration(fb) => {
                let fb = self.fold_function_block_declaration(fb)?;
                Ok(LibraryElementKind::FunctionBlockDeclaration(fb))
            }
            _ => node.recurse_fold(self),
        }
    }
}

#[cfg(test)]
mod tests;

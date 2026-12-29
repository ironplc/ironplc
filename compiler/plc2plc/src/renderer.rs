//! Output writer for IEC61131-3 language elements. The writer transform
//! a parsed library into text.
//!
//! The writer is useful for debugging the parser and to understand the
//! internal representation.

use dsl::configuration::LocatedVarInit;
use ironplc_dsl::common::*;
use ironplc_dsl::core::Id;
use ironplc_dsl::member_qualifier::MemberQualifiers;
use ironplc_dsl::time::*;
use ironplc_dsl::{diagnostic::Diagnostic, visitor::Visitor};
use paste::paste;

use crate::type_comment::{self, TypeNamer};

/// Defines a macro for creating a comma separated list of items where
/// each item in the list is created by visiting the item.
macro_rules! visit_comma_separated {
    ($self:ident, $iter:expr, $struct_name:ident) => {
        paste! {
            {
                let mut it = $iter.peekable();
                while let Some(item) = it.next() {
                    $self.[<visit_ $struct_name:snake>](item)?;
                    if it.peek().is_some() {
                        $self.write_ws(",");
                    }
                }
            }
        }
    };
}

macro_rules! write_period_separated {
    ($self:ident, $iter:expr) => {
        paste! {
            {
                let mut it = $iter.peekable();
                while let Some(item) = it.next() {
                    $self.write(item);
                    if it.peek().is_some() {
                        $self.write(".");
                    }
                }
            }
        }
    };
}

/// Renders `lib`. With `type_name`, each expression is followed by a comment
/// giving the type the analyzer recorded for it (see `type_comment`).
pub fn apply(lib: &Library, type_name: Option<TypeNamer>) -> Result<String, Vec<Diagnostic>> {
    let mut visitor = LibraryRenderer::new(type_name);
    visitor
        .walk(lib)
        .map(|_| visitor.buffer)
        .map_err(|e| vec![e])
}

struct LibraryRenderer<'a> {
    buffer: String,
    indents: usize,
    /// Names a type for the comment after each expression; `None` renders
    /// no comments.
    type_name: Option<TypeNamer<'a>>,
}

impl<'a> LibraryRenderer<'a> {
    fn new(type_name: Option<TypeNamer<'a>>) -> Self {
        Self {
            buffer: String::new(),
            indents: 0,
            type_name,
        }
    }

    fn write(&mut self, val: &str) {
        self.buffer.push_str(val);
    }

    fn write_qualifiers(&mut self, qualifiers: &MemberQualifiers) {
        for qualifier in qualifiers.iter() {
            self.write_ws(qualifier.kind.keyword());
        }
    }

    /// Writes a string type with its length (`STRING[20]`, or a constant's
    /// name in the brackets), as a variable, a structure element, an array
    /// element or a function's return type declares it.
    fn write_string_spec(
        &mut self,
        width: &StringType,
        length: Option<&IntegerRef>,
    ) -> Result<(), Diagnostic> {
        self.write_ws(width.keyword());

        if let Some(length) = length {
            self.write_ws("[");
            self.visit_integer_ref(length)?;
            self.write_ws("]");
        }

        Ok(())
    }

    /// Writes a type name as the source wrote it, with its library prefix.
    /// Raw writes around the `.`, since `write_ws` would put a space after it.
    fn write_type_name(&mut self, name: &TypeName) {
        let mut parts = name.prefix.iter().chain(std::iter::once(&name.id));
        if let Some(first) = parts.next() {
            self.write_ws(first.original().as_str());
        }
        for part in parts {
            self.write(".");
            self.write(part.original().as_str());
        }
    }

    fn write_ws(&mut self, val: &str) {
        if self.buffer.ends_with('\n') {
            self.buffer.push_str("   ".repeat(self.indents).as_str());
        } else if !self.buffer.ends_with(' ') && !self.buffer.is_empty() {
            self.buffer.push(' ');
        }
        self.buffer.push_str(val);
    }

    /// Writes the members of a structure or function block initializer in
    /// parentheses.
    fn write_members(&mut self, members: &[StructureElementInit]) -> Result<(), Diagnostic> {
        self.write_ws("(");
        visit_comma_separated!(self, members.iter(), StructureElementInit);
        self.write_ws(")");
        Ok(())
    }

    /// Writes the elements of an array initializer in brackets.
    fn write_elements(&mut self, elements: &[ArrayInitialElementKind]) -> Result<(), Diagnostic> {
        self.write_ws("[");
        visit_comma_separated!(self, elements.iter(), ArrayInitialElementKind);
        self.write_ws("]");
        Ok(())
    }

    fn newline(&mut self) {
        self.buffer.push('\n');
    }

    /// Writes the reference-type keyword for the given surface syntax:
    /// `REF_TO` for IEC, `REFERENCE TO` / `POINTER TO` for the
    /// TwinCAT/CODESYS variants.
    fn write_ref_keyword(&mut self, syntax: &RefSyntax) {
        match syntax {
            RefSyntax::RefTo => self.write_ws("REF_TO"),
            RefSyntax::ReferenceTo => {
                self.write_ws("REFERENCE");
                self.write_ws("TO");
            }
            RefSyntax::PointerTo => {
                self.write_ws("POINTER");
                self.write_ws("TO");
            }
        }
    }

    fn indent(&mut self) {
        self.indents += 1;
    }

    /// Writes a statement that is a keyword alone, such as `RETURN;`.
    fn write_keyword_statement(&mut self, keyword: &str) -> Result<(), Diagnostic> {
        self.write_ws(keyword);
        self.write_ws(";");
        self.newline();
        Ok(())
    }

    fn outdent(&mut self) {
        self.indents -= 1;
    }

    fn visit_function_return_type(&mut self, node: &FunctionReturnType) -> Result<(), Diagnostic> {
        match node {
            FunctionReturnType::Named(tn) => self.visit_type_name(tn)?,
            FunctionReturnType::String(spec) | FunctionReturnType::WString(spec) => {
                self.write_string_spec(&spec.width, spec.length.as_ref())?
            }
            FunctionReturnType::Subrange(subrange) => subrange.spec.recurse_visit(self)?,
            FunctionReturnType::Reference(reference) => {
                self.write_ref_keyword(&reference.spec.syntax);
                self.visit_reference_target(&reference.spec.target)?
            }
        }
        Ok(())
    }

    fn write_declaration_qualifier(&mut self, qualifier: &DeclarationQualifier) {
        match qualifier {
            DeclarationQualifier::Unspecified => {}
            DeclarationQualifier::Constant => self.write_ws("CONSTANT"),
            DeclarationQualifier::Retain => self.write_ws("RETAIN"),
            DeclarationQualifier::NonRetain => self.write_ws("NON_RETAIN"),
            DeclarationQualifier::Persistent => self.write_ws("PERSISTENT"),
            DeclarationQualifier::RetainPersistent => {
                self.write_ws("RETAIN");
                self.write_ws("PERSISTENT");
            }
        }
    }

    /// Writes one `name : initializer;` line, without the enclosing block.
    fn write_var_decl_line(&mut self, node: &VarDecl) -> Result<(), Diagnostic> {
        match &node.identifier {
            VariableIdentifier::Symbol(id) => {
                self.visit_id(id)?;
            }
            VariableIdentifier::Direct(direct) => {
                self.visit_direct_variable_identifier(direct)?;
            }
        }

        self.write_ws(":");
        self.visit_initial_value_assignment_kind(&node.initializer)?;
        if let Some(edge) = &node.edge {
            self.write_ws(match edge {
                EdgeDirection::Rising => "R_EDGE",
                EdgeDirection::Falling => "F_EDGE",
            });
        }

        self.write(";");
        self.newline();
        Ok(())
    }

    /// Writes the `VAR_GLOBAL` block of a `CONFIGURATION`, a `RESOURCE` or a
    /// named global variable list.
    ///
    /// The grammar allows one block there, and the parser copies the block's
    /// qualifier onto each declaration, so parsed text renders as one block.
    /// Declarations from PLCopen XML can mix qualifiers, which one block
    /// cannot say: each run of a qualifier gets its own block rather than a
    /// qualifier it did not have. Writes nothing when there are none.
    fn write_global_var_blocks(&mut self, vars: &[VarDecl]) -> Result<(), Diagnostic> {
        for block in vars.chunk_by(|a, b| a.qualifier == b.qualifier) {
            let Some(first) = block.first() else {
                continue;
            };

            self.write_ws("VAR_GLOBAL");
            self.write_declaration_qualifier(&first.qualifier);
            self.newline();

            self.indent();
            for var in block {
                self.write_var_decl_line(var)?;
            }
            self.outdent();

            self.write_ws("END_VAR");
            self.newline();
        }
        Ok(())
    }

    fn render_data_source_kind(
        &mut self,
        source: &dsl::configuration::DataSourceKind,
    ) -> Result<(), Diagnostic> {
        match source {
            dsl::configuration::DataSourceKind::Constant(constant) => {
                self.visit_constant_kind(constant)?;
            }
            dsl::configuration::DataSourceKind::GlobalVarReference(gvr) => {
                if let Some(resource_name) = &gvr.resource_name {
                    self.visit_id(resource_name)?;
                    self.write(".");
                }
                self.visit_id(&gvr.global_var_name)?;
                if let Some(structure_element) = &gvr.structure_element_name {
                    self.write(".");
                    self.visit_id(structure_element)?;
                }
            }
        }
        Ok(())
    }

    /// Renders the `name : associations END_STEP` tail shared by
    /// `INITIAL_STEP` and `STEP`; the caller writes the keyword.
    fn write_step_body(&mut self, node: &dsl::sfc::Step) -> Result<(), Diagnostic> {
        self.visit_id(&node.name)?;
        self.write_ws(":");
        self.newline();

        self.indent();
        for elem in node.action_associations.iter() {
            self.visit_action_association(elem)?;
            self.newline();
        }
        self.outdent();

        self.write_ws("END_STEP");
        self.newline();
        Ok(())
    }

    /// Renders the variable blocks and statements of a method or a property
    /// accessor; the caller writes the header and the closing keyword.
    fn render_callable_body(
        &mut self,
        variables: &[VarDecl],
        body: &[dsl::textual::StmtKind],
    ) -> Result<(), Diagnostic> {
        if !variables.is_empty() {
            self.indent();
            for item in variables.iter() {
                self.visit_var_decl(item)?;
            }
            self.outdent();
            self.newline();
        }

        self.indent();
        for stmt in body.iter() {
            self.visit_stmt_kind(stmt)?;
        }
        self.outdent();
        Ok(())
    }

    /// Renders `METHOD qualifiers name (: return_type)?` and ends the line.
    fn render_method_header(
        &mut self,
        qualifiers: &MemberQualifiers,
        name: &Id,
        return_type: &Option<FunctionReturnType>,
    ) -> Result<(), Diagnostic> {
        self.write_ws("METHOD");
        self.write_qualifiers(qualifiers);
        self.visit_id(name)?;
        if let Some(return_type) = return_type {
            self.write_ws(":");
            self.visit_function_return_type(return_type)?;
        }
        self.newline();
        Ok(())
    }

    /// Renders `PROPERTY qualifiers name : type` and ends the line.
    fn render_property_header(
        &mut self,
        qualifiers: &MemberQualifiers,
        name: &Id,
        property_type: &FunctionReturnType,
    ) -> Result<(), Diagnostic> {
        self.write_ws("PROPERTY");
        self.write_qualifiers(qualifiers);
        self.visit_id(name)?;
        self.write_ws(":");
        self.visit_function_return_type(property_type)?;
        self.newline();
        Ok(())
    }
}

impl Visitor<Diagnostic> for LibraryRenderer<'_> {
    type Value = ();

    fn visit_expr(&mut self, node: &dsl::textual::Expr) -> Result<Self::Value, Diagnostic> {
        let Some(type_name) = self.type_name else {
            return node.recurse_visit(self);
        };
        // A conversion is written as its operand, without the operand's own
        // comment: the conversion's comment names the operand's type too.
        let written = match &node.kind {
            dsl::textual::ExprKind::ImplicitConversion(conversion) => &conversion.value,
            _ => node,
        };
        // Parenthesised so the comment on the operand and the comment on the
        // operation are not written side by side.
        let parenthesise = matches!(
            written.kind,
            dsl::textual::ExprKind::UnaryOp(_) | dsl::textual::ExprKind::Deref(_)
        );
        if parenthesise {
            self.write_ws("(");
        }
        self.visit_expr_kind(&written.kind)?;
        if parenthesise {
            self.write_ws(")");
        }
        self.write_ws(&type_comment::comment(node, type_name));
        Ok(())
    }

    fn visit_id(&mut self, node: &Id) -> Result<Self::Value, Diagnostic> {
        // TODO this is the wrong case
        self.write_ws(node.original().as_str());
        Ok(())
    }

    fn visit_integer(&mut self, node: &Integer) -> Result<Self::Value, Diagnostic> {
        self.write_ws(node.value.to_string().as_str());
        Ok(())
    }

    // 2.1.2.
    fn visit_signed_integer(
        &mut self,
        node: &ironplc_dsl::common::SignedInteger,
    ) -> Result<Self::Value, Diagnostic> {
        if node.is_neg {
            // The sign belongs to the literal, so the separating space goes
            // before it, never between it and the digits.
            self.write_ws("-");
            self.write(node.value.value.to_string().as_str());
            return Ok(());
        }
        self.visit_integer(&node.value)
    }

    fn visit_typed_integer(&mut self, node: &TypedInteger) -> Result<Self::Value, Diagnostic> {
        self.write_ws(&node.to_string());
        Ok(())
    }

    // The type prefix is part of the value's meaning: `r := INT#100` and
    // `r := 100` need not both be accepted.
    fn visit_integer_literal(&mut self, node: &IntegerLiteral) -> Result<Self::Value, Diagnostic> {
        self.write_ws(&node.to_string());
        Ok(())
    }

    fn visit_real_literal(&mut self, node: &RealLiteral) -> Result<Self::Value, Diagnostic> {
        self.write_ws(&node.to_string());
        Ok(())
    }

    fn visit_boolean_literal(&mut self, node: &BooleanLiteral) -> Result<Self::Value, Diagnostic> {
        let val = match node.value {
            Boolean::True => "BOOL#TRUE",
            Boolean::False => "BOOL#FALSE",
        };
        self.write_ws(val);
        Ok(())
    }

    // Each literal's `Display` is its source spelling: `$`-escaped strings in
    // the delimiter of their width, and every temporal literal with the prefix
    // of the type it names. Writing the 32-bit prefix for all of them narrowed
    // the type on round trip -- `LTIME#30d` came back as `TIME#2592000000ms`,
    // which is a different type and, since that count does not fit a `TIME`,
    // no longer compiles.

    fn visit_character_string_literal(
        &mut self,
        node: &CharacterStringLiteral,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_ws(&node.to_string());
        Ok(())
    }

    fn visit_duration_literal(
        &mut self,
        node: &DurationLiteral,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_ws(&node.to_string());
        Ok(())
    }

    fn visit_time_of_day_literal(
        &mut self,
        node: &TimeOfDayLiteral,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_ws(&node.to_string());
        Ok(())
    }

    fn visit_date_literal(&mut self, node: &DateLiteral) -> Result<Self::Value, Diagnostic> {
        self.write_ws(&node.to_string());
        Ok(())
    }

    fn visit_date_and_time_literal(
        &mut self,
        node: &DateAndTimeLiteral,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_ws(&node.to_string());
        Ok(())
    }

    fn visit_bit_string_literal(
        &mut self,
        node: &BitStringLiteral,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_ws(&node.to_string());
        Ok(())
    }

    // 2.3.3.1
    fn visit_data_type_declaration_kind(
        &mut self,
        node: &DataTypeDeclarationKind,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_ws("TYPE");
        self.newline();

        self.indent();
        node.recurse_visit(self)?;
        self.write_ws(";");
        self.outdent();
        self.newline();

        self.write_ws("END_TYPE");
        self.newline();
        Ok(())
    }

    fn visit_late_bound_declaration(
        &mut self,
        node: &LateBoundDeclaration,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_type_name(&node.data_type_name)?;

        self.write_ws(":");

        self.visit_type_name(&node.base_type_name)
    }

    fn visit_simple_declaration(
        &mut self,
        node: &SimpleDeclaration,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_type_name(&node.type_name)?;

        self.write_ws(":");

        self.visit_initial_value_assignment_kind(&node.spec_and_init)
    }

    fn visit_enumeration_declaration(
        &mut self,
        node: &EnumerationDeclaration,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_type_name(&node.type_name)?;

        self.write_ws(":");

        self.visit_enumerated_specification_init(&node.spec_init)
    }

    fn visit_enumerated_specification_init(
        &mut self,
        node: &EnumeratedSpecificationInit,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_enumerated_specification_kind(&node.spec)?;

        // CODESYS/TwinCAT enum base-type suffix, e.g. `(A, B) BYTE;`.
        if let Some(underlying_type) = &node.underlying_type {
            self.write_ws(&underlying_type.to_string());
        }

        if let Some(default) = &node.default {
            self.write_ws(":=");
            self.visit_enumerated_value(default)?;
        }

        Ok(())
    }

    fn visit_enumerated_specification_values(
        &mut self,
        node: &EnumeratedSpecificationValues,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_ws("(");

        visit_comma_separated!(self, node.values.iter(), EnumeratedValue);

        self.write_ws(")");
        Ok(())
    }

    fn visit_type_name(&mut self, node: &TypeName) -> Result<Self::Value, Diagnostic> {
        if node.prefix.is_empty() {
            return self.visit_id(&node.id);
        }
        self.write_type_name(node);
        Ok(())
    }

    fn visit_enumerated_value(
        &mut self,
        node: &EnumeratedValue,
    ) -> Result<Self::Value, Diagnostic> {
        // Matches visit_structured_variable's pattern: a raw write around
        // `#` since visit_id's write_ws would insert an unwanted space
        // (this was a pre-existing bug -- COLOR#RED rendered as
        // "COLOR RED", found while adding explicit_value rendering below).
        match &node.type_name {
            Some(type_name) => {
                self.write_type_name(type_name);
                // TwinCAT rejects `#` between an enumeration and its value, so the
                // spelling the source used is the one written back.
                self.write(if node.dotted { "." } else { "#" });
                self.write(node.value.original().as_str());
            }
            None => self.visit_id(&node.value)?,
        }

        // CODESYS/TwinCAT explicit per-member enum value, e.g.
        // `Type_UNDEFINED := 0`. Only ever set on a member in an enum
        // declaration's value list, never on a reference (default value,
        // case label, expression).
        if let Some(explicit_value) = &node.explicit_value {
            self.write_ws(":=");
            self.write_ws(&explicit_value.to_i64().to_string());
        }

        Ok(())
    }

    fn visit_subrange_declaration(
        &mut self,
        node: &SubrangeDeclaration,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_type_name(&node.type_name)?;

        self.write_ws(":");

        self.visit_subrange_specification_kind(&node.spec)?;

        if let Some(init) = &node.default {
            self.write_ws(":=");
            self.write_ws(&init.to_string());
        }

        Ok(())
    }

    fn visit_subrange_specification(
        &mut self,
        node: &SubrangeSpecification,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_id(&node.type_name.as_id())?;
        self.write_ws("(");
        self.visit_subrange(&node.subrange)?;
        self.write_ws(")");

        Ok(())
    }

    fn visit_structure_declaration(
        &mut self,
        node: &StructureDeclaration,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_type_name(&node.type_name)?;

        self.write_ws(":");

        self.write_ws(node.layout.keyword());

        self.indent();
        self.newline();
        for item in node.elements.iter() {
            self.visit_structure_element_declaration(item)?;
            self.write_ws(";");
            self.newline();
        }
        self.outdent();

        self.write_ws(node.layout.end_keyword());

        Ok(())
    }

    fn visit_structure_element_declaration(
        &mut self,
        node: &StructureElementDeclaration,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_id(&node.name)?;
        if let Some(address) = &node.address {
            self.write_ws("AT");
            self.visit_address_assignment(address)?;
        }
        self.write_ws(":");
        self.visit_initial_value_assignment_kind(&node.init)
    }

    // 2.3.3.1
    fn visit_structure_initialization_type_declaration(
        &mut self,
        node: &StructureInitializationTypeDeclaration,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_type_name(&node.type_name)?;
        self.write_ws(":");
        self.visit_structure_initialization_declaration(&node.init)
    }

    // 2.3.3.1
    fn visit_structure_initialization_declaration(
        &mut self,
        node: &StructureInitializationDeclaration,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_type_name(&node.type_name)?;

        if !node.elements_init.is_empty() {
            self.write_ws(":=");
            self.write_members(&node.elements_init)?;
        }

        Ok(())
    }

    fn visit_late_resolved_initializer(
        &mut self,
        node: &LateResolvedInitializer,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_type_name(&node.type_name)?;

        match &node.initial_value {
            None => {}
            Some(LateResolvedInitialValue::Members(elements)) => {
                self.write_ws(":=");
                self.write_members(elements)?;
            }
            Some(LateResolvedInitialValue::Value(value)) => {
                self.write_ws(":=");
                self.visit_id(value)?;
            }
            Some(LateResolvedInitialValue::Dotted(value)) => {
                self.write_ws(":=");
                self.visit_enumerated_value(value)?;
            }
        }

        Ok(())
    }

    // 2.3.3.1
    fn visit_structure_element_init(
        &mut self,
        node: &StructureElementInit,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_id(&node.name)?;

        self.write_ws(":=");

        self.visit_struct_initial_value_assignment_kind(&node.init)
    }

    fn visit_array_declaration(
        &mut self,
        node: &ArrayDeclaration,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_type_name(&node.type_name)?;

        self.write_ws(":");

        self.visit_array_specification_kind(&node.spec)?;

        if !node.init.is_empty() {
            self.write_ws(":=");
            self.write_elements(&node.init)?;
        }

        Ok(())
    }

    // 2.3.3.1
    fn visit_string_declaration(
        &mut self,
        node: &StringDeclaration,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_type_name(&node.type_name)?;

        self.write_ws(":");

        self.write_ws(node.width.keyword());

        self.write_ws("[");
        self.visit_integer_ref(&node.length)?;
        self.write_ws("]");

        if let Some(init) = &node.init {
            self.write_ws(":=");
            self.write(&init.to_string());
        }

        Ok(())
    }

    fn visit_array_specification_kind(
        &mut self,
        node: &ArraySpecificationKind,
    ) -> Result<Self::Value, Diagnostic> {
        match &node {
            SpecificationKind::Named(id) => self.visit_type_name(id)?,
            SpecificationKind::Inline(subranges) => {
                self.visit_array_subranges(subranges)?;
            }
        }

        Ok(())
    }

    // 2.3.3.1
    fn visit_array_subranges(&mut self, node: &ArraySubranges) -> Result<Self::Value, Diagnostic> {
        self.write_ws("ARRAY");
        self.write_ws("[");
        match &node.bounds {
            ArrayBounds::Fixed(ranges) => visit_comma_separated!(self, ranges.iter(), Subrange),
            ArrayBounds::Variable(stars) => {
                self.write_ws(&vec!["*"; stars.len()].join(", "));
            }
        }
        self.write_ws("]");
        self.write_ws("OF");

        if let Some(syntax) = &node.ref_to {
            self.write_ref_keyword(syntax);
        }

        match &node.type_name {
            ArrayElementType::Named(tn) => self.visit_type_name(tn)?,
            ArrayElementType::String(spec) | ArrayElementType::WString(spec) => {
                self.write_string_spec(&spec.width, spec.length.as_ref())?
            }
            ArrayElementType::Subrange(spec) => self.visit_subrange_specification(spec)?,
        }
        Ok(())
    }

    // 2.4.2.1
    fn visit_subrange(
        &mut self,
        node: &ironplc_dsl::common::Subrange,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_signed_integer_ref(&node.start)?;
        self.write("..");
        self.visit_signed_integer_ref(&node.end)
    }

    fn visit_constant_ref(&mut self, node: &ConstantRef) -> Result<Self::Value, Diagnostic> {
        if let Some(gvl) = &node.list {
            self.visit_id(gvl)?;
            self.write(".");
            self.write(node.name.original().as_str());
            return Ok(());
        }
        self.visit_id(&node.name)
    }

    fn visit_program_access_decl(
        &mut self,
        node: &ProgramAccessDecl,
    ) -> Result<Self::Value, Diagnostic> {
        self.newline();

        self.write_ws("VAR_ACCESS");

        self.newline();
        self.indent();

        self.visit_id(&node.access_name)?;
        self.write_ws(":");
        self.visit_symbolic_variable_kind(&node.symbolic_variable)?;
        self.write_ws(":");
        self.visit_type_name(&node.type_name)?;

        if let Some(dir) = &node.direction {
            let dir = match dir {
                dsl::configuration::Direction::ReadWrite => "READ_WRITE",
                dsl::configuration::Direction::ReadOnly => "READ_ONLY",
            };
            self.write_ws(dir);
        }

        self.write(";");
        self.newline();
        self.outdent();

        self.write_ws("END_VAR");
        self.newline();
        Ok(())
    }

    // 2.4.3
    fn visit_var_decl(&mut self, node: &VarDecl) -> Result<Self::Value, Diagnostic> {
        self.newline();

        let var_type = match node.var_type {
            VariableType::Var => "VAR",
            VariableType::VarTemp => "VAR_TEMP",
            VariableType::VarInst => "VAR_INST",
            VariableType::VarStat => "VAR_STAT",
            VariableType::Input => "VAR_INPUT",
            VariableType::Output => "VAR_OUTPUT",
            VariableType::InOut => "VAR_IN_OUT",
            VariableType::External => "VAR_EXTERNAL",
            VariableType::Global => "VAR_GLOBAL",
            VariableType::Access => "VAR_ACCESS",
        };
        self.write_ws(var_type);
        self.write_declaration_qualifier(&node.qualifier);
        self.newline();

        self.indent();
        self.write_var_decl_line(node)?;
        self.outdent();

        self.write_ws("END_VAR");
        self.newline();
        Ok(())
    }

    fn visit_address_assignment(
        &mut self,
        node: &AddressAssignment,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_ws(&node.to_string());
        Ok(())
    }

    // 2.4.3.2
    fn visit_simple_initializer(
        &mut self,
        node: &SimpleInitializer,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_type_name(&node.type_name)?;

        if let Some(iv) = &node.initial_value {
            self.write_ws(":=");
            self.visit_constant_kind(iv)?;
        }

        Ok(())
    }

    // 2.4.3.2
    fn visit_subrange_initial_value_assignment(
        &mut self,
        node: &SubrangeInitialValueAssignment,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_subrange_specification_kind(&node.spec)?;

        if let Some(iv) = &node.initial_value {
            self.write_ws(":=");
            self.write_ws(&iv.to_string());
        }

        Ok(())
    }

    // Extension: constant-expression VAR initializer
    // (e.g. `PI/180.0`), not yet folded to a literal.
    fn visit_simple_expr_initializer(
        &mut self,
        node: &SimpleExprInitializer,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_type_name(&node.type_name)?;
        self.write_ws(":=");
        self.visit_expr(&node.initial_value)?;

        Ok(())
    }

    // 2.4.3.1 and 2.4.3.2
    fn visit_string_initializer(
        &mut self,
        node: &StringInitializer,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_string_spec(&node.width, node.length.as_ref())?;

        if let Some(init) = &node.initial_value {
            self.write_ws(":=");
            self.write(&init.to_string());
        }

        Ok(())
    }

    // Extension: a string initializer written as a constant expression
    // (e.g. `STRING[20] := DEFAULT_NAME`), not yet folded to a literal.
    fn visit_string_expr_initializer(
        &mut self,
        node: &StringExprInitializer,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_string_spec(&node.width, node.length.as_ref())?;
        self.write_ws(":=");
        self.visit_expr(&node.initial_value)?;

        Ok(())
    }

    // 2.4.3.2
    fn visit_enumerated_values_initializer(
        &mut self,
        node: &EnumeratedValuesInitializer,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_ws("(");
        visit_comma_separated!(self, node.values.iter(), EnumeratedValue);
        self.write_ws(")");

        if let Some(init) = &node.initial_value {
            self.write_ws(":=");

            self.visit_enumerated_value(init)?;
        }

        Ok(())
    }

    // 2.4.3.2
    fn visit_function_block_initial_value_assignment(
        &mut self,
        node: &FunctionBlockInitialValueAssignment,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_type_name(&node.type_name)?;

        if !node.init.is_empty() {
            self.write_ws(":=");
            self.write_members(&node.init)?;
        }

        Ok(())
    }

    // A variable of an interface type (OOP extension) has no initializer.
    fn visit_interface_initializer(
        &mut self,
        node: &InterfaceInitializer,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_type_name(&node.type_name)
    }

    // CODESYS/TwinCAT call-style FB instance initializer:
    // `name : FB_Type(args)`. Render the type name followed by the
    // parenthesized constructor argument list.
    fn visit_function_block_call_initializer(
        &mut self,
        node: &FunctionBlockCallInitializer,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_type_name(&node.type_name)?;
        self.write_ws("(");
        visit_comma_separated!(self, node.params.iter(), ParamAssignmentKind);
        self.write_ws(")");
        Ok(())
    }

    // 2.4.3.2
    fn visit_array_initial_value_assignment(
        &mut self,
        node: &ArrayInitialValueAssignment,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_array_specification_kind(&node.spec)?;

        if !node.initial_values.is_empty() {
            self.write_ws(":=");
            self.write_elements(&node.initial_values)?;
        }

        Ok(())
    }

    fn visit_array_initial_element_kind(
        &mut self,
        node: &ArrayInitialElementKind,
    ) -> Result<Self::Value, Diagnostic> {
        match node {
            ArrayInitialElementKind::Structure(elements) => self.write_members(elements),
            ArrayInitialElementKind::Array(elements) => self.write_elements(elements),
            _ => node.recurse_visit(self),
        }
    }

    fn visit_struct_initial_value_assignment_kind(
        &mut self,
        node: &StructInitialValueAssignmentKind,
    ) -> Result<Self::Value, Diagnostic> {
        match node {
            StructInitialValueAssignmentKind::Array(elements) => self.write_elements(elements),
            StructInitialValueAssignmentKind::Structure(members) => self.write_members(members),
            _ => node.recurse_visit(self),
        }
    }

    /// Renders a repeated array element, `count(value)`.
    fn visit_repeated(
        &mut self,
        node: &ironplc_dsl::common::Repeated,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_integer(&node.size)?;
        self.write_ws("(");
        if let Some(init) = node.init.as_ref() {
            self.visit_array_initial_element_kind(init)?;
        }
        self.write_ws(")");
        Ok(())
    }

    fn visit_enumerated_initial_value_assignment(
        &mut self,
        node: &EnumeratedInitialValueAssignment,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_type_name(&node.type_name)?;

        if let Some(init) = &node.initial_value {
            self.write_ws(":=");
            self.visit_enumerated_value(init)?;
        }

        Ok(())
    }

    fn visit_direct_variable_identifier(
        &mut self,
        node: &DirectVariableIdentifier,
    ) -> Result<Self::Value, Diagnostic> {
        if let Some(name) = &node.name {
            self.visit_id(name)?;
        }

        self.write_ws("AT");

        self.visit_address_assignment(&node.address_assignment)?;

        Ok(())
    }

    // 2.5.1
    fn visit_function_declaration(
        &mut self,
        node: &FunctionDeclaration,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_ws("FUNCTION");
        self.visit_id(&node.name)?;
        if let Some(return_type) = &node.return_type {
            self.write_ws(":");
            self.visit_function_return_type(return_type)?;
        }

        if !node.variables.is_empty() {
            self.indent();
            for item in node.variables.iter() {
                self.visit_var_decl(item)?;
            }
            self.outdent();
            self.newline();
        }

        self.indent();
        for stmt in node.body.iter() {
            self.visit_stmt_kind(stmt)?;
        }
        self.outdent();

        self.write_ws("END_FUNCTION");
        self.newline();
        Ok(())
    }

    // 2.5.1
    fn visit_function_block_declaration(
        &mut self,
        node: &FunctionBlockDeclaration,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_ws("FUNCTION_BLOCK");
        if let Some(oop) = &node.oop {
            self.write_qualifiers(&oop.qualifiers);
        }
        self.visit_type_name(&node.name)?;
        if let Some(oop) = &node.oop {
            if let Some(base) = &oop.base {
                self.write_ws("EXTENDS");
                self.visit_type_name(base)?;
            }
            if !oop.implements.is_empty() {
                self.write_ws("IMPLEMENTS");
                for (i, interface) in oop.implements.iter().enumerate() {
                    if i > 0 {
                        self.write_ws(",");
                    }
                    self.visit_type_name(interface)?;
                }
            }
        }
        self.newline();

        self.indent();
        for var in node.variables.iter() {
            self.visit_var_decl(var)?;
        }
        self.outdent();

        // Methods and properties go before the body, the only place the
        // grammar accepts them.
        for method in node.methods.iter() {
            self.visit_method_declaration(method)?;
        }

        for property in node.properties.iter() {
            self.visit_property_declaration(property)?;
        }

        self.indent();
        node.body.recurse_visit(self)?;
        self.outdent();
        self.newline();

        self.write_ws("END_FUNCTION_BLOCK");
        self.newline();
        Ok(())
    }

    // OOP extension: METHOD ... END_METHOD (ADR-0041 Phase 1).
    fn visit_method_declaration(
        &mut self,
        node: &MethodDeclaration,
    ) -> Result<Self::Value, Diagnostic> {
        self.render_method_header(&node.qualifiers, &node.name, &node.return_type)?;
        self.render_callable_body(&node.variables, &node.body)?;

        self.write_ws("END_METHOD");
        self.newline();
        Ok(())
    }

    // OOP extension: PROPERTY ... END_PROPERTY. Each accessor is a
    // `MethodDeclaration`, but renders as `GET`/`SET` without a method
    // header. The SET accessor's implicit input that holds the assigned
    // value is not rendered: it is in `implicit_variables`, not
    // `variables` (see `PropertyDeclaration`).
    fn visit_property_declaration(
        &mut self,
        node: &PropertyDeclaration,
    ) -> Result<Self::Value, Diagnostic> {
        self.render_property_header(&node.qualifiers, &node.name, &node.property_type)?;

        if let Some(get) = &node.get {
            self.write_ws("GET");
            self.newline();
            self.render_callable_body(&get.variables, &get.body)?;
            self.write_ws("END_GET");
            self.newline();
        }

        if let Some(set) = &node.set {
            self.write_ws("SET");
            self.newline();
            self.render_callable_body(&set.variables, &set.body)?;
            self.write_ws("END_SET");
            self.newline();
        }

        self.write_ws("END_PROPERTY");
        self.newline();
        Ok(())
    }

    // OOP extension: a method signature inside an INTERFACE.
    fn visit_method_prototype(
        &mut self,
        node: &MethodPrototype,
    ) -> Result<Self::Value, Diagnostic> {
        self.render_method_header(&node.qualifiers, &node.name, &node.return_type)?;
        self.render_callable_body(&node.variables, &[])?;
        self.write_ws("END_METHOD");
        self.newline();
        Ok(())
    }

    // OOP extension: a property signature inside an INTERFACE, with an empty
    // accessor for each one it declares.
    fn visit_property_prototype(
        &mut self,
        node: &PropertyPrototype,
    ) -> Result<Self::Value, Diagnostic> {
        self.render_property_header(
            &MemberQualifiers::default(),
            &node.name,
            &node.property_type,
        )?;
        if node.get.is_some() {
            self.write_ws("GET");
            self.write_ws("END_GET");
            self.newline();
        }
        if node.set.is_some() {
            self.write_ws("SET");
            self.write_ws("END_SET");
            self.newline();
        }
        self.write_ws("END_PROPERTY");
        self.newline();
        Ok(())
    }

    // OOP extension: INTERFACE ... END_INTERFACE. Methods render before
    // properties, as in a function block; the source order between the two
    // kinds is not kept.
    fn visit_interface_declaration(
        &mut self,
        node: &InterfaceDeclaration,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_ws("INTERFACE");
        self.visit_id(&node.name)?;
        if !node.extends.is_empty() {
            self.write_ws("EXTENDS");
            for (i, base) in node.extends.iter().enumerate() {
                if i > 0 {
                    self.write_ws(",");
                }
                self.visit_id(&base.id)?;
            }
        }
        self.newline();

        for method in node.methods.iter() {
            self.visit_method_prototype(method)?;
        }
        for property in node.properties.iter() {
            self.visit_property_prototype(property)?;
        }

        self.write_ws("END_INTERFACE");
        self.newline();
        Ok(())
    }

    /// A named global variable list renders as its `VAR_GLOBAL` blocks.
    /// Structured Text has no place for the list's name (TwinCAT keeps it in
    /// the XML), so a comment gives it.
    fn visit_global_variable_list(
        &mut self,
        node: &GlobalVariableList,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_ws(&format!("(* global variable list {} *)", node.name));
        self.newline();
        self.write_global_var_blocks(&node.variables)
    }

    // 2.5.3
    fn visit_program_declaration(
        &mut self,
        node: &ProgramDeclaration,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_ws("PROGRAM");

        self.visit_id(&node.name)?;
        self.newline();

        for var in node.variables.iter() {
            self.visit_var_decl(var)?;
        }
        for var in node.access_variables.iter() {
            self.visit_program_access_decl(var)?;
        }

        // As in a function block, members go before the body.
        for method in node.methods.iter() {
            self.visit_method_declaration(method)?;
        }

        for property in node.properties.iter() {
            self.visit_property_declaration(property)?;
        }

        node.body.recurse_visit(self)?;

        self.write_ws("END_PROGRAM");
        self.newline();
        Ok(())
    }

    // 2.6.2
    fn visit_network(&mut self, node: &dsl::sfc::Network) -> Result<Self::Value, Diagnostic> {
        self.write_ws("INITIAL_STEP");
        self.write_step_body(&node.initial_step)?;
        self.newline();

        for elem in node.elements.iter() {
            self.visit_element_kind(elem)?;
            self.newline();
        }
        Ok(())
    }

    // 2.6.2
    fn visit_step(&mut self, node: &dsl::sfc::Step) -> Result<Self::Value, Diagnostic> {
        self.write_ws("STEP");
        self.write_step_body(node)
    }

    // 2.6.3
    fn visit_transition(&mut self, node: &dsl::sfc::Transition) -> Result<Self::Value, Diagnostic> {
        self.write_ws("TRANSITION FROM");

        visit_comma_separated!(self, node.from.iter(), Id);

        self.write_ws("TO");

        visit_comma_separated!(self, node.to.iter(), Id);
        self.newline();

        self.indent();
        self.write_ws(":=");
        self.visit_expr(&node.condition)?;
        self.write_ws(";");
        self.newline();
        self.outdent();

        self.write_ws("END_TRANSITION");
        self.newline();
        Ok(())
    }

    // 2.6.3
    fn visit_action(&mut self, node: &dsl::sfc::Action) -> Result<Self::Value, Diagnostic> {
        self.write_ws("ACTION");

        self.visit_id(&node.name)?;
        self.write_ws(":");
        self.newline();

        self.indent();
        self.visit_function_block_body_kind(&node.body)?;
        self.outdent();

        self.write_ws("END_ACTION");
        self.newline();
        Ok(())
    }

    // 2.6.4
    fn visit_action_association(
        &mut self,
        node: &dsl::sfc::ActionAssociation,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_id(&node.name)?;

        self.write_ws("(");

        if let Some(qualifier) = &node.qualifier {
            self.write_ws(qualifier.to_string().as_str());
            if !node.indicators.is_empty() {
                self.write_ws(",");
            }
        }

        visit_comma_separated!(self, node.indicators.iter(), Id);
        self.write_ws(");");

        Ok(())
    }

    // 2.7.1
    fn visit_resource_declaration(
        &mut self,
        node: &dsl::configuration::ResourceDeclaration,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_ws("RESOURCE");
        self.visit_id(&node.name)?;
        self.write_ws("ON");
        self.visit_id(&node.resource)?;
        self.newline();

        self.indent();
        // The grammar puts the resource's globals before its tasks and
        // programs.
        self.write_global_var_blocks(&node.global_vars)?;

        for task in node.tasks.iter() {
            self.visit_task_configuration(task)?;
        }

        for program in node.programs.iter() {
            self.visit_program_configuration(program)?;
        }

        self.outdent();

        self.write_ws("END_RESOURCE");
        self.newline();
        Ok(())
    }

    // 2.7.2
    fn visit_program_configuration(
        &mut self,
        node: &dsl::configuration::ProgramConfiguration,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_ws("PROGRAM");

        if let Some(storage) = &node.storage {
            let storage = match storage {
                DeclarationQualifier::Unspecified => "",
                DeclarationQualifier::Constant => "",
                DeclarationQualifier::Retain => "RETAIN",
                DeclarationQualifier::NonRetain => "NON_RETAIN",
                // Unreachable via the grammar: `program_configuration()`'s
                // `storage` is only ever produced from RETAIN/NON_RETAIN.
                // Exhaustive match still needs an arm.
                DeclarationQualifier::Persistent | DeclarationQualifier::RetainPersistent => "",
            };
            self.write_ws(storage);
        }

        self.visit_id(&node.name)?;

        if let Some(task) = &node.task_name {
            self.write_ws("WITH");
            self.visit_id(task)?;
        }

        self.write_ws(":");
        self.visit_id(&node.type_name)?;

        self.write_ws(";");
        self.newline();

        Ok(())
    }

    // 2.7.2
    fn visit_configuration_declaration(
        &mut self,
        node: &dsl::configuration::ConfigurationDeclaration,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_ws("CONFIGURATION");
        self.visit_id(&node.name)?;
        self.newline();

        self.indent();
        // The grammar puts the configuration's globals before its resources.
        self.write_global_var_blocks(&node.global_var)?;

        for res in node.resource_decl.iter() {
            self.visit_resource_declaration(res)?;
        }
        self.outdent();

        // A configuration has a single VAR_CONFIG block holding every
        // instance-specific initialization.
        if !node.fb_inits.is_empty() || !node.located_var_inits.is_empty() {
            self.indent();
            self.write_ws("VAR_CONFIG");
            self.newline();

            self.indent();
            for fb_init in node.fb_inits.iter() {
                self.visit_function_block_init(fb_init)?;
            }
            for loc_var_init in node.located_var_inits.iter() {
                self.visit_located_var_init(loc_var_init)?;
            }
            self.outdent();

            self.write_ws("END_VAR");
            self.newline();
            self.outdent();
        }

        self.newline();

        self.write_ws("END_CONFIGURATION");
        self.newline();
        Ok(())
    }

    /// Renders one initializer line; the enclosing `VAR_CONFIG` block is
    /// written once by `visit_configuration_declaration`.
    fn visit_function_block_init(
        &mut self,
        node: &dsl::configuration::FunctionBlockInit,
    ) -> Result<Self::Value, Diagnostic> {
        let mut vars: Vec<&String> = Vec::new();
        vars.push(node.resource_name.original());
        vars.push(node.program_name.original());
        vars.extend(node.fb_path.iter().map(|v| v.original()));

        write_period_separated!(self, vars.iter());

        self.write_ws(":");

        self.visit_type_name(&node.type_name)?;

        self.write_ws(":=");

        self.write_ws("(");

        visit_comma_separated!(self, node.initializer.iter(), StructureElementInit);

        self.write_ws(")");
        self.write_ws(";");
        self.newline();

        Ok(())
    }

    /// Renders one initializer line; see `visit_function_block_init`.
    fn visit_located_var_init(&mut self, node: &LocatedVarInit) -> Result<Self::Value, Diagnostic> {
        let mut vars: Vec<&String> = Vec::new();
        vars.push(node.resource_name.original());
        vars.push(node.program_name.original());
        vars.extend(node.fb_path.iter().map(|v| v.original()));

        write_period_separated!(self, vars.iter());

        if let Some(loc) = &node.address {
            self.write_ws("AT");
            self.visit_address_assignment(loc)?;
        }

        self.write_ws(":");

        self.visit_initial_value_assignment_kind(&node.initializer)?;

        self.write_ws(";");
        self.newline();

        Ok(())
    }

    // 2.7.1
    fn visit_task_configuration(
        &mut self,
        node: &dsl::configuration::TaskConfiguration,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_ws("TASK");

        self.visit_id(&node.name)?;
        self.write_ws("(");

        if let Some(single) = &node.single {
            self.write_ws("SINGLE");
            self.write_ws(":=");
            self.render_data_source_kind(single)?;
            self.write_ws(",");
        }

        if let Some(interval) = &node.interval {
            self.write_ws("INTERVAL");
            self.write_ws(":=");
            self.visit_duration_literal(interval)?;
            self.write_ws(",");
        }

        self.write_ws("PRIORITY");
        self.write_ws(":=");
        self.write_ws(node.priority.to_string().as_str());

        self.write_ws(")");

        self.write_ws(";");
        self.newline();
        Ok(())
    }

    // 3.2.3
    fn visit_fb_call(&mut self, node: &dsl::textual::FbCall) -> Result<Self::Value, Diagnostic> {
        self.visit_instance_path(&node.instance)?;

        self.write_ws("(");
        visit_comma_separated!(self, node.params.iter(), ParamAssignmentKind);
        self.write_ws(")");
        self.write_ws(";");
        self.newline();

        Ok(())
    }

    // OOP extension: `instance.MethodName(args)`, `THIS^.MethodName(args)`
    // (ADR-0041 Phase 1).
    fn visit_method_call(
        &mut self,
        node: &dsl::textual::MethodCall,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_instance_path(&node.receiver)?;
        self.write(".");
        self.visit_id(&node.method)?;

        self.write_ws("(");
        visit_comma_separated!(self, node.params.iter(), ParamAssignmentKind);
        self.write_ws(")");

        Ok(())
    }

    // OOP extension: `SUPER^();`, a call of the base block's body.
    fn visit_base_body_call(
        &mut self,
        node: &dsl::textual::BaseBodyCall,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_self_ref_variable(&node.base)?;
        self.write_ws("(");
        self.write_ws(")");
        self.write_ws(";");
        self.newline();
        Ok(())
    }

    // A method call is rendered by `visit_method_call` in both positions;
    // only the statement form ends with `;`. `RETURN`, `EXIT` and `CONTINUE` have no
    // node to visit, so they are written here.
    fn visit_stmt_kind(
        &mut self,
        node: &dsl::textual::StmtKind,
    ) -> Result<Self::Value, Diagnostic> {
        match node {
            dsl::textual::StmtKind::MethodCall(call) => {
                self.visit_method_call(call)?;
                self.write_ws(";");
                self.newline();
                Ok(())
            }
            // A function called as a statement; the analyzer decides a call
            // statement is one, so a library rendered after analysis has it.
            dsl::textual::StmtKind::FunctionCall(stmt) => {
                self.visit_function(&stmt.call)?;
                self.write_ws(";");
                self.newline();
                Ok(())
            }
            dsl::textual::StmtKind::Return => self.write_keyword_statement("RETURN"),
            dsl::textual::StmtKind::Exit(_) => self.write_keyword_statement("EXIT"),
            dsl::textual::StmtKind::Continue(_) => self.write_keyword_statement("CONTINUE"),
            _ => node.recurse_visit(self),
        }
    }

    // 3.3.2.1
    fn visit_assignment(
        &mut self,
        node: &dsl::textual::Assignment,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_variable(&node.target)?;
        if node.set_bind {
            // Reproduce the TwinCAT/CODESYS `S=` set-bind operator.
            self.write_ws("S=");
            self.visit_expr(&node.value)?;
            self.write_ws(";");
            self.newline();
            return Ok(());
        }
        if node.reset_bind {
            // Reproduce the TwinCAT/CODESYS `R=` reset-bind operator.
            self.write_ws("R=");
            self.visit_expr(&node.value)?;
            self.write_ws(";");
            self.newline();
            return Ok(());
        }
        if node.ref_bind {
            // Reproduce the TwinCAT/CODESYS `REF=` binding. The value is an
            // `ExprKind::Ref(referent)`, rendered `target REF= referent`, or a
            // call that returns a reference, rendered as the call.
            self.write_ws("REF=");
            if let dsl::textual::ExprKind::Ref(referent) = &node.value.kind {
                self.visit_variable(referent)?;
            } else {
                self.visit_expr(&node.value)?;
            }
            self.write_ws(";");
            self.newline();
            return Ok(());
        }
        if node.deref {
            self.write("^");
        }
        self.write_ws(":=");
        self.visit_expr(&node.value)?;

        self.write_ws(";");
        self.newline();
        Ok(())
    }

    fn visit_compare_expr(
        &mut self,
        node: &dsl::textual::CompareExpr,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_ws("(");
        self.visit_expr(&node.left)?;

        self.write_ws(node.op.as_str());

        self.visit_expr(&node.right)?;
        self.write_ws(")");
        Ok(())
    }

    fn visit_binary_expr(
        &mut self,
        node: &dsl::textual::BinaryExpr,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_ws("(");
        self.visit_expr(&node.left)?;

        let op = match node.op {
            dsl::textual::Operator::Add => "+",
            dsl::textual::Operator::Sub => "-",
            dsl::textual::Operator::Mul => "*",
            dsl::textual::Operator::Div => "/",
            dsl::textual::Operator::Mod => "MOD",
            dsl::textual::Operator::Pow => "**",
        };
        self.write_ws(op);

        self.visit_expr(&node.right)?;
        self.write_ws(")");

        Ok(())
    }

    fn visit_unary_expr(
        &mut self,
        node: &dsl::textual::UnaryExpr,
    ) -> Result<Self::Value, Diagnostic> {
        let op = match node.op {
            dsl::textual::UnaryOp::Neg => "-",
            dsl::textual::UnaryOp::Pos => "+",
            dsl::textual::UnaryOp::Not => "NOT",
        };
        self.write_ws(op);

        self.visit_expr(&node.term)
    }

    fn visit_function(&mut self, node: &dsl::textual::Function) -> Result<Self::Value, Diagnostic> {
        match &node.qualifier {
            Some(qualifier) => {
                self.visit_id(qualifier)?;
                self.write(".");
                self.write(node.name.original().as_str());
            }
            None => self.visit_id(&node.name)?,
        }

        // The analyzer writes an input the call omits into the call, which
        // the program did not write, so it is left out.
        let written = node.param_assignment.iter().filter(|param| {
            !param
                .input_expr()
                .is_some_and(dsl::textual::Expr::is_omitted_input)
        });
        self.write_ws("(");
        visit_comma_separated!(self, written, ParamAssignmentKind);
        self.write_ws(")");

        Ok(())
    }

    fn visit_repeat(&mut self, node: &dsl::textual::Repeat) -> Result<Self::Value, Diagnostic> {
        self.write_ws("REPEAT");
        self.newline();

        self.indent();
        for item in node.body.iter() {
            self.visit_stmt_kind(item)?;
        }
        self.outdent();

        self.write_ws("UNTIL");
        self.visit_expr(&node.until)?;
        self.newline();

        self.write_ws("END_REPEAT");
        self.write_ws(";");
        self.newline();
        self.newline();

        Ok(())
    }

    fn visit_if(&mut self, node: &dsl::textual::If) -> Result<Self::Value, Diagnostic> {
        self.write_ws("IF");
        self.visit_expr(&node.expr)?;
        self.write_ws("THEN");
        self.newline();

        self.indent();
        for item in node.body.iter() {
            self.visit_stmt_kind(item)?;
        }
        self.outdent();

        for item in node.else_ifs.iter() {
            self.visit_else_if(item)?;
        }

        if !node.else_body.is_empty() {
            self.write_ws("ELSE");
            self.newline();

            self.indent();
            for item in node.else_body.iter() {
                self.visit_stmt_kind(item)?;
            }
            self.outdent();
        }

        self.write_ws("END_IF");
        self.write_ws(";");
        self.newline();
        self.newline();
        Ok(())
    }

    fn visit_else_if(&mut self, node: &dsl::textual::ElseIf) -> Result<Self::Value, Diagnostic> {
        self.write_ws("ELSIF");
        self.visit_expr(&node.expr)?;
        self.write_ws("THEN");
        self.newline();

        self.indent();
        for item in node.body.iter() {
            self.visit_stmt_kind(item)?;
        }
        self.outdent();

        Ok(())
    }

    fn visit_case(&mut self, node: &dsl::textual::Case) -> Result<Self::Value, Diagnostic> {
        self.write_ws("CASE");
        self.visit_expr(&node.selector)?;
        self.write_ws("OF");
        self.newline();

        self.indent();
        for item in node.statement_groups.iter() {
            self.visit_case_statement_group(item)?;
        }

        if !node.else_body.is_empty() {
            self.write_ws("ELSE");
            self.newline();
            self.indent();

            for item in node.else_body.iter() {
                self.visit_stmt_kind(item)?;
            }

            self.outdent();
        }
        self.outdent();

        self.write_ws("END_CASE");
        self.write_ws(";");
        self.newline();
        self.newline();

        Ok(())
    }

    fn visit_case_statement_group(
        &mut self,
        node: &dsl::textual::CaseStatementGroup,
    ) -> Result<Self::Value, Diagnostic> {
        visit_comma_separated!(self, node.selectors.iter(), CaseSelectionKind);
        self.write_ws(":");
        self.newline();

        self.indent();

        if node.statements.is_empty() {
            self.write_ws("(* empty *)");
            self.write_ws(";");
            self.newline();
        } else {
            for item in node.statements.iter() {
                self.visit_stmt_kind(item)?;
            }
        }
        self.outdent();

        Ok(())
    }

    fn visit_for(&mut self, node: &dsl::textual::For) -> Result<Self::Value, Diagnostic> {
        self.write_ws("FOR");
        self.visit_symbolic_variable_kind(&node.control)?;
        self.write_ws(":=");
        self.visit_expr(&node.from)?;
        self.write_ws("TO");
        self.visit_expr(&node.to)?;

        if let Some(by) = &node.step {
            self.write_ws("BY");
            self.visit_expr(by)?;
        }

        self.write_ws("DO");
        self.newline();

        self.indent();
        for item in node.body.iter() {
            self.visit_stmt_kind(item)?;
        }
        self.outdent();

        self.write_ws("END_FOR");
        self.write_ws(";");
        self.newline();
        self.newline();
        Ok(())
    }

    fn visit_while(&mut self, node: &dsl::textual::While) -> Result<Self::Value, Diagnostic> {
        self.write_ws("WHILE");
        self.visit_expr(&node.condition)?;
        self.write_ws("DO");
        self.newline();

        self.indent();
        for item in node.body.iter() {
            self.visit_stmt_kind(item)?;
        }
        self.outdent();

        self.write_ws("END_WHILE");
        self.write_ws(";");
        self.newline();
        self.newline();
        Ok(())
    }

    fn visit_expr_kind(
        &mut self,
        node: &dsl::textual::ExprKind,
    ) -> Result<Self::Value, Diagnostic> {
        match node {
            dsl::textual::ExprKind::Ref(var) => {
                self.write_ws("REF(");
                self.visit_variable(var)?;
                self.write_ws(")");
                Ok(())
            }
            dsl::textual::ExprKind::Deref(expr) => {
                self.visit_expr(expr)?;
                // No separating space: the tight spelling is the canonical
                // output, not a parser constraint. #1437 widened
                // `unary_expression` to take `_` before the caret, so
                // `myRef ^` re-parses as well -- the `deref_operator` row in
                // `parser/src/tests/whitespace.rs`.
                self.write("^");
                Ok(())
            }
            dsl::textual::ExprKind::Null(_) => {
                self.write_ws("NULL");
                Ok(())
            }
            _ => node.recurse_visit(self),
        }
    }

    fn visit_deref_variable(
        &mut self,
        node: &dsl::textual::DerefVariable,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_symbolic_variable_kind(&node.variable)?;
        self.write("^");
        Ok(())
    }

    // OOP extension: `THIS^` / `SUPER^`. The caret is part of the node's
    // spelling, so it can never be split from the keyword, and whatever
    // element follows (`.field`, `[i]`) is written with no gap -- which is
    // what the parser requires after a caret.
    fn visit_self_ref_variable(
        &mut self,
        node: &dsl::textual::SelfRefVariable,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_ws(node.kind.spelling());
        Ok(())
    }

    // OOP extension: `THIS` used as a value, without the caret.
    fn visit_this_pointer(
        &mut self,
        node: &dsl::textual::ThisPointer,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_ws(&node.to_string());
        Ok(())
    }

    /// A list's variable, which the analyzer recorded from `GVL.nCount`,
    /// is written as it was: the list's name, a period and the variable's.
    /// One written with a library prefix (`Lib.nCount`) is written so.
    fn visit_list_variable(
        &mut self,
        node: &dsl::textual::ListVariable,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_id(node.qualifier.as_deref().unwrap_or(&node.list))?;
        self.write(".");
        self.write(node.name.original().as_str());
        Ok(())
    }

    /// A variable written by its name, or, as the analyzer records a global
    /// variable written `Tc2_System.PI`, with the library prefix it carries.
    fn visit_named_variable(
        &mut self,
        node: &dsl::textual::NamedVariable,
    ) -> Result<Self::Value, Diagnostic> {
        match &node.qualifier {
            Some(qualifier) => {
                self.visit_id(qualifier)?;
                self.write(".");
                self.write(node.name.original().as_str());
                Ok(())
            }
            None => self.visit_id(&node.name),
        }
    }

    fn visit_instance_path(
        &mut self,
        node: &dsl::textual::InstancePath,
    ) -> Result<Self::Value, Diagnostic> {
        // Written as the variable reference it is, through the same
        // renderer as any other variable.
        self.visit_symbolic_variable_kind(&node.to_variable())
    }

    fn visit_reference_declaration(
        &mut self,
        node: &ReferenceDeclaration,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_type_name(&node.type_name)?;
        self.write_ws(":");
        self.write_ref_keyword(&node.syntax);
        self.visit_reference_target(&node.target)
    }

    fn visit_reference_initializer(
        &mut self,
        node: &ReferenceInitializer,
    ) -> Result<Self::Value, Diagnostic> {
        self.write_ref_keyword(&node.syntax);
        self.visit_reference_target(&node.target)?;

        if let Some(init) = &node.initial_value {
            self.write_ws(":=");
            self.visit_reference_initial_value(init)?;
        }

        Ok(())
    }

    fn visit_reference_target(
        &mut self,
        node: &ReferenceTarget,
    ) -> Result<Self::Value, Diagnostic> {
        match node {
            ReferenceTarget::Named(type_name) => self.visit_type_name(type_name),
            ReferenceTarget::Array(subranges) => self.visit_array_subranges(subranges),
            ReferenceTarget::Reference(spec) => {
                self.write_ref_keyword(&spec.syntax);
                self.visit_reference_target(&spec.target)
            }
        }
    }

    fn visit_reference_initial_value(
        &mut self,
        node: &ReferenceInitialValue,
    ) -> Result<Self::Value, Diagnostic> {
        match node {
            ReferenceInitialValue::Null(_) => {
                self.write_ws("NULL");
                Ok(())
            }
            ReferenceInitialValue::Ref(var) => {
                self.write_ws("REF(");
                self.visit_variable(var)?;
                self.write_ws(")");
                Ok(())
            }
        }
    }

    fn visit_named_input(
        &mut self,
        node: &dsl::textual::NamedInput,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_id(&node.name)?;
        self.write_ws(":=");
        self.visit_expr(&node.expr)
    }

    fn visit_output(&mut self, node: &dsl::textual::Output) -> Result<Self::Value, Diagnostic> {
        if node.not {
            self.write_ws("NOT");
        }
        self.visit_id(&node.src)?;
        // The value the output stores is written as the output it reads,
        // followed by its comment: `q (* REAL -> LREAL *) => lr`.
        if let (Some(type_name), Some(value)) = (self.type_name, &node.value) {
            self.write_ws(&type_comment::comment(value, type_name));
        }
        self.write_ws("=>");
        self.visit_variable(&node.tgt)
    }

    fn visit_array_variable(
        &mut self,
        node: &dsl::textual::ArrayVariable,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_symbolic_variable_kind(&node.subscripted_variable)?;

        // No space before `[`: the tight spelling is the canonical output,
        // not a parser constraint -- `symbolic_variable` has admitted a gap
        // before a subscript since #1437. Inside the brackets is fine too,
        // and there `subscript_list` is what allows it.
        self.write("[");
        visit_comma_separated!(self, node.subscripts.iter(), Expr);
        self.write_ws("]");

        Ok(())
    }

    fn visit_structured_variable(
        &mut self,
        node: &dsl::textual::StructuredVariable,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_symbolic_variable_kind(&node.record)?;
        self.write(".");
        self.write(node.field.original().as_str());

        Ok(())
    }

    fn visit_bit_access_variable(
        &mut self,
        node: &dsl::textual::BitAccessVariable,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_symbolic_variable_kind(&node.variable)?;
        self.write(".");
        self.write(&node.index.value.to_string());
        Ok(())
    }

    fn visit_partial_access_variable(
        &mut self,
        node: &dsl::textual::PartialAccessVariable,
    ) -> Result<Self::Value, Diagnostic> {
        self.visit_symbolic_variable_kind(&node.variable)?;
        self.write(".");
        self.write(node.size.prefix());
        self.write(&node.index.value.to_string());
        Ok(())
    }
}

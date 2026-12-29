//! The array initializers and the structure initializers of a library, each
//! with the type of the place it initializes.
//!
//! An initializer gives values to the place it initializes and, through a
//! structure or array initializer, to the fields and elements inside it: an
//! array member of a structure initializer, an array member of a structure
//! that is an element of an array initializer, and so on. A rule that checks
//! initializers against their types implements [`InitializerChecks`] and
//! runs with [`run_initializer_rule`], which walks that tree once, with the
//! type of each place from the type environment.
//!
//! The walk starts at every place a declaration gives an initializer:
//!
//! - a variable declaration, of a `VAR` block of any kind;
//! - the default of a `TYPE` alias (`TYPE T : ARR := [1, 2]; END_TYPE`);
//! - the default of an array `TYPE` declaration;
//! - the default of a structure field;
//! - the defaults of a structure `TYPE` declared from another
//!   (`TYPE S2 : S := (a := 1); END_TYPE`).
//!
//! From each it goes into the members of a structure or function block
//! instance initializer and into the elements of an array initializer that
//! are structures or arrays, including a repeated one (`2((a := 1))`,
//! `2([1, 2])`). An element that is an array initializer is walked as an
//! initializer for the array's element type. Every member is checked; a
//! member whose field the type does not declare, or whose type is not
//! known, is not walked into. An array declared without values is walked as
//! an initializer that lists none.
//!
//! See section 2.4.3.2.
use ironplc_dsl::{
    common::*,
    core::{Located, SourceSpan},
    diagnostic::Diagnostic,
    type_id::TypeId,
    visitor::Visitor,
};
use std::convert::Infallible;

use crate::{
    result::SemanticResult,
    rule_support::{run_rule, DiagnosticVisitor},
    type_environment::TypeEnvironment,
};

/// What the values an array initializer lists give values to.
///
/// An initializer for an array of arrays lists either an array initializer
/// for each element of the array, `[[1, 2], [3, 4]]` (IEC 61131-3
/// `array_initial_element`), or the values of its innermost elements flat,
/// `[1, 2, 3, 4]`. An initializer for any other array lists its elements
/// either way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Listing {
    /// The innermost elements, flat: no value is an array initializer.
    Innermost,
    /// The elements of the array: each value is an array initializer, a
    /// repetition of one, or an empty repetition `n()`, which is `n`
    /// elements.
    Elements,
    /// Array initializers beside other values, which have the wrong form:
    /// P4022 reports them.
    Mixed,
}

/// What the values `elements` give values to.
pub(crate) fn listing(elements: &[ArrayInitialElementKind]) -> Listing {
    if !elements.iter().any(ArrayInitialElementKind::is_array) {
        return Listing::Innermost;
    }
    let element = |value: &ArrayInitialElementKind| match value {
        ArrayInitialElementKind::Repeated(repeated) => repeated
            .init
            .as_ref()
            .as_ref()
            .is_none_or(ArrayInitialElementKind::is_array),
        value => value.is_array(),
    };
    match elements.iter().all(element) {
        true => Listing::Elements,
        false => Listing::Mixed,
    }
}

/// What a rule checks at each initializer of a library. A rule implements
/// the checks it makes; the others do nothing.
pub(crate) trait InitializerChecks {
    /// Checks the array initializer listing `elements` for a place of the
    /// type `array`. `span` locates what the initializer initializes: the
    /// variable, the type, or the field; for an element that is an array
    /// initializer, what the initializer holding it initializes.
    ///
    /// The walk calls this after it has walked the elements that are
    /// structures or arrays, so what a rule reports inside an element comes
    /// before what it reports about the initializer as a whole.
    fn array(&mut self, _array: TypeId, _elements: &[ArrayInitialElementKind], _span: SourceSpan) {}

    /// Checks `member`, a member of a structure or function block instance
    /// initializer for a place of the type `record`, before the walk goes
    /// into its value.
    fn member(&mut self, _record: TypeId, _member: &StructureElementInit) {}

    /// Consumes the checks, returning the diagnostics they accumulated.
    fn into_diagnostics(self) -> Vec<Diagnostic>;
}

/// Walks `lib` with `checks`, typing each place from `types`, and converts
/// what `checks` reports into a [`SemanticResult`].
pub(crate) fn run_initializer_rule<C: InitializerChecks>(
    types: &TypeEnvironment,
    checks: C,
    lib: &Library,
) -> SemanticResult {
    run_rule(InitializerWalk { types, checks }, lib)
}

/// Walks each initializer of a library with the type of the place it
/// initializes, calling `checks` at each array initializer and each member
/// of a structure initializer.
struct InitializerWalk<'a, C> {
    types: &'a TypeEnvironment,
    checks: C,
}

/// The types of the values an array initializer lists, `None` where it is
/// not known.
struct Elements {
    /// The type of the innermost elements, which a structure initializer
    /// initializes.
    record: Option<TypeId>,
    /// The type of the elements, which an array initializer initializes.
    element: Option<TypeId>,
}

impl<C: InitializerChecks> InitializerWalk<'_, C> {
    /// Walks `initializer`, which initializes a place of the type
    /// `declared`. `span` locates the place.
    fn initializer(
        &mut self,
        initializer: &InitialValueAssignmentKind,
        declared: TypeId,
        span: SourceSpan,
    ) {
        match initializer {
            InitialValueAssignmentKind::Array(array) => {
                self.array(declared, &array.initial_values, span)
            }
            InitialValueAssignmentKind::Structure(structure) => {
                self.members(declared, &structure.elements_init)
            }
            InitialValueAssignmentKind::FunctionBlock(block) => self.members(declared, &block.init),
            _ => {}
        }
    }

    /// Walks the array initializer listing `elements` for a place of the
    /// type `array`: the members of each element that is a structure and
    /// each element that is an array initializer, then the initializer
    /// itself.
    fn array(&mut self, array: TypeId, elements: &[ArrayInitialElementKind], span: SourceSpan) {
        let types = Elements {
            record: self.types.innermost_element_type(array),
            element: self.types.element_type(array),
        };
        self.elements(&types, elements, &span);
        self.checks.array(array, elements, span);
    }

    /// Walks the members of each element of `elements` that is a structure,
    /// as a value of the type `types.record`, and each element that is an
    /// array initializer, as an initializer for the type `types.element`.
    fn elements(
        &mut self,
        types: &Elements,
        elements: &[ArrayInitialElementKind],
        span: &SourceSpan,
    ) {
        for element in elements {
            match element {
                ArrayInitialElementKind::Structure(members) => {
                    if let Some(record) = types.record {
                        self.members(record, members);
                    }
                }
                ArrayInitialElementKind::Array(values) => {
                    if let Some(element) = types.element {
                        self.array(element, values, span.clone());
                    }
                }
                ArrayInitialElementKind::Repeated(repeated) => {
                    if let Some(inner) = repeated.init.as_ref() {
                        self.elements(types, std::slice::from_ref(inner), span);
                    }
                }
                ArrayInitialElementKind::Constant(_)
                | ArrayInitialElementKind::EnumValue(_)
                | ArrayInitialElementKind::Expression(_) => {}
            }
        }
    }

    /// Walks the members of a structure or function block instance
    /// initializer for the type `record`, each with the type the environment
    /// records for its field.
    fn members(&mut self, record: TypeId, members: &[StructureElementInit]) {
        for member in members {
            self.checks.member(record, member);
            let Some(field) = self.types.field_type(record, &member.name) else {
                continue;
            };
            match &member.init {
                StructInitialValueAssignmentKind::Array(values) => {
                    self.array(field, values, member.name.span())
                }
                StructInitialValueAssignmentKind::Structure(members) => {
                    self.members(field, members)
                }
                StructInitialValueAssignmentKind::Constant(_)
                | StructInitialValueAssignmentKind::EnumeratedValue(_)
                | StructInitialValueAssignmentKind::Expression(_)
                | StructInitialValueAssignmentKind::LateBound(_) => {}
            }
        }
    }
}

impl<C: InitializerChecks> DiagnosticVisitor for InitializerWalk<'_, C> {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.checks.into_diagnostics()
    }
}

impl<C: InitializerChecks> Visitor<Infallible> for InitializerWalk<'_, C> {
    type Value = ();

    fn visit_var_decl(&mut self, node: &VarDecl) -> Result<(), Infallible> {
        if let Some(declared) = node.type_id {
            self.initializer(&node.initializer, declared, node.identifier.span());
        }
        node.recurse_visit(self)
    }

    fn visit_simple_declaration(&mut self, node: &SimpleDeclaration) -> Result<(), Infallible> {
        if let Some(declared) = self.types.id_of(&node.type_name) {
            self.initializer(&node.spec_and_init, declared, node.type_name.span());
        }
        node.recurse_visit(self)
    }

    fn visit_array_declaration(&mut self, node: &ArrayDeclaration) -> Result<(), Infallible> {
        if let Some(declared) = self.types.id_of(&node.type_name) {
            self.array(declared, &node.init, node.type_name.span());
        }
        node.recurse_visit(self)
    }

    fn visit_structure_declaration(
        &mut self,
        node: &StructureDeclaration,
    ) -> Result<(), Infallible> {
        if let Some(structure) = self.types.id_of(&node.type_name) {
            for element in &node.elements {
                if let Some(field) = self.types.field_type(structure, &element.name) {
                    self.initializer(&element.init, field, element.name.span());
                }
            }
        }
        node.recurse_visit(self)
    }

    fn visit_structure_initialization_type_declaration(
        &mut self,
        node: &StructureInitializationTypeDeclaration,
    ) -> Result<(), Infallible> {
        if let Some(base) = self.types.id_of(&node.init.type_name) {
            self.members(base, &node.init.elements_init);
        }
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests {
    use ironplc_dsl::{
        common::{ArrayInitialElementKind, StructureElementInit},
        core::SourceSpan,
        diagnostic::Diagnostic,
        type_id::TypeId,
    };

    use super::{run_initializer_rule, InitializerChecks};
    use crate::{
        test_helpers::parse_and_resolve_types_with_context, type_environment::TypeEnvironment,
    };

    /// One array initializer the walk reached: the name of the type it
    /// initializes, or `<inline>` for an array type of no name, the number of
    /// elements it lists, and the text its span locates.
    type Walked = (String, usize, String);

    /// Records each array initializer the walk reaches into `seen`.
    struct Recorder<'a> {
        types: &'a TypeEnvironment,
        program: &'a str,
        seen: &'a mut Vec<Walked>,
    }

    impl InitializerChecks for Recorder<'_> {
        fn array(&mut self, array: TypeId, elements: &[ArrayInitialElementKind], span: SourceSpan) {
            let name = self
                .types
                .name_of(array)
                .map_or_else(|| String::from("<inline>"), ToString::to_string);
            let place = self.program[span.start..span.end].to_string();
            self.seen.push((name, elements.len(), place));
        }

        fn into_diagnostics(self) -> Vec<Diagnostic> {
            Vec::new()
        }
    }

    /// The array initializers the walk reaches in `program`, in order,
    /// including those that list no values.
    fn walked_all(program: &str) -> Vec<Walked> {
        let (library, context) = parse_and_resolve_types_with_context(program);
        let mut seen = Vec::new();
        let checks = Recorder {
            types: context.types(),
            program,
            seen: &mut seen,
        };
        assert!(run_initializer_rule(context.types(), checks, &library).is_ok());
        seen
    }

    /// The array initializers the walk reaches in `program` that list at
    /// least one value, in order.
    fn walked(program: &str) -> Vec<Walked> {
        let mut walked = walked_all(program);
        walked.retain(|(_, count, _)| *count > 0);
        walked
    }

    /// `(name, count, place)` as [`Walked`].
    fn at(name: &str, count: usize, place: &str) -> Walked {
        (name.to_string(), count, place.to_string())
    }

    #[test]
    fn run_initializer_rule_when_variable_has_array_initializer_then_walks_it() {
        let walked = walked(
            "
TYPE ROW : ARRAY[1..3] OF DINT; END_TYPE
PROGRAM main
VAR
    named : ROW := [1, 2];
    inline : ARRAY[1..2] OF DINT := [3];
END_VAR
END_PROGRAM",
        );

        assert_eq!(walked, [at("ROW", 2, "named"), at("<inline>", 1, "inline")]);
    }

    #[test]
    fn run_initializer_rule_when_array_declared_without_values_then_walks_empty_initializer() {
        let walked = walked_all(
            "
TYPE ROW : ARRAY[1..3] OF DINT; END_TYPE
PROGRAM main
VAR
    inline : ARRAY[1..2] OF DINT;
END_VAR
END_PROGRAM",
        );

        assert_eq!(walked, [at("ROW", 0, "ROW"), at("<inline>", 0, "inline")]);
    }

    #[test]
    fn run_initializer_rule_when_type_declarations_give_defaults_then_walks_each() {
        // Declarations are walked in dependency order, not as written.
        let mut walked = walked(
            "
TYPE
    ROW : ARRAY[1..3] OF DINT := [1, 2, 3];
    ALIAS : ROW := [4];
    S : STRUCT items : ROW := [5, 6]; END_STRUCT;
END_TYPE",
        );

        walked.sort();
        assert_eq!(
            walked,
            [
                at("ALIAS", 1, "ALIAS"),
                at("ROW", 2, "items"),
                at("ROW", 3, "ROW")
            ]
        );
    }

    #[test]
    fn run_initializer_rule_when_arrays_inside_structure_initializers_then_walks_inner_first() {
        let walked = walked(
            "
TYPE
    ROW : ARRAY[1..2] OF DINT;
    S : STRUCT items : ROW; END_STRUCT;
    OUTER : STRUCT inner : S; END_STRUCT;
    LIST : ARRAY[1..3] OF S;
END_TYPE
PROGRAM main
VAR
    nested : OUTER := (inner := (items := [1]));
    list : LIST := [(items := [2]), 2((items := [3, 4]))];
END_VAR
END_PROGRAM",
        );

        assert_eq!(
            walked,
            [
                at("ROW", 1, "items"),
                at("ROW", 1, "items"),
                at("ROW", 2, "items"),
                at("LIST", 2, "list")
            ]
        );
    }

    #[test]
    fn run_initializer_rule_when_elements_are_array_initializers_then_walks_each_as_element_type() {
        let walked = walked(
            "
TYPE
    ROW : ARRAY[1..3] OF DINT;
    S : STRUCT items : ROW; END_STRUCT;
    PAIR : ARRAY[1..2] OF S;
END_TYPE
PROGRAM main
VAR
    rows : ARRAY[1..2] OF ROW := [[1, 2], 2([3])];
    pairs : ARRAY[1..2] OF PAIR := [[(items := [4])]];
END_VAR
END_PROGRAM",
        );

        assert_eq!(
            walked,
            [
                at("ROW", 2, "rows"),
                at("ROW", 1, "rows"),
                at("<inline>", 2, "rows"),
                at("ROW", 1, "items"),
                at("PAIR", 1, "pairs"),
                at("<inline>", 1, "pairs")
            ]
        );
    }

    #[test]
    fn run_initializer_rule_when_function_block_initializer_then_walks_members() {
        let walked = walked(
            "
FUNCTION_BLOCK Holder
VAR_INPUT items : ARRAY[1..2] OF DINT; END_VAR
END_FUNCTION_BLOCK
PROGRAM main
VAR
    h : Holder := (items := [1, 2]);
END_VAR
END_PROGRAM",
        );

        assert_eq!(walked, [at("<inline>", 2, "items")]);
    }

    #[test]
    fn run_initializer_rule_when_type_declared_from_structure_then_walks_its_defaults() {
        let walked = walked(
            "
TYPE
    S : STRUCT items : ARRAY[1..2] OF DINT; END_STRUCT;
    S2 : S := (items := [1]);
END_TYPE",
        );

        assert_eq!(walked, [at("<inline>", 1, "items")]);
    }

    /// Records each member the walk reaches into `seen`, as the name of the
    /// type it initializes and the name it gives.
    struct Members<'a> {
        types: &'a TypeEnvironment,
        seen: &'a mut Vec<(String, String)>,
    }

    impl InitializerChecks for Members<'_> {
        fn member(&mut self, record: TypeId, member: &StructureElementInit) {
            let record = self
                .types
                .name_of(record)
                .map_or_else(String::new, ToString::to_string);
            self.seen.push((record, member.name.to_string()));
        }

        fn into_diagnostics(self) -> Vec<Diagnostic> {
            Vec::new()
        }
    }

    #[test]
    fn run_initializer_rule_when_structure_initializers_then_checks_every_member() {
        let program = "
TYPE
    S : STRUCT a : DINT; END_STRUCT;
    OUTER : STRUCT inner : S; END_STRUCT;
    LIST : ARRAY[1..2] OF S;
    S2 : S := (a := 1);
END_TYPE
FUNCTION_BLOCK Block
VAR_INPUT x : DINT; END_VAR
END_FUNCTION_BLOCK
PROGRAM main
VAR
    nested : OUTER := (inner := (missing := 2));
    list : LIST := [(a := 3)];
    b : Block := (x := 4);
END_VAR
END_PROGRAM";
        let (library, context) = parse_and_resolve_types_with_context(program);
        let mut seen = Vec::new();
        let checks = Members {
            types: context.types(),
            seen: &mut seen,
        };

        assert!(run_initializer_rule(context.types(), checks, &library).is_ok());

        // Declarations are walked in dependency order, and a completed
        // initializer lists the fields the program left out.
        seen.sort();
        seen.dedup();
        let named = |record: &str, member: &str| (record.to_string(), member.to_string());
        assert_eq!(
            seen,
            [
                named("Block", "x"),
                named("OUTER", "inner"),
                named("S", "a"),
                named("S", "missing"),
            ]
        );
    }

    #[test]
    fn run_initializer_rule_when_member_names_no_field_then_skips_it() {
        let walked = walked(
            "
TYPE S : STRUCT items : ARRAY[1..2] OF DINT; END_STRUCT; END_TYPE
PROGRAM main
VAR
    s : S := (missing := [1, 2]);
END_VAR
END_PROGRAM",
        );

        assert!(walked.is_empty(), "{walked:?}");
    }
}

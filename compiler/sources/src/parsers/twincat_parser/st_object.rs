//! Reading the TwinCAT objects whose content is Structured Text: a POU, an
//! interface (Itf), a DUT and a GVL.
//!
//! TwinCAT splits what would normally be a single ST file into separate XML
//! sections. For POUs, the `<Declaration>` contains the header and VAR blocks
//! (e.g. `PROGRAM MAIN VAR ... END_VAR`) while `<Implementation><ST>` contains
//! the body statements. The closing keyword (e.g. `END_PROGRAM`) is implicit
//! in the XML structure and must be reconstructed for the ST parser.
//!
//! A function block's methods are split out the same way, each into its own
//! `<Method>` element with the same `<Declaration>`/`<Implementation>` pair.
//! They are reconstructed as `METHOD ... END_METHOD` and inserted between the
//! function block's declaration and its body, where the grammar expects them.
//! Properties follow the same path: a `<Property>` holds its own
//! `<Declaration>` and a `<Get>` and/or `<Set>` element, each shaped like a
//! method, and is reconstructed as
//! `PROPERTY ... GET ... END_GET SET ... END_SET END_PROPERTY`.
//!
//! Since the ST parser produces byte positions relative to the concatenated
//! text, this module adjusts all positions to point to the correct locations
//! in the original XML file. roxmltree hands over decoded text, whose bytes are
//! not the file's (a CRLF is one `\n`, for one), so [`cdata_text`] records
//! where the file holds each byte of it.

use std::ops::Range;

use ironplc_dsl::{
    common::{GlobalVariableList, Library, LibraryElementKind},
    core::{FileId, Id, SourceSpan},
    diagnostic::{Diagnostic, Label},
    fold::Fold,
};
use ironplc_parser::{attribute::is_qualified_only_list, options::CompilerOptions};
use ironplc_problems::Problem;
use log::debug;

use super::find_child_element;
use crate::parsers::st_parser;

/// Assembles the combined ST text while recording, for every byte of it, where
/// it came from in the XML document.
///
/// Keeping the text and its sources in one place is what makes the mapping
/// back to XML positions reliable: text can only be added through
/// `push_cdata` (read by [`cdata_text`], and therefore mapped) or
/// `push_synthetic` (reconstructed, with no text of its own in the XML).
///
/// The sources are a table with an entry for every byte, so that mapping a
/// position is one lookup, not a search. A library has several positions for
/// every name in it, and the table lives only while one file is read.
struct CombinedText {
    text: String,
    /// The bytes of the XML document that each byte of `text` stands for.
    ///
    /// Every byte of a character has the range of the whole character as the
    /// document writes it, which may be longer: see [`cdata_text`].
    /// Synthetic text has an empty range where the text before it ends.
    sources: Vec<Range<usize>>,
    /// Where the last text that came from the XML document ends in it, or
    /// `None` if there has not been any. An element whose text is empty still
    /// has a place in the document.
    xml_end: Option<usize>,
}

impl CombinedText {
    fn new() -> Self {
        CombinedText {
            text: String::new(),
            sources: Vec::new(),
            xml_end: None,
        }
    }

    /// Append the text of an XML element, as [`cdata_text`] read it.
    fn push_cdata(&mut self, cdata: CombinedText) {
        self.text.push_str(&cdata.text);
        self.sources.extend(cdata.sources);
        self.xml_end = cdata.xml_end.or(self.xml_end);
    }

    /// Append a character that the XML document writes as the bytes `source`.
    fn push_character(&mut self, character: char, source: Range<usize>) {
        self.text.push(character);
        self.xml_end = Some(source.end);
        self.sources
            .extend(std::iter::repeat_n(source, character.len_utf8()));
    }

    /// Append reconstructed text that has no counterpart in the XML document.
    /// It maps to the end of the text before it, the closest real location the
    /// reader can be pointed at.
    fn push_synthetic(&mut self, text: &str) {
        self.text.push_str(text);
        self.sources.resize(self.text.len(), self.end_of_text());
    }

    /// Where the end of the text is in the XML document, as an empty range.
    fn end_of_text(&self) -> Range<usize> {
        let end = self.xml_end.unwrap_or(0);
        end..end
    }

    /// Map a span of the text to the XML document.
    ///
    /// The span goes from where its first byte starts to where its last byte
    /// ends. The two are looked up apart because one offset in the text can be
    /// two in the document: where one CDATA section continues another, the
    /// text before the offset ends ahead of the markers between them, and the
    /// text after it starts behind them. An empty span has no last byte, and
    /// stays empty.
    fn xml_span(&self, start: usize, end: usize) -> Range<usize> {
        let source = |pos: usize| {
            self.sources
                .get(pos)
                .cloned()
                .unwrap_or_else(|| self.end_of_text())
        };
        let first = source(start);
        if start < end {
            first.start..source(end - 1).end
        } else {
            first.start..first.start
        }
    }
}

/// Parse a POU, Itf, DUT or GVL `object` from its `<Declaration>` and, for a
/// POU or Itf, its members and implementation.
pub(super) fn parse(
    object: &roxmltree::Node,
    file_id: &FileId,
    compiler_options: &CompilerOptions,
) -> Result<Library, Diagnostic> {
    let object_type = object.tag_name().name();

    let declaration = find_child_element(object, "Declaration").ok_or_else(|| {
        Diagnostic::problem(
            Problem::TwinCatMalformed,
            Label::file(
                file_id.clone(),
                format!("{object_type} element is missing required 'Declaration' element"),
            ),
        )
    })?;

    let declaration = cdata_text(&declaration);

    match object_type {
        // An interface's Declaration is just the header line (e.g.
        // `INTERFACE I_Drivable EXTENDS I_Base`) with no Implementation —
        // structurally identical to how parse_pou already handles a POU
        // with an absent Implementation element.
        "POU" | "Itf" => parse_pou(declaration, object, file_id, compiler_options),
        "DUT" => parse_combined(declaration, file_id, compiler_options),
        "GVL" => {
            let qualified_only = is_qualified_only_list(&declaration.text, compiler_options);
            parse_combined(declaration, file_id, compiler_options)
                .and_then(|library| global_variable_list(object, qualified_only, library, file_id))
        }
        _ => unreachable!(),
    }
}

/// Parse a POU by combining declaration + members + implementation + closing
/// keyword.
///
/// TwinCAT POU declarations contain the header (`PROGRAM MAIN`) and VAR blocks,
/// but omit the closing keyword. We detect the POU type from the declaration
/// text and append the appropriate `END_xxx` keyword.
fn parse_pou(
    declaration: CombinedText,
    object: &roxmltree::Node,
    file_id: &FileId,
    compiler_options: &CompilerOptions,
) -> Result<Library, Diagnostic> {
    let implementation = extract_implementation(object, file_id)?;
    let closing = closing_keyword(&declaration.text);

    let mut builder = declaration;

    match closing {
        // Methods and properties follow the function block's or program's
        // VAR blocks and precede its body, which is where
        // `function_block_declaration` and `program_declaration` expect them.
        // The XML stores them after `<Implementation>`, so the combined text
        // is not in document order; mapping an offset back to the XML relies
        // only on the order of the combined text.
        "END_FUNCTION_BLOCK" | "END_PROGRAM" => {
            append_members(&mut builder, object, MemberForm::Declaration, file_id)?
        }
        // An interface holds only method and property prototypes.
        "END_INTERFACE" => append_members(&mut builder, object, MemberForm::Prototype, file_id)?,
        _ => {}
    }

    builder.push_synthetic("\n");
    builder.push_cdata(implementation);

    builder.push_synthetic("\n");
    builder.push_synthetic(closing);

    parse_combined(builder, file_id, compiler_options)
}

/// Parse combined ST text, and point the positions in the result into the XML.
///
/// A DUT's `TYPE...END_TYPE` block and a GVL's `VAR_GLOBAL...END_VAR` blocks
/// are complete Structured Text on their own, so their declaration comes here
/// with nothing to reconstruct.
fn parse_combined(
    combined: CombinedText,
    file_id: &FileId,
    compiler_options: &CompilerOptions,
) -> Result<Library, Diagnostic> {
    debug!("Combined ST ({} bytes)", combined.text.len());

    let result = st_parser::parse(&combined.text, file_id, compiler_options);

    match result {
        Ok(library) => {
            let mut adjuster = PositionAdjuster {
                combined: &combined,
            };
            adjuster.fold_library(library)
        }
        Err(diag) => Err(adjust_diagnostic(&combined, diag)),
    }
}

/// Makes the `VAR_GLOBAL` blocks of a GVL's parsed declaration into one
/// global variable list, named by the GVL's `Name` attribute.
///
/// The name is the list's namespace (see [`GlobalVariableList`]), and
/// TwinCAT keeps it only in the XML, so a GVL without one is malformed. Its span is the
/// attribute's value, which is where the name is written.
///
/// TwinCAT's editor accepts only `VAR_GLOBAL` blocks in a GVL's
/// declaration, so anything else there is malformed too.
///
/// `qualified_only` is whether the declaration has the attribute of that
/// name. The parsed `library` does not say, since the grammar skips pragmas.
fn global_variable_list(
    object: &roxmltree::Node,
    qualified_only: bool,
    library: Library,
    file_id: &FileId,
) -> Result<Library, Diagnostic> {
    let name = object.attribute_node("Name").ok_or_else(|| {
        Diagnostic::problem(
            Problem::TwinCatMalformed,
            Label::file(
                file_id.clone(),
                "GVL element is missing required 'Name' attribute".to_string(),
            ),
        )
    })?;
    let range = name.range_value();
    let name = Id::from(name.value()).with_position(SourceSpan {
        start: range.start,
        end: range.end,
        file_id: file_id.clone(),
    });

    let mut variables = Vec::new();
    for element in library.elements {
        match element {
            LibraryElementKind::GlobalVarDeclarations(decls) => variables.extend(decls),
            _ => {
                return Err(Diagnostic::problem(
                    Problem::TwinCatMalformed,
                    Label::file(
                        file_id.clone(),
                        "GVL declaration may contain only VAR_GLOBAL blocks".to_string(),
                    ),
                ));
            }
        }
    }

    Ok(Library {
        elements: vec![LibraryElementKind::GlobalVariableList(GlobalVariableList {
            name,
            qualified_only,
            variables,
        })],
    })
}

/// Adjust a diagnostic's source positions from combined-text-relative to
/// original-XML-relative.
fn adjust_diagnostic(combined: &CombinedText, mut diag: Diagnostic) -> Diagnostic {
    for label in std::iter::once(&mut diag.primary).chain(&mut diag.secondary) {
        let xml = combined.xml_span(label.location.start, label.location.end);
        label.location.start = xml.start;
        label.location.end = xml.end;
    }
    diag
}

/// Fold transform that adjusts all SourceSpan positions in a Library.
struct PositionAdjuster<'a> {
    combined: &'a CombinedText,
}

impl Fold<Diagnostic> for PositionAdjuster<'_> {
    fn fold_source_span(&mut self, node: SourceSpan) -> Result<SourceSpan, Diagnostic> {
        let xml = self.combined.xml_span(node.start, node.end);
        Ok(SourceSpan {
            start: xml.start,
            end: xml.end,
            file_id: node.file_id,
        })
    }
}

/// The keywords that open a POU declaration, each with its closing keyword.
/// `FUNCTION_BLOCK` comes before `FUNCTION` since `FUNCTION` is a prefix.
const POU_KEYWORDS: [(&str, &str); 4] = [
    ("FUNCTION_BLOCK", "END_FUNCTION_BLOCK"),
    ("FUNCTION", "END_FUNCTION"),
    ("PROGRAM", "END_PROGRAM"),
    ("INTERFACE", "END_INTERFACE"),
];

/// Detect the POU type from the declaration text and return the closing keyword.
fn closing_keyword(declaration: &str) -> &'static str {
    let header = skip_leading_trivia(declaration);
    POU_KEYWORDS
        .iter()
        .find(|(open, _)| {
            header
                .get(..open.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(open))
        })
        // Fallback — the ST parser will report a more specific error
        .map_or("", |(_, close)| close)
}

/// Skip the whitespace, comments and pragmas before the POU keyword, such as
/// a header comment or `{attribute 'hide'}`.
///
/// The comment forms are those of the lexer's `Comment` token, none of which
/// nest. An unterminated comment or pragma stops the skipping, so no keyword
/// is found and the ST parser reports the problem.
fn skip_leading_trivia(text: &str) -> &str {
    const DELIMITED: [(&str, &str); 3] = [("(*", "*)"), ("/*", "*/"), ("{", "}")];

    let mut rest = text.trim_start();
    loop {
        let after = if let Some(comment) = rest.strip_prefix("//") {
            Some(comment.find('\n').map_or("", |end| &comment[end..]))
        } else {
            DELIMITED.iter().find_map(|(open, close)| {
                let body = rest.strip_prefix(open)?;
                body.find(close).map(|end| &body[end + close.len()..])
            })
        };
        match after {
            Some(after) => rest = after.trim_start(),
            None => return rest,
        }
    }
}

/// Whether the members being appended carry bodies (a function block's) or
/// only signatures (an interface's).
#[derive(Clone, Copy)]
enum MemberForm {
    /// `METHOD ... END_METHOD` and `PROPERTY ... END_PROPERTY` with bodies,
    /// as `function_block_declaration` expects.
    Declaration,
    /// Method and property prototypes, as `interface_declaration` expects.
    /// An element that carries an implementation is malformed.
    Prototype,
}

/// Append every `<Method>` and `<Property>` child of a POU or interface to
/// the combined text, in document order, as inline `METHOD ... END_METHOD`
/// and `PROPERTY ... END_PROPERTY` declarations or prototypes.
///
/// TwinCAT stores each method and property as a sibling element rather than
/// inline in the POU's own `<Declaration>`. A method element has the same
/// shape as the POU itself: a `<Declaration>` (which already begins with the
/// `METHOD` keyword and holds the signature and VAR blocks) and an optional
/// `<Implementation><ST>` with the body. Only the closing `END_METHOD` is
/// implicit in the XML structure and has to be reconstructed.
///
/// Only function block, program and interface members are appended. The
/// member rules are not reachable from `function_declaration`, so a member
/// of a `FUNCTION` has nowhere to go in the grammar and is still dropped.
fn append_members(
    builder: &mut CombinedText,
    pou: &roxmltree::Node,
    form: MemberForm,
    file_id: &FileId,
) -> Result<(), Diagnostic> {
    for member in pou.children().filter(|n| n.is_element()) {
        match member.tag_name().name() {
            "Method" => {
                append_member_block(builder, &member, "Method", "END_METHOD", form, file_id)?
            }
            "Property" => append_property(builder, &member, form, file_id)?,
            _ => {}
        }
    }

    Ok(())
}

/// Append one `<Property>` element.
///
/// Its `<Declaration>` holds only the `PROPERTY name : type` header. Each
/// accessor is a `<Get>` or `<Set>` child shaped like a method, whose
/// `<Declaration>` holds only its VAR blocks, so the opening `GET`/`SET`
/// keyword is implicit as well as the closing one.
fn append_property(
    builder: &mut CombinedText,
    property: &roxmltree::Node,
    form: MemberForm,
    file_id: &FileId,
) -> Result<(), Diagnostic> {
    let declaration = required_declaration(property, "Property", file_id)?;
    builder.push_synthetic("\n");
    builder.push_cdata(cdata_text(&declaration));

    for (tag, opening, closing) in [("Get", "GET", "END_GET"), ("Set", "SET", "END_SET")] {
        if let Some(accessor) = find_child_element(property, tag) {
            builder.push_synthetic("\n");
            builder.push_synthetic(opening);
            append_member_block(builder, &accessor, tag, closing, form, file_id)?;
        }
    }

    builder.push_synthetic("\nEND_PROPERTY");
    Ok(())
}

/// Append one element that carries a `<Declaration>` and, for a
/// [`MemberForm::Declaration`], an optional `<Implementation><ST>`, followed
/// by the `closing` keyword that the XML structure leaves implicit.
///
/// `kind` names the element in the diagnostic when its `<Declaration>` is
/// missing, or when a prototype has an implementation.
fn append_member_block(
    builder: &mut CombinedText,
    element: &roxmltree::Node,
    kind: &str,
    closing: &str,
    form: MemberForm,
    file_id: &FileId,
) -> Result<(), Diagnostic> {
    let declaration = required_declaration(element, kind, file_id)?;
    let implementation = extract_implementation(element, file_id)?;

    builder.push_synthetic("\n");
    builder.push_cdata(cdata_text(&declaration));

    match form {
        MemberForm::Declaration => {
            builder.push_synthetic("\n");
            builder.push_cdata(implementation);
        }
        MemberForm::Prototype => {
            if !implementation.text.trim().is_empty() {
                return Err(Diagnostic::problem(
                    Problem::TwinCatMalformed,
                    Label::file(
                        file_id.clone(),
                        format!(
                            "Interface {kind} '{}' has an implementation, but an interface member only declares a signature",
                            element.attribute("Name").unwrap_or("<unnamed>")
                        ),
                    ),
                ));
            }
        }
    }

    builder.push_synthetic("\n");
    builder.push_synthetic(closing);

    Ok(())
}

/// The `<Declaration>` child of `element`, which TwinCAT always writes.
/// `kind` names the element in the diagnostic when it is missing.
fn required_declaration<'a>(
    element: &'a roxmltree::Node,
    kind: &str,
    file_id: &FileId,
) -> Result<roxmltree::Node<'a, 'a>, Diagnostic> {
    find_child_element(element, "Declaration").ok_or_else(|| {
        Diagnostic::problem(
            Problem::TwinCatMalformed,
            Label::file(
                file_id.clone(),
                format!(
                    "{kind} '{}' is missing required 'Declaration' element",
                    element.attribute("Name").unwrap_or("<unnamed>")
                ),
            ),
        )
    })
}

/// Read the ST implementation of an element that has an `<Implementation>`
/// child — a POU or one of its methods. It is empty if there is none.
fn extract_implementation(
    pou: &roxmltree::Node,
    file_id: &FileId,
) -> Result<CombinedText, Diagnostic> {
    let implementation = match find_child_element(pou, "Implementation") {
        Some(elem) => elem,
        None => return Ok(CombinedText::new()),
    };

    if let Some(st) = find_child_element(&implementation, "ST") {
        return Ok(cdata_text(&st));
    }

    // Check for unsupported implementation languages
    for child in implementation.children().filter(|n| n.is_element()) {
        let lang = child.tag_name().name();
        if matches!(lang, "FBD" | "LD" | "IL" | "SFC") {
            return Err(Diagnostic::problem(
                Problem::XmlBodyTypeNotSupported,
                Label::file(
                    file_id.clone(),
                    format!(
                        "POU uses {lang} which is not supported. Use ST (Structured Text) instead."
                    ),
                ),
            ));
        }
    }

    Ok(CombinedText::new())
}

/// Read the text of `node`, mapped to where the XML document holds it. It is
/// empty if the node has no text.
///
/// roxmltree decodes the text, so its bytes are not the document's:
///
/// - a CRLF is one `\n`
/// - outside a CDATA section, a reference such as `&lt;` is the character it
///   stands for
/// - text and CDATA sections that follow each other are one text, without the
///   markers. ST that contains `]]>`, such as `a[b[1]]>5`, needs two sections
///
/// This walks the decoded text and the document together, one character at a
/// time.
///
/// The parser still gets the decoded text. The document's own bytes cannot take
/// its place: the node's range covers only the first of the sections it joins,
/// so the ST in the others would be lost.
fn cdata_text(node: &roxmltree::Node) -> CombinedText {
    let mut combined = CombinedText::new();
    let Some(text_node) = node.children().find(|n| n.is_text()) else {
        return combined;
    };

    let mut cursor = XmlTextCursor {
        document: node.document().input_text(),
        pos: text_node.range().start,
        in_cdata: false,
    };
    // Enter the first section even if it is empty, so that a position in an
    // empty body is between its markers.
    cursor.skip_marker();
    combined.xml_end = Some(cursor.pos);

    for character in text_node.text().unwrap_or("").chars() {
        while cursor.skip_marker() {}
        combined.push_character(character, cursor.take_character(character));
    }

    combined
}

/// A position in the XML document, within the text of one element.
struct XmlTextCursor<'a> {
    document: &'a str,
    pos: usize,
    /// Whether `pos` is inside a CDATA section, where `&` is only itself.
    in_cdata: bool,
}

impl XmlTextCursor<'_> {
    fn rest(&self) -> &str {
        self.document.get(self.pos..).unwrap_or("")
    }

    /// Step over the marker that opens or closes a CDATA section, if one is
    /// next. Returns whether it was.
    fn skip_marker(&mut self) -> bool {
        let marker = if self.in_cdata { "]]>" } else { "<![CDATA[" };
        let found = self.rest().starts_with(marker);
        if found {
            self.pos += marker.len();
            self.in_cdata = !self.in_cdata;
        }
        found
    }

    /// Step over the bytes that the document writes the decoded `character` as,
    /// and return where they are.
    ///
    /// A reference is always one character, because roxmltree rejects a
    /// document that declares entities of its own. A lone CR also decodes to
    /// `\n`, but is as long as it.
    fn take_character(&mut self, character: char) -> Range<usize> {
        let rest = self.rest();
        let reference_end = (!self.in_cdata && rest.starts_with('&'))
            .then(|| rest.find(';'))
            .flatten();
        let len = match reference_end {
            Some(end) => end + 1,
            None if rest.starts_with("\r\n") => 2,
            None => character.len_utf8(),
        };
        let start = self.pos;
        self.pos += len;
        start..self.pos
    }
}

#[cfg(test)]
mod tests;

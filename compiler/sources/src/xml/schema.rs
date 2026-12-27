//! PLCopen XML schema structures
//!
//! These structs map to the PLCopen TC6 XML v2.01 schema.
//! Only the elements needed for IronPLC are implemented.
//! These are plain data structures populated by the roxmltree-based parser.

use std::ops::Range;

/// A string value with its byte position in the source XML document.
///
/// This type preserves the source location of string values extracted from
/// XML attributes, allowing accurate error reporting that points to the
/// original location in the XML file.
#[derive(Debug, Clone)]
pub struct LocatedString {
    /// The string value
    pub value: String,
    /// Byte range in the original XML document (start..end)
    pub range: Range<usize>,
}

impl LocatedString {
    /// Create a new LocatedString with the given value and range
    pub fn new(value: String, range: Range<usize>) -> Self {
        Self { value, range }
    }

    /// Create a LocatedString with no position information (for defaults)
    pub fn unlocated(value: String) -> Self {
        Self { value, range: 0..0 }
    }

    /// Extract an attribute value with its source location from an XML node.
    ///
    /// If the attribute doesn't exist, returns a LocatedString with an empty value
    /// and no location information.
    pub fn from_node(node: roxmltree::Node, attr_name: &str) -> Self {
        for attr in node.attributes() {
            if attr.name() == attr_name {
                return Self::new(attr.value().to_string(), attr.range_value());
            }
        }
        Self::default()
    }

    /// Extract an optional attribute value with its source location from an XML node.
    ///
    /// Returns None if the attribute doesn't exist.
    pub fn from_node_optional(node: roxmltree::Node, attr_name: &str) -> Option<Self> {
        for attr in node.attributes() {
            if attr.name() == attr_name {
                return Some(Self::new(attr.value().to_string(), attr.range_value()));
            }
        }
        None
    }

    /// Get the string value
    pub fn as_str(&self) -> &str {
        &self.value
    }
}

impl Default for LocatedString {
    fn default() -> Self {
        Self {
            value: String::new(),
            range: 0..0,
        }
    }
}

impl std::fmt::Display for LocatedString {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.value)
    }
}

impl PartialEq<&str> for LocatedString {
    fn eq(&self, other: &&str) -> bool {
        self.value == *other
    }
}

impl PartialEq<str> for LocatedString {
    fn eq(&self, other: &str) -> bool {
        self.value == other
    }
}

impl PartialEq<String> for LocatedString {
    fn eq(&self, other: &String) -> bool {
        &self.value == other
    }
}

/// The root project element
#[derive(Debug, Default)]
pub struct Project {
    pub file_header: FileHeader,
    pub content_header: ContentHeader,
    pub types: Types,
    pub instances: Option<Instances>,
}

/// File header with metadata about the exporting tool
#[derive(Debug, Default)]
pub struct FileHeader {
    pub company_name: String,
    pub company_url: Option<String>,
    pub product_name: String,
    pub product_version: String,
    pub product_release: Option<String>,
    pub creation_date_time: String,
    pub content_description: Option<String>,
}

/// Content header with project metadata
#[derive(Debug, Default)]
pub struct ContentHeader {
    pub name: String,
    pub version: Option<String>,
    pub modification_date_time: Option<String>,
    pub organization: Option<String>,
    pub author: Option<String>,
    pub language: Option<String>,
    pub comment: Option<String>,
    pub coordinate_info: CoordinateInfo,
}

/// Coordinate information for graphical editors (we ignore the details)
#[derive(Debug, Default)]
pub struct CoordinateInfo {
    pub fbd: Scaling,
    pub ld: Scaling,
    pub sfc: Scaling,
}

/// Scaling information (we just capture it, don't use it)
#[derive(Debug, Default)]
pub struct Scaling {
    pub scaling: ScalingValue,
}

#[derive(Debug, Default)]
pub struct ScalingValue {
    pub x: String,
    pub y: String,
}

/// Container for types (data types and POUs)
#[derive(Debug, Default)]
pub struct Types {
    pub data_types: DataTypes,
    pub pous: Pous,
}

/// Container for data type declarations
#[derive(Debug, Default)]
pub struct DataTypes {
    pub data_type: Vec<DataTypeDecl>,
}

/// A data type declaration
#[derive(Debug)]
pub struct DataTypeDecl {
    pub name: LocatedString,
    pub base_type: DataType,
    pub initial_value: Option<Value>,
    /// The value of the attribute `pack_mode`, which CODESYS stores in the
    /// type's `<addData>`.
    pub pack_mode: Option<String>,
}

/// A data type reference (exactly one variant)
///
/// In PLCopen XML, a type element contains exactly one child element
/// indicating the type. This enum represents that constraint.
#[derive(Debug, Clone, Default)]
pub enum DataType {
    // Elementary types (empty elements)
    #[default]
    Bool,
    Byte,
    Word,
    DWord,
    LWord,
    SInt,
    Int,
    DInt,
    LInt,
    USInt,
    UInt,
    UDInt,
    ULInt,
    Real,
    LReal,
    Time,
    Date,
    DateAndTime,
    TimeOfDay,

    // String types with optional length
    String {
        length: Option<String>,
    },
    WString {
        length: Option<String>,
    },

    // Generic ANY types
    Any,
    AnyDerived,
    AnyElementary,
    AnyMagnitude,
    AnyNum,
    AnyReal,
    AnyInt,
    AnyBit,
    AnyString,
    AnyDate,

    // Derived types
    Derived(DerivedType),
    Array(Box<ArrayType>),
    Enum(EnumType),
    Struct(StructType),
    SubrangeSigned(Box<SubrangeSigned>),
    SubrangeUnsigned(Box<SubrangeUnsigned>),
    Pointer(Box<PointerType>),
}

/// Reference to a named type
#[derive(Debug, Clone)]
pub struct DerivedType {
    pub name: LocatedString,
}

/// Array type
#[derive(Debug, Clone)]
pub struct ArrayType {
    pub dimension: Vec<Dimension>,
    pub base_type: DataType,
}

/// Array dimension
#[derive(Debug, Clone)]
pub struct Dimension {
    pub lower: String,
    pub upper: String,
}

/// Enumeration type
#[derive(Debug, Clone)]
pub struct EnumType {
    pub values: EnumValues,
    pub base_type: Option<Box<DataType>>,
}

/// Container for enumeration values
#[derive(Debug, Clone)]
pub struct EnumValues {
    pub value: Vec<EnumValue>,
}

/// Single enumeration value
#[derive(Debug, Clone)]
pub struct EnumValue {
    pub name: LocatedString,
    pub value: Option<String>,
}

/// Structure type
#[derive(Debug, Clone)]
pub struct StructType {
    pub variable: Vec<StructMember>,
}

/// Structure member (uses same structure as variable)
#[derive(Debug, Clone)]
pub struct StructMember {
    pub name: LocatedString,
    pub member_type: DataType,
    pub initial_value: Option<Value>,
}

/// Signed subrange type
#[derive(Debug, Clone)]
pub struct SubrangeSigned {
    pub lower: String,
    pub upper: String,
    pub base_type: DataType,
}

/// Unsigned subrange type
#[derive(Debug, Clone)]
pub struct SubrangeUnsigned {
    pub lower: String,
    pub upper: String,
    pub base_type: DataType,
}

/// Pointer type
#[derive(Debug, Clone)]
pub struct PointerType {
    pub base_type: DataType,
}

/// Container for POUs
#[derive(Debug, Default)]
pub struct Pous {
    pub pou: Vec<Pou>,
}

/// Program Organization Unit
#[derive(Debug)]
pub struct Pou {
    pub name: LocatedString,
    pub pou_type: PouType,
    pub global_id: Option<String>,
    pub interface: Option<Interface>,
    pub body: Option<Body>,
    pub actions: Option<Actions>,
    pub transitions: Option<Transitions>,
    /// Methods CODESYS stores in the POU's `<addData>` (see [`PouMethod`]).
    pub methods: Vec<PouMethod>,
    /// Properties CODESYS stores in the POU's `<addData>` (see
    /// [`PouProperty`]).
    pub properties: Vec<PouProperty>,
}

/// A method of a POU, which CODESYS exports as a `<Method>` element under
/// `<addData><data name="http://www.3s-software.com/plcopenxml/method">`.
/// TC6 has no element for a method, so this is the vendor's extension.
#[derive(Debug)]
pub struct PouMethod {
    pub name: LocatedString,
    /// The return type and parameters, in the same form as a POU's.
    pub interface: Option<Interface>,
    /// The access modifier CODESYS writes in the interface's `<addData>`,
    /// or `None` when it writes none.
    pub access: Option<AccessModifier>,
    /// Whether the method is ABSTRACT, which CODESYS writes only in the
    /// declaration it copies into `<InterfaceAsPlainText>`.
    pub is_abstract: bool,
    pub body: Option<Body>,
    /// Byte range of the `<Method>` element in the source XML.
    pub range: Range<usize>,
}

/// An access modifier, which CODESYS writes as an attribute of an
/// `<AccessModifiers>` element, as in `<AccessModifiers Private="true" />`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessModifier {
    Public,
    Private,
    Protected,
    Internal,
}

/// A property of a POU, which CODESYS exports as a `<Property>` element
/// under `<addData><data name="http://www.3s-software.com/plcopenxml/property">`.
#[derive(Debug)]
pub struct PouProperty {
    pub name: LocatedString,
    /// The `<returnType>` is the property's type.
    pub interface: Option<Interface>,
    pub get: Option<PropertyAccessor>,
    pub set: Option<PropertyAccessor>,
    /// Whether the property is ABSTRACT, as for [`PouMethod::is_abstract`].
    pub is_abstract: bool,
    /// Byte range of the `<Property>` element in the source XML.
    pub range: Range<usize>,
}

/// A `<GetAccessor>` or `<SetAccessor>` of a [`PouProperty`].
#[derive(Debug)]
pub struct PropertyAccessor {
    /// The accessor's local variables.
    pub interface: Option<Interface>,
    pub body: Option<Body>,
    /// Byte range of the accessor element in the source XML.
    pub range: Range<usize>,
}

/// POU type enumeration
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PouType {
    Function,
    FunctionBlock,
    #[default]
    Program,
}

/// POU interface (variable declarations)
#[derive(Debug, Default)]
pub struct Interface {
    pub return_type: Option<DataType>,
    pub local_vars: Vec<VarList>,
    pub temp_vars: Vec<VarList>,
    pub input_vars: Vec<VarList>,
    pub output_vars: Vec<VarList>,
    pub in_out_vars: Vec<VarList>,
    pub external_vars: Vec<VarList>,
    pub global_vars: Vec<VarList>,
}

/// List of variables with shared attributes
#[derive(Debug, Default)]
pub struct VarList {
    pub name: Option<String>,
    pub constant: bool,
    pub retain: bool,
    pub nonretain: bool,
    pub persistent: bool,
    pub variable: Vec<Variable>,
}

/// Variable declaration
#[derive(Debug)]
pub struct Variable {
    pub name: LocatedString,
    pub address: Option<String>,
    pub global_id: Option<String>,
    pub var_type: DataType,
    pub initial_value: Option<Value>,
}

/// POU body (implementation)
#[derive(Debug, Default)]
pub struct Body {
    pub worksheet_name: Option<String>,
    pub global_id: Option<String>,
    pub st: Option<StBody>,
    pub il: Option<String>,
    pub fbd: bool,
    pub ld: bool,
    pub sfc: Option<SfcBody>,
    /// Byte range in the source XML for the language element (ST, IL, FBD, LD, SFC).
    /// Used for accurate error location reporting.
    pub range: Option<Range<usize>>,
}

/// ST body with text content and position information
#[derive(Debug, Clone)]
pub struct StBody {
    pub text: String,
    /// Line offset (0-based) where the text content starts
    pub line_offset: usize,
    /// Column offset (0-based) where the text content starts
    pub col_offset: usize,
}

/// SFC body containing steps, transitions, and action blocks
#[derive(Debug, Clone, Default)]
pub struct SfcBody {
    pub steps: Vec<SfcStep>,
    pub transitions: Vec<SfcTransition>,
    pub action_blocks: Vec<SfcActionBlock>,
}

/// SFC step element
#[derive(Debug, Clone)]
pub struct SfcStep {
    pub name: LocatedString,
    pub initial_step: bool,
    pub global_id: Option<String>,
}

/// SFC transition element
#[derive(Debug, Clone)]
pub struct SfcTransition {
    pub name: Option<LocatedString>,
    pub priority: Option<u32>,
    pub global_id: Option<String>,
    /// Inline ST condition
    pub condition_st: Option<StBody>,
    /// Reference to named transition
    pub condition_reference: Option<String>,
    /// Source step names
    pub from_steps: Vec<LocatedString>,
    /// Target step names
    pub to_steps: Vec<LocatedString>,
}

/// SFC action block - associates actions with steps
#[derive(Debug, Clone)]
pub struct SfcActionBlock {
    pub step_name: LocatedString,
    pub actions: Vec<SfcActionAssociation>,
}

/// SFC action association with qualifier
#[derive(Debug, Clone)]
pub struct SfcActionAssociation {
    pub action_name: LocatedString,
    pub qualifier: Option<String>,
    pub duration: Option<String>,
    pub indicator: Option<String>,
}

/// Container for actions
#[derive(Debug, Default)]
pub struct Actions {
    pub action: Vec<Action>,
}

/// Action definition
#[derive(Debug)]
pub struct Action {
    pub name: LocatedString,
    pub global_id: Option<String>,
    pub body: Body,
}

/// Container for transitions
#[derive(Debug, Default)]
pub struct Transitions {
    pub transition: Vec<Transition>,
}

/// Transition definition
#[derive(Debug)]
pub struct Transition {
    pub name: LocatedString,
    pub global_id: Option<String>,
    pub body: Body,
}

/// Value type (for initial values)
#[derive(Debug, Clone, Default)]
pub struct Value {
    pub simple_value: Option<SimpleValue>,
    pub array_value: Option<ArrayValue>,
    pub struct_value: Option<StructValue>,
}

/// Simple value
#[derive(Debug, Clone)]
pub struct SimpleValue {
    pub value: Option<String>,
}

/// Array value
#[derive(Debug, Clone)]
pub struct ArrayValue {
    pub value: Vec<ArrayValueElement>,
}

/// Array value element with optional repetition
#[derive(Debug, Clone)]
pub struct ArrayValueElement {
    pub repetition_value: Option<String>,
    pub value: Value,
}

/// Struct value
#[derive(Debug, Clone)]
pub struct StructValue {
    pub value: Vec<StructValueElement>,
}

/// Struct value element
#[derive(Debug, Clone)]
pub struct StructValueElement {
    pub member: String,
    pub value: Value,
}

/// Container for instances (configurations)
#[derive(Debug, Default)]
pub struct Instances {
    pub configurations: Configurations,
}

/// Container for configurations
#[derive(Debug, Default)]
pub struct Configurations {
    pub configuration: Vec<Configuration>,
}

/// Configuration declaration
#[derive(Debug)]
pub struct Configuration {
    pub name: LocatedString,
    pub global_id: Option<String>,
    pub resource: Vec<Resource>,
    pub global_vars: Vec<VarList>,
}

/// Resource declaration
#[derive(Debug)]
pub struct Resource {
    pub name: LocatedString,
    pub global_id: Option<String>,
    pub task: Vec<Task>,
    pub global_vars: Vec<VarList>,
    pub pou_instance: Vec<PouInstance>,
}

/// Task configuration
#[derive(Debug)]
pub struct Task {
    pub name: LocatedString,
    pub priority: String,
    pub interval: Option<String>,
    pub single: Option<String>,
    pub global_id: Option<String>,
    pub pou_instance: Vec<PouInstance>,
}

/// POU instance (program instance)
#[derive(Debug)]
pub struct PouInstance {
    pub name: LocatedString,
    pub type_name: LocatedString,
    pub global_id: Option<String>,
}

impl DataType {
    /// Get the type name as a string for diagnostics
    pub fn type_name(&self) -> &'static str {
        match self {
            DataType::Bool => "BOOL",
            DataType::Byte => "BYTE",
            DataType::Word => "WORD",
            DataType::DWord => "DWORD",
            DataType::LWord => "LWORD",
            DataType::SInt => "SINT",
            DataType::Int => "INT",
            DataType::DInt => "DINT",
            DataType::LInt => "LINT",
            DataType::USInt => "USINT",
            DataType::UInt => "UINT",
            DataType::UDInt => "UDINT",
            DataType::ULInt => "ULINT",
            DataType::Real => "REAL",
            DataType::LReal => "LREAL",
            DataType::Time => "TIME",
            DataType::Date => "DATE",
            DataType::DateAndTime => "DATE_AND_TIME",
            DataType::TimeOfDay => "TIME_OF_DAY",
            DataType::String { .. } => "STRING",
            DataType::WString { .. } => "WSTRING",
            DataType::Any => "ANY",
            DataType::AnyDerived => "ANY_DERIVED",
            DataType::AnyElementary => "ANY_ELEMENTARY",
            DataType::AnyMagnitude => "ANY_MAGNITUDE",
            DataType::AnyNum => "ANY_NUM",
            DataType::AnyReal => "ANY_REAL",
            DataType::AnyInt => "ANY_INT",
            DataType::AnyBit => "ANY_BIT",
            DataType::AnyString => "ANY_STRING",
            DataType::AnyDate => "ANY_DATE",
            DataType::Derived(_) => "derived",
            DataType::Array(_) => "ARRAY",
            DataType::Enum(_) => "enum",
            DataType::Struct(_) => "STRUCT",
            DataType::SubrangeSigned(_) => "subrange",
            DataType::SubrangeUnsigned(_) => "subrange",
            DataType::Pointer(_) => "POINTER",
        }
    }
}

impl Body {
    /// Check if this body uses Structured Text
    pub fn is_st(&self) -> bool {
        self.st.is_some()
    }

    /// Check if this body uses an unsupported language
    ///
    /// Returns the language name and byte range if the body uses a language that is not yet
    /// implemented (IL, FBD, LD). ST and SFC are supported.
    pub fn unsupported_language(&self) -> Option<(&'static str, Option<Range<usize>>)> {
        if self.il.is_some() {
            Some(("IL", self.range.clone()))
        } else if self.fbd {
            Some(("FBD", self.range.clone()))
        } else if self.ld {
            Some(("LD", self.range.clone()))
        } else {
            None
        }
    }

    /// Get the ST body if present
    pub fn st_body(&self) -> Option<&StBody> {
        self.st.as_ref()
    }

    /// Get the ST body text if present
    pub fn st_text(&self) -> Option<&str> {
        self.st.as_ref().map(|st| st.text.as_str())
    }
}

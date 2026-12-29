# Design: Beckhoff TwinCAT Dialect Support

## Overview

This document describes the design for parsing Beckhoff TwinCAT 3 extensions to IEC 61131-3 Structured Text. TwinCAT already has partial support in IronPLC — the XML file wrapper (`.TcPOU`, `.TcGVL`, `.TcDUT`) is parsed and ST is extracted from CDATA sections. This design extends support to the Structured Text dialect inside those files: object-oriented extensions, pragma attributes, pointer/reference types, and additional variable sections.

This design implements [ADR-0012](../adrs/0012-accept-vendor-dialect-files-as-is.md) for the Beckhoff TwinCAT dialect.

## Scope

**In scope (parsing):** Accept all syntactically valid TwinCAT ST constructs within `.TcPOU`, `.TcGVL`, and `.TcDUT` files and represent them in the AST without parse errors.

**Out of scope (future):** Semantic analysis of the TwinCAT-specific constructs not listed below (e.g. type checking `POINTER TO` dereferences). Standard IEC 61131-3 semantic analysis continues to run on the standard-compliant portions.

Two constructs originally listed here have since been implemented and are no longer out of scope. Field inheritance through the `EXTENDS` chain is fully resolved, so a plain `EXTENDS` with no `IMPLEMENTS` and no `ABSTRACT` is not flagged as an unsupported extension. Static method dispatch is implemented as Phase 1 of [ADR-0041](../adrs/0041-staged-method-and-interface-dispatch.md); dynamic dispatch through references, pointers, and interface values is Phase 2 and is not decided yet.

## Current State

IronPLC already handles TwinCAT files at the file format level:

- `FileType::TwinCat` detects `.TcPOU`, `.TcGVL`, `.TcDUT` extensions
- `twincat_parser.rs` extracts ST from XML CDATA sections
- Position adjustment maps parse errors back to the original XML file
- POU, GVL, and DUT XML structures are recognized

The gap: the ST content inside CDATA is parsed with the standard IEC 61131-3 grammar, which rejects TwinCAT-specific syntax. The `st_parser::parse` call in `twincat_parser.rs` needs to use TwinCAT dialect options.

## TwinCAT Extensions to Parse

### Priority 1: Object-Oriented Programming

These are the most impactful TwinCAT extensions — they fundamentally extend the grammar with new declaration types and new keywords.

#### 1.1 `METHOD` / `END_METHOD`

Methods are defined within function blocks:

```
FUNCTION_BLOCK FB_Motor
VAR
    bRunning : BOOL;
END_VAR

METHOD Start : BOOL
VAR_INPUT
    speed : INT;
END_VAR
    bRunning := TRUE;
    Start := TRUE;
END_METHOD

METHOD Stop : BOOL
    bRunning := FALSE;
    Stop := TRUE;
END_METHOD
END_FUNCTION_BLOCK
```

**Design:** Add `Method` and `EndMethod` as keyword tokens. The parser recognizes `METHOD name : return_type ... END_METHOD` as a sub-declaration within a `FUNCTION_BLOCK`. Methods have their own variable sections and body, structurally identical to a `FUNCTION`.

In the TwinCAT XML format, methods are separate XML elements within the POU:

```xml
<POU Name="FB_Motor">
  <Declaration><![CDATA[...]]></Declaration>
  <Implementation><ST><![CDATA[...]]></ST></Implementation>
  <Method Name="Start" Id="{guid}">
    <Declaration><![CDATA[METHOD Start : BOOL]]></Declaration>
    <Implementation><ST><![CDATA[...]]></ST></Implementation>
  </Method>
</POU>
```

The `twincat_parser.rs` module needs to iterate over `Method` child elements and parse each one, then attach the parsed methods to the parent FB in the AST.

**Position in the text form:** methods and properties go between the function block's VAR blocks and its body. That is the only order RuSTy accepts (its parser: "function blocks have to start with the method declarations before their implementation"), and the order of the IEC 61131-3 Ed. 3 `FB_Decl` production, `(Method_Decl)* (FB_Body)?`, as recalled; issue #1433 tracks confirming that against the standard's text. TwinCAT and CODESYS keep each member as a separate object, so neither has a textual order of its own. `twincat_parser.rs` therefore inserts the `<Method>` and `<Property>` elements before the POU's `<Implementation>` text, even though they follow it in the XML. No target accepts a body before a member, so IronPLC rejects it with P0002 rather than accept both orders (ADR-0036; issue #1423).

**Members of a PROGRAM:** TwinCAT and CODESYS also add methods and properties below a `PROGRAM`, and RuSTy's grammar accepts them in one. IEC 61131-3 Ed. 3 declares members only in a function block (as recalled; the text was not checked), so `--allow-program-methods` gates them: on for the `rusty`, `codesys` and `twincat` dialects, off for `iec61131-3-ed3`. The grammar takes them where it takes a function block's, and `rule_pou_member_allowed` enforces the flag (ADR-0040). `twincat_parser.rs` inserts a program's `<Method>` and `<Property>` elements as it does a function block's; a `FUNCTION`'s are still dropped. A program calls its methods by bare name, which IronPLC does not resolve yet (P9999).

**AST representation:** `MethodDeclaration` within function block and program declarations, containing the method name, return type, variable sections, and body.

#### 1.2 `PROPERTY` / `END_PROPERTY` with `Get`/`Set`

Properties have separate getter and setter methods:

```
PROPERTY Value : INT

// Getter
GET
VAR
END_VAR
    Value := nInternalValue;
END_GET

// Setter
SET
VAR
END_VAR
    nInternalValue := Value;
END_SET
END_PROPERTY
```

In TwinCAT XML:

```xml
<Property Name="Value" Id="{guid}">
  <Declaration><![CDATA[PROPERTY Value : INT]]></Declaration>
  <Get Name="Get" Id="{guid}">
    <Declaration><![CDATA[]]></Declaration>
    <Implementation><ST><![CDATA[Value := nValue;]]></ST></Implementation>
  </Get>
  <Set Name="Set" Id="{guid}">
    <Declaration><![CDATA[]]></Declaration>
    <Implementation><ST><![CDATA[nValue := Value;]]></ST></Implementation>
  </Set>
</Property>
```

**Design:** `Property`, `EndProperty`, `EndGet` and `EndSet` are keyword tokens, demoted to identifiers unless `allow_fb_inheritance` is set, like `Method`/`EndMethod`. `GET` and `SET` are **not** tokens: the property rule matches an identifier spelled `GET`/`SET` (any case) where an accessor starts. A keyword token would break TwinCAT code under `--dialect twincat`, where the flag is on and `SET` is an ordinary name (the `RS` block's input is `SET`). `GET` and `SET` are each optional, in that order. Properties and methods may interleave, in TwinCAT's file order, between the function block's VAR blocks and its body (see §1.1). The `twincat_parser.rs` module rebuilds this text form from a `<Property>` element: its `<Declaration>` holds only the header, and each `<Get>`/`<Set>` child has its own `<Declaration>` (VAR blocks only) and `<Implementation>`.

**AST representation:** `PropertyDeclaration` (in `dsl/src/oop.rs`) holds the name, the type (`FunctionReturnType`, as a method's return type), and `get`/`set: Option<MethodDeclaration>`, and sits in `FunctionBlockDeclaration::properties`. Each accessor is represented as the method it behaves as: `GET` is a method named after the property with the property type as its return type, and `SET` is a method with no return type and one implicit `VAR_INPUT` named after the property that holds the assigned value. Every scope-aware analyzer pass therefore handles an accessor body as a method body, and a property read or write can later compile to an ordinary method call (ADR-0041 Phase 1).

**As shipped (syntax):** declarations parse from ST and `.TcPOU`, render through plc2plc, and their accessor bodies are analyzed. Using a property (`fb.P`, `fb.P := x`, or a bare `P` inside the function block) reports P9999. Member qualifiers on a property (`PROPERTY PUBLIC`) parse and are checked like those of a method (#1884); an `ABSTRACT` property's requirements are not checked yet. Properties in an `INTERFACE` are parsed as prototypes, see §1.3.

#### 1.3 `INTERFACE` / `END_INTERFACE`

Abstract interface declarations:

```
INTERFACE I_Drivable
    METHOD Start : BOOL
    END_METHOD
    METHOD Stop : BOOL
    END_METHOD
END_INTERFACE
```

In TwinCAT XML, interfaces are a separate object type (`<Itf>` element instead of `<POU>`), stored in its own file with the `.TcIO` extension.

**Design:** Add `Interface` and `EndInterface` as keyword tokens. The parser recognizes `INTERFACE name ... END_INTERFACE` as a top-level declaration. In the AST, interfaces are a new `LibraryElementKind::Interface`.

**As shipped — members are parsed, not analyzed.** The interface body holds method and property **prototypes**, in any order: `METHOD name [: type]` with only `VAR_INPUT`/`VAR_OUTPUT`/`VAR_IN_OUT` blocks and no body, and `PROPERTY name : type` with an empty `GET END_GET` and/or `SET END_SET`. A body, a local `VAR` block or an accessor body inside an interface is a syntax error, as in the Ed. 3 grammar. In `.TcIO` files, `twincat_parser.rs` rebuilds this text from the `<Method>`/`<Property>` elements; an `<Implementation>` with content under an interface member is reported as malformed (P0009).

**AST representation:** `InterfaceDeclaration` (in `dsl/src/oop.rs`) holds `methods: Vec<MethodPrototype>` and `properties: Vec<PropertyPrototype>`. These are distinct from `MethodDeclaration`/`PropertyDeclaration`, so no pass that walks method bodies sees them. A method prototype is a scope for its parameters, and the interface is a scope around its prototypes, so a prototype's parameters are recorded under `I_X.Method` exactly as a method's are under `FB_X.Method`.

**Interface types.** In the type environment an interface is an `IntermediateType::Interface`, and a variable declared with an interface type gets an `InitialValueAssignmentKind::Interface` from the type resolver. A function block instance converts to an interface when the block or a base it `EXTENDS` lists the interface, or an interface that extends it, in `IMPLEMENTS`; an interface value converts to the interfaces it extends (`analyzer/src/supertypes.rs`). An assignment to an interface variable and an input argument for an interface parameter of a function block or method are checked against that relation (P4066). The literal `0` is accepted as well: it makes the variable refer to nothing, and TwinCAT 3.1.4024 accepts `itf := 0;` (checked in XAE). An initial value on an interface variable is P9999.

**Conformance.** A function block that `IMPLEMENTS` an interface must provide every method and property of it and of the interfaces it extends, directly or through its `EXTENDS` chain (`rule_interface_conformance`). A method matches when its return type and its `VAR_INPUT`/`VAR_OUTPUT`/`VAR_IN_OUT` variables (names, kinds, types, order) are the prototype's; a property when its type is the prototype's and it has every accessor the prototype declares. A missing member is P4067, a different one P4068. `ABSTRACT` function blocks follow the same rule: they must declare every member, at least as `METHOD ABSTRACT`.

The rule compares the signatures the type environment records for block methods and properties and for interface prototypes, with `TypeEnvironment::same_type`; a type that did not resolve is left to the rule that reports it. A block is checked against every interface it converts to (`supertypes.rs`), so a block that inherits an interface from its base is checked too, but only for the members it declares itself: an override that differs is P4068 at the member. Each problem is reported once, at the block that introduces it. A name in `IMPLEMENTS` that is not a declared interface (undeclared, or a function block or other type) is P4070.

Checked in XAE on TwinCAT 3.1.4024.66: a renamed, retyped, added, reordered or re-kinded parameter, or a different return or property type, is rejected ("Interface of overridden method ... doesn't match declaration"); an `ABSTRACT` function block that leaves out a method is rejected ("There is no implementation for method ..."); an extra local `VAR` block, an extra `SET` accessor and a member inherited through `EXTENDS` are accepted. TwinCAT gives these errors no code, so P4067/P4068 have no TwinCAT counterpart. TwinCAT only compiles objects something references, so an unreferenced implementer is not checked there at all.

Not yet supported: calling a method through an interface variable (P9999 in `rule_method_call_declared`), and code generation for a variable of an interface type (P9999 before any code is generated). Dispatch through an interface value is Phase 2 of [ADR-0041](../adrs/0041-staged-method-and-interface-dispatch.md) and is not decided yet.

The `twincat_parser.rs` module needs to handle `<Itf>` elements in addition to `<POU>`, `<GVL>`, and `<DUT>`.

#### 1.4 `EXTENDS` and `IMPLEMENTS`

Inheritance and interface implementation on function blocks:

```
FUNCTION_BLOCK FB_AdvancedMotor EXTENDS FB_Motor IMPLEMENTS I_Drivable, I_Loggable
```

**Design:** Add `Extends` and `Implements` as keyword tokens. The parser recognizes an optional `EXTENDS base_name` clause and an optional `IMPLEMENTS interface_list` clause after the function block name. These are stored as metadata on the function block AST node.

**The base.** The type environment resolves `EXTENDS base_name` once, when it records the block (`TypeEnvironment::record_block`), and keeps it only when it is a function block the library declares (`TypeEnvironment::base_of`). Everything that follows the chain after the environment is built follows that record: field and method lookup, `FunctionBlocks`, and the symbol environment, so `SUPER^` and the inherited scopes see only a declared base. `rule_extends_base_declared` reports a base the environment did not keep, at the base name: a name that is not declared, or that names another kind of type, is P4088 (XAE: `No definition found for base class 'FB_Missing'`); a standard function block such as `TON` is P9999, because nothing inherits a standard block's fields or methods.

**Overrides.** A block overrides a method by declaring one with the name of a method it inherits. `rule_override_signature` compares each override with the nearest method it overrides, by the signatures the type environment records (`TypeEnvironment::same_signature`, as interface conformance compares them): the return type, the `VAR_INPUT`/`VAR_OUTPUT`/`VAR_IN_OUT` variables (names, sections, types, order) and the `R_EDGE`/`F_EDGE` inputs; not locals. One that differs is P4089, at the overriding method; one that differs from a member of an interface the block implements is P4068 instead, reported by interface conformance. XAE on TwinCAT 3.1.4024 rejects an override whose return type differs (`Interface of overridden method 'DESCRIBE' of base 'FB_ROOT' doesn't match declaration`). The parameter comparison follows the same message probed for interface members and the Edition 3 definition of a signature; an override with a renamed parameter has not been probed in XAE.

A property overrides an inherited property of its name. The same rule compares its type with the nearest property it overrides (P4090; P4068 when it does not provide an interface property instead). Which accessors an override must keep is not checked: an override with a `GET` and no `SET` has not been probed in XAE.

#### 1.5 Member Qualifiers (Access Modifiers, `FINAL`, `ABSTRACT`, `OVERRIDE`)

A member qualifier is a word between `FUNCTION_BLOCK`/`METHOD`/`PROPERTY` and the name. TwinCAT writes them after the keyword, not before it, as a `.TcPOU` `<Declaration>` shows (`METHOD PRIVATE Reset`):

```
FUNCTION_BLOCK PUBLIC FINAL FB_Example

METHOD PUBLIC DoWork : BOOL
    ...
END_METHOD

METHOD PRIVATE InternalHelper : BOOL
    ...
END_METHOD

METHOD PROTECTED FINAL ForSubclasses : BOOL
    ...
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK ABSTRACT FB_Base

METHOD PUBLIC ABSTRACT MustOverride : BOOL
END_METHOD
END_FUNCTION_BLOCK
```

Access modifiers (`PUBLIC`, `PRIVATE`, `PROTECTED`, `INTERNAL`) apply to function blocks, methods and properties, not to variables or VAR sections. This is confirmed by the [Beckhoff documentation](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/3537661579.html) and [community references](https://stefanhenneken.net/2017/04/23/iec-61131-3-methods-properties-and-inheritance/). The default access modifier is `PUBLIC` when none is specified.

**What TwinCAT accepts.** Checked in TwinCAT XAE 3.1.4024.66 on 2026-09-28 (#1424), one isolated PLC project per case. Only pass/fail was available (the headless shell leaves the Error List empty), so no error text was captured, and where a case has more than one possible cause the cause is inferred. TwinCAT 4026 was not checked.

| Case | TwinCAT 4024 |
|------|--------------|
| `FUNCTION_BLOCK PUBLIC` / `INTERNAL` / `FINAL` / `PUBLIC FINAL` | builds |
| `FUNCTION_BLOCK PRIVATE` / `PROTECTED` / `OVERRIDE` | error |
| `FUNCTION_BLOCK ABSTRACT FINAL` (either order) | error |
| `FUNCTION_BLOCK FINAL PUBLIC` | error (order matters) |
| `METHOD INTERNAL`, `METHOD PUBLIC FINAL`, `METHOD PUBLIC ABSTRACT` (in `ABSTRACT` FB) | builds |
| `METHOD FINAL PUBLIC`, `METHOD ABSTRACT PUBLIC` | error (order matters) |
| `METHOD FINAL ABSTRACT`, `METHOD PUBLIC PRIVATE`, `METHOD PUBLIC PUBLIC` | error |
| `METHOD ABSTRACT` in a function block that is not `ABSTRACT` | error |
| `METHOD ABSTRACT` with a body | error |
| `METHOD OVERRIDE M` redeclaring a base method | error (cause unknown, see §3.5) |
| `PROPERTY PUBLIC`, `PROPERTY PRIVATE FINAL`, `PROPERTY ABSTRACT` | builds |
| `VAR PUBLIC` / `PROTECTED` / `PRIVATE`, `VAR_INPUT PUBLIC`, with or without `CONSTANT` | error |
| `Final`, `Private`, `Internal`, `Public`, `Protected` as variable names | error |
| `Override` as a variable name | builds |
| Extending a `FINAL` FB, redeclaring a `FINAL` method | error |

So the access specifier comes first, `FINAL` and `ABSTRACT` exclude each other, and an `ABSTRACT` method has no body and belongs to an `ABSTRACT` function block. The CODESYS and Edition 3 rules were not checked. TwinCAT's PLC compiler is CODESYS-based, so CODESYS very likely behaves the same.

**Design:**

- **Contextual words, not tokens.** `PUBLIC`, `PRIVATE`, `PROTECTED`, `INTERNAL`, `FINAL` and `OVERRIDE` are matched by text (`contextual_keyword`), only in the qualifier slot, and are identifiers everywhere else. `OVERRIDE` is a legal name in TwinCAT, so it has to be contextual anyway, and `allow_fb_inheritance` is also enabled by dialects whose reserved words were not checked. Accepting `VAR Final : BOOL;` is a superset of TwinCAT, as ADR-0040 asks. `ABSTRACT` stays a demoted keyword token, and the qualifier slot accepts it next to the contextual words.
- **A word is a qualifier only when the name still follows it.** The rule is `member_qualifier() &(_ (member_qualifier() / identifier() !(_ statement_continuation())))`, where `statement_continuation` is the token after a statement's first identifier (`:=`, `(`, `.`, `[`, `^`, `REF=`, `S=`, `R=`). So `METHOD Override : BOOL` is a method named `Override`, and in `METHOD Override x := 1;` the name is `Override` and `x := 1;` is the body. The second case matters for `.TcPOU` files, where the body comes straight after a header with no VAR blocks.
- **Any order in the grammar, checked afterwards.** The grammar keeps qualifiers in source order (`MemberQualifiers` in `dsl/src/member_qualifier.rs`, on `MethodDeclaration::qualifiers` and `FunctionBlockOop::qualifiers`). `rule_member_qualifier_invalid` (P4063) reports a repeated qualifier, a second access specifier, an access specifier after `FINAL`/`ABSTRACT`/`OVERRIDE`, `ABSTRACT` with `FINAL`, `PRIVATE`/`PROTECTED`/`OVERRIDE` on a function block, and an `ABSTRACT` method with a body or in a function block that is not `ABSTRACT`. A message that names the broken rule is more useful than a syntax error at the second qualifier.
- **Flag gating.** Methods need no gate: without `allow_fb_inheritance`, `METHOD` is not a keyword. The parser cannot see `CompilerOptions`, so function block qualifiers parse unconditionally and `rule_member_qualifier_allowed` reports P4062 without the flag (ADR-0040 rule 3).
- **Empty method body.** An `ABSTRACT` method has no body, so a method body may be empty, unlike a function body.
- **Metadata only.** Access is not enforced (ADR-0041 lists it as a non-goal), and neither is `FINAL`: a `PRIVATE` method can be called from outside, and a `FINAL` function block can be extended. Qualifiers do not report P9999. An `ABSTRACT` method can only be valid inside an `ABSTRACT` function block, which already reports it.
- **No `VAR` access specifiers.** TwinCAT 4024 rejects them, so they are not parsed.
- **Properties** take the same qualifiers (`PROPERTY PUBLIC`). Parsed and checked for order and combination; the `ABSTRACT` rules for a property are not checked (not probed in XAE); see §1.2.

#### 1.6 `THIS^` and `SUPER^`

Special expressions for self-reference and parent-reference:

```
THIS^.myMethod();
SUPER^.Start();
```

**Design:** Add `This` and `Super` as keyword tokens. Both are promoted from identifiers by the token transform, ensuring consistent treatment. The parser recognizes `THIS^` and `SUPER^` as primary expressions (like variable references) that can be followed by member access (`.`). The `^` is the existing dereference operator in IEC 61131-3. In the AST, these map to new expression variants.

**As shipped (analysis):** `THIS^` has the type of the enclosing function block (in its body, methods and property accessors) and `SUPER^` that of its `EXTENDS` base (`SymbolEnvironment::self_type`). `THIS^.x` is the block's own or inherited field even where a method parameter or local named `x` hides it; `SUPER^.x` looks only at inherited fields. `THIS^.M()` resolves along the block's `EXTENDS` chain and `SUPER^.M()` along the base's. `THIS^` outside a function block and `SUPER^` without a base are P4074. A value of the wrong type assigned to a member, and a bit or partial access or array subscript through one, are checked like any other variable. A method call through either is compiled (REQ-LOW-lowering-221, REQ-LOW-codegen-222); a `THIS^` call of a method that a block extending the calling one overrides is P9999, since it needs dynamic dispatch (REQ-CB-analyzer-068). Not yet supported (P9999): code generation for a member reached through either, and `THIS^`/`SUPER^` used as a value on its own. `THIS` without the caret is a pointer to the instance, specified in [adr-and-pointer-to.md](adr-and-pointer-to.md#this-as-a-value). `SUPER^();`, a statement that calls the base block's body, parses as `StmtKind::BaseBodyCall`. It holds its `SUPER^`, so it is checked as any other `SUPER^` is (P4074 without a base), and code generation reports it as P9999. Only the empty argument list is parsed: the TwinCAT corpus that motivated it (#2579) calls it with no arguments, and no target was checked for arguments. `THIS^()` is a syntax error. As with any instance, a member that doesn't exist is not reported yet.

### Priority 2: Type System Extensions

#### 2.1 `POINTER TO` / `REFERENCE TO`

Typed pointer and reference types:

```
VAR
    pMotor : POINTER TO FB_Motor;
    refValue : REFERENCE TO INT;
END_VAR

pMotor^.Start();
refValue REF= someInt;
```

**Design:** Add `Pointer` and `Reference` as keyword tokens (note: `To` already exists). The parser recognizes `POINTER TO type` and `REFERENCE TO type` as type specifiers in variable declarations. The `REF=` operator is handled in assignment context at the parser level (see section 3.6).

**AST representation:** New type wrapper variants: `TypeSpec::PointerTo(Box<TypeSpec>)` and `TypeSpec::ReferenceTo(Box<TypeSpec>)`.

#### 2.2 `UNION`

Union type declarations:

```
TYPE U_Data :
UNION
    intVal : INT;
    realVal : REAL;
    boolArray : ARRAY[0..31] OF BOOL;
END_UNION;
END_TYPE
```

**Design:** See [UNION Type Declarations](union-types.md). `UNION` and `END_UNION` are keyword tokens behind `--allow-union`. The parser recognizes `UNION ... END_UNION` as a type body within a `TYPE` declaration, parallel to `STRUCT ... END_STRUCT`. In the AST, a union is a structure declaration whose members overlap, not a new type declaration variant.

#### 2.3 Additional Time Types

`LTIME`, `LDATE`, `LTOD`/`LTIME_OF_DAY`, `LDT`/`LDATE_AND_TIME`:

```
VAR
    tHighRes : LTIME := LTIME#500ns;
    dtLong : LDT;
END_VAR
```

**Design:** Add these as keyword tokens. They are handled identically to the existing `TIME`, `DATE`, `TOD`, `DT` types — the parser recognizes them as elementary type names. Their semantics (64-bit resolution) are a future semantic analysis concern.

#### 2.3.1 Time of Day Without Seconds

A time-of-day or date-and-time literal may leave out the seconds: `TOD#12:30`, `DT#2000-01-01-00:00` (likewise `TIME_OF_DAY#`, `LTOD#`, `DATE_AND_TIME#` and `LDT#`). IEC 61131-3 requires them (`day_hour ':' day_minute ':' day_second`). TwinCAT accepts the form: TcUnit's Verifier project uses both `DT#2000-01-01-00:00` and `TOD#11:11`. CODESYS, on which TwinCAT 3 is built, is enabled with it too.

**Design:** The grammar's `daytime` reads the seconds as optional, and a literal without them has zero seconds; nothing in the AST records that they were left out, so the literal renders back with `:00` seconds, a spelling every dialect parses. Under ADR-0040 the grammar accepts the form in every configuration, and the token rule `rule_token_no_time_of_day_without_seconds` reports it as P0014 unless `--allow-time-of-day-without-seconds` is set (by the `codesys` and `twincat` dialects). The rule counts the `:` of the literal that a number directly follows, as the grammar does, so the `:` that ends a CASE label is not mistaken for one; seconds written after a gap (`TOD#12:30 :00`) are left to the parser to report as a syntax error.

#### 2.4 Subrange as an Array Element Type

```
VAR_GLOBAL
    CurrentTest : ARRAY[1..GVL_Param_TcUnit.MaxNumberOfTestSuites]
        OF UINT(1..GVL_Param_TcUnit.MaxNumberOfTestsForEachTestSuite);
END_VAR
```

TwinCAT and CODESYS accept a subrange written in place as the element type of
an array; TcUnit 1.3.1 declares one in `GVL_TcUnit`. IEC 61131-3 does not:
Ed. 2 gives the element type as a `non_generic_type_name` and Ed. 3 as a
`data_type_access`, both of which only name a type. The parser accepts the form
in every dialect, as `ArrayElementType::Subrange`, and
`rule_array_subrange_element_allowed` enforces `--allow-array-subrange-element`
(P4116; ADR-0040), on for the `codesys` and `twincat` dialects. A reference
element (`ARRAY[..] OF REF_TO T`) takes no subrange.

The element type is the anonymous subrange type a variable declared with the
same subrange in place gets, built by the same `intermediates::subrange` rule,
so a bound may be anything a variable's subrange bound may be. An element
without an initial value starts at the lower bound, and a constant outside the
range, whether initializing an element or assigned to one, is P2026, as for an
array of a named subrange type.

### Priority 3: Variable Sections and Misc

#### 3.1 `VAR_INST`

Instance variables in methods (persist across calls, per FB instance):

```
METHOD DoWork : BOOL
VAR_INST
    callCount : INT;
END_VAR
    callCount := callCount + 1;
END_METHOD
```

**Design:** Add `VarInst` as a keyword token. The parser accepts `VAR_INST ... END_VAR` as a variable section within methods. In the AST, instance variables are represented with a new qualifier.

#### 3.2 `VAR_STAT` (also in Siemens)

Static variables in functions:

```
FUNCTION FC_Counter : INT
VAR_STAT
    count : INT;
END_VAR
    count := count + 1;
    FC_Counter := count;
END_FUNCTION
```

**Design:** Same as described in the [Siemens SCL design](siemens-scl-dialect.md#21-var_stat-static-variables). Add `VarStat` as a keyword token.

#### 3.3 Pragma Attributes

TwinCAT uses `{attribute 'name'}` syntax:

```
{attribute 'qualified_only'}
{attribute 'strict'}
{attribute 'pack_mode' := '1'}
```

And conditional compilation:

```
{IF defined (variable)}
    // conditional code
{END_IF}
```

And region markers:

```
{region 'My Section'}
{endregion}
```

**Design:** Same approach as the [Siemens SCL pragma design](siemens-scl-dialect.md#12-curly-brace-pragmas). A token transform collapses `LeftBrace ... RightBrace` sequences into `Pragma` tokens that are skipped during parsing. The content inside pragmas is opaque to the grammar. What an attribute says about a declaration is read from the declaration's tokens (`compiler/parser/src/attribute.rs`): `{attribute 'qualified_only'}` above the first `VAR_GLOBAL` of a GVL is recorded on its `GlobalVariableList`.

For TwinCAT, pragmas are always present (they appear in virtually every `.TcPOU` file), so the pragma collapsing transform should be automatically enabled for the TwinCAT dialect.

#### 3.4 Short-Circuit Boolean Operators

TwinCAT adds `AND_THEN` and `OR_ELSE` for short-circuit evaluation, critical for safe pointer checks:

```
IF (ptr <> 0 AND_THEN ptr^ = 99) THEN
    // safe: ptr^ is only evaluated if ptr <> 0
END_IF;
```

**Design:** Add `AndThen` and `OrElse` as keyword tokens, demoted to identifiers unless `--allow-short-circuit-operators` is set. These are binary operators with the same precedence as `AND` and `OR` respectively. In the AST they are `CompareOp::AndThen` and `CompareOp::OrElse` — deliberately *not* normalized to `And`/`Or`, since the evaluation-order difference is real and externally visible. Type resolution treats them like `AND`/`OR`: they have the type both operands widen to, an operand of another width is converted to it, and the operand rule holds them to the `ANY_BIT` row of `AND` and `OR`, so an integer operand is P4049 ([REQ-IC-analyzer-119](implicit-conversions.md)).

**Code generation:** Each lowers to a conditional branch around the right operand, so the right operand is not evaluated when the left one already decides the answer:

```text
    <left>                  ; push left
    JMP_IF_NOT alt          ; pops left
    <then-arm>              ; AND_THEN: <right>     OR_ELSE: LOAD_TRUE
    JMP end
alt:
    <else-arm>              ; AND_THEN: LOAD_FALSE  OR_ELSE: <right>
end:
```

Exactly one arm runs, so exactly one value reaches the merge. The emitter tracks operand-stack depth in emission order and would otherwise charge for both arms, so it resets to the pre-arm depth between them; what ships is verified against the real control-flow graph by the stack-balance pass.

Short-circuiting applies only when both operands are `BOOL`. `AND`/`OR` are also the bit-string operators, and skipping the right operand has no meaning for a bit-string result — short-circuiting `2#1010 AND_THEN 2#0110` would yield `2#0110` where the bitwise answer is `2#0010` — so non-`BOOL` operands compile to the same eager bitwise op `AND`/`OR` produce.

#### 3.5 `OVERRIDE` and `CONTINUE` Keywords

`OVERRIDE` marks a method as overriding a base class method. It is IEC 61131-3 Edition 3 syntax:

```
METHOD PUBLIC OVERRIDE Start : BOOL
    // ...
END_METHOD
```

It is probably **not** TwinCAT 4024 syntax: `Override` is a legal variable name there, unlike the other qualifier words, and redeclaring a base method with `OVERRIDE` fails to build (§1.5; the cause of that failure was not captured). In TwinCAT a derived function block overrides a method by declaring one with the same name. IronPLC still accepts `OVERRIDE` on a method, as Edition 3 syntax, and rejects it on a function block (P4063).

`CONTINUE` skips to the next loop iteration (common extension):

```
FOR i := 0 TO 100 DO
    IF arr[i] = 0 THEN
        CONTINUE;
    END_IF;
    // process arr[i]
END_FOR;
```

**Design:** `OVERRIDE` is a contextual qualifier word, not a token (§1.5). `CONTINUE` is a keyword token and a statement, parallel to `EXIT`.

#### 3.6 Extended Assignment Operators

TwinCAT adds `S=` (latching set), `R=` (latching reset), and `REF=` (reference assignment). See the [Beckhoff S= documentation](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2528254091.html), [R= documentation](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2528259467.html), and [REF= documentation](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/4978163979.html).

```
bMotorRunning S= bStartButton;   // once TRUE, stays TRUE until R=
bMotorRunning R= bStopButton;    // once TRUE, resets to FALSE
refA REF= stA;                   // assign reference (address of stA to refA)
```

Both operands of `S=` and `R=` must be `BOOL`. These operators can be chained on a single line, where all assignments refer to the operand at the end:

```
bSetVariable S= bResetVariable R= F_Sample(bIn := bVar);
```

**Design:** These operators **cannot be handled at the token transform level**. The tokens `S`, `R`, and `REF` are all valid variable names, so collapsing `Identifier("S") + Equal` into a single token at the transform stage would incorrectly transform expressions like `IF S = 5 THEN` (where `S` is a variable being compared with `=`).

Instead, these are handled at the **parser level in assignment/statement context**. After parsing the LHS expression of a statement, the parser checks for the assignment operator:
- `:=` → standard assignment
- `Identifier("S")` + `Equal` → set-assignment (`S=`)
- `Identifier("R")` + `Equal` → reset-assignment (`R=`)
- `Identifier("REF")` + `Equal` → reference-assignment (`REF=`)

This is unambiguous because in IEC 61131-3, `:=` is the assignment operator and `=` is only used for comparison. In statement position after an LHS expression, `Identifier + Equal` cannot be a comparison — comparisons appear inside expressions, not as statements.

**AST representation:** New assignment statement variants: `SetAssign`, `ResetAssign`, `RefAssign`. See AST Extensions section.

#### 3.7 Address and Size Operators

```
pAddr := ADR(myVariable);      // get pointer to variable
nSize := SIZEOF(myStruct);     // get size in bytes
nSize := SIZEOF(BOOL);         // the size of a type
```

**Design:** `ADR`, `SIZEOF`, `BITADR`, and `INDEXOF` are function-like operators. Since they look syntactically identical to function calls (identifier followed by parenthesized arguments), the parser already handles them as function call expressions. They only need special handling during semantic analysis, not parsing. The exception is `SIZEOF` of an elementary type's name, whose keyword otherwise starts a typed literal; see [adr-and-pointer-to.md](adr-and-pointer-to.md).

#### 3.8 Diagnostic Pseudo-Variables

```
sName := __POUNAME;      // returns name of current POU as STRING
sPos  := __POSITION;     // returns source position as STRING
```

**Design:** These are identifiers that start with `__`. The lexer already accepts `__POUNAME` and `__POSITION` as valid identifiers (they match the `[A-Za-z_][A-Za-z0-9_]*` pattern). No lexer changes needed. Semantic analysis would recognize them as built-in pseudo-variables.

#### 3.9 `__NEW`, `__DELETE`, `__TRY`/`__CATCH`/`__FINALLY`

Advanced runtime features:

```
pMotor := __NEW(FB_Motor);
__DELETE(pMotor);

__TRY
    riskyOperation();
__CATCH(exceptionCode)
    handleError();
__FINALLY
    cleanup();
__ENDTRY
```

**Design:** These are low priority. `__NEW` and `__DELETE` look like function calls to the parser (identifier + parenthesized args) so need no grammar changes. `__TRY`/`__CATCH`/`__FINALLY`/`__ENDTRY` require new keyword tokens and a new statement block structure.

#### 3.10 Enum with Underlying Type

```
TYPE E_Color :
(
    Red := 0,
    Green := 1,
    Blue := 2
) UINT;
END_TYPE
```

**Design:** After the closing `)` of an enum value list, the parser optionally accepts a type name specifying the underlying type. This is stored as metadata on the enum declaration AST node.

#### 3.11 Unary Plus

```
nT := ( +    0.0000003337 * t );
```

**Design:** IEC 61131-3 Ed. 2 has two unary operators, `-` and `NOT` (B.3.1); a `+` belongs to a literal only when it is written directly against the digits. TwinCAT and CODESYS accept a unary plus wherever a unary minus may be written. The parser recognizes it in every dialect as `UnaryOp::Pos`, and `rule_unary_plus_allowed` enforces `--allow-unary-plus` (P4110; ADR-0040), on for the `codesys` and `twincat` dialects. Whether RuSTy and IEC 61131-3 Ed. 3 accept it has not been checked, so those dialects leave it off. See [Unary plus](expression-type-resolution.md#unary-plus) for its typing.

## Keyword Promotion Is Gated by Dialect and Flags

Whether a non-standard keyword is recognized is decided entirely by the active
dialect and its `--allow-*` [flags](../steering/glossary.md#flag) — not by any
per-construct "origin" tag. The words that carry OOP syntax (`EXTENDS`,
`IMPLEMENTS`, `INTERFACE`, `END_INTERFACE`, `ABSTRACT`) are ordinary IEC
61131-3 identifiers when the corresponding flag is off, so a token transform
*demotes* them back to `Identifier` unless the flag is enabled. See
`compiler/parser/src/xform_demote_oop_keywords.rs`:

```rust
pub fn apply(tokens: &mut [Token], options: &CompilerOptions) {
    if options.allow_fb_inheritance {
        return;
    }
    // Demote EXTENDS / IMPLEMENTS / INTERFACE / END_INTERFACE / ABSTRACT
    // tokens back to Identifier.
}
```

`PROPERTY` and `THIS` are keywords under `allow_fb_inheritance` as the rest
are, but each needs a flag of its own too, because a target can have methods,
inheritance and interfaces and refuse both (the Open Industry Project's engine
documents that it does). `rule_property_allowed` enforces `--allow-property`
(P4142) in the analyzer (ADR-0040). `rule_token_no_this_pointer` enforces
`--allow-this-pointer` (P4143) in the parser, for `THIS^` and for `THIS` as a
value; `SUPER^` needs only `--allow-fb-inheritance`. The second checks tokens
because the analyzer writes a bare call of a block's own method as a call on
`THIS^`, which the source does not spell. The grammar and the keyword demotion
do not change. Every dialect that enables
`--allow-fb-inheritance` enables both.

The flag-to-dialect mapping is declared once in the `define_compiler_options!`
table in `compiler/parser/src/options.rs` (for example `--allow-fb-inheritance`
is enabled for the `Rusty` and `Codesys` dialects). This dialect table is the
single place that records which dialects accept a given extension — there is no
separate per-extension enumeration of vendors.

#### 3.11 Positional Inputs Before Named Ones

```
dr := co_refract_forward(old_alt, P := P, T := T, clamped => c);
```

TwinCAT builds a call whose positional inputs come before its named ones,
though its manual says a call may not mix the two. The call parses as any call
does; `--allow-positional-prefix-call` decides whether it binds. TwinCAT also
builds a call that names its first inputs, in order, and passes the rest by
position, as TcUnit does in `FIND(STR1 := s, '.')`;
`--allow-positional-after-named-call` decides whether that binds. [Call
Binding](call-binding.md#normal-form) records how each binds and the evidence
for what TwinCAT and CODESYS accept.

#### 3.12 Function Without a Return Type

```
FUNCTION WRITE_PROTECTED_INT
VAR_INPUT
    Ptr : POINTER TO INT;
    Value : INT;
END_VAR
```

TwinCAT and CODESYS accept a `FUNCTION` declared without `: type`; TcUnit 1.3.1
declares 26 of its functions this way, `TEST` and `RUN` among them. IEC 61131-3
Ed. 2 requires the return type. The parser accepts the declaration in every
dialect, with `FunctionDeclaration::return_type` `None`, the model a method
without a return type already has, and `rule_function_return_type_allowed`
enforces `--allow-function-without-return-type` (P4114; ADR-0040), on for the
`codesys` and `twincat` dialects.

Such a function has no result: no variable of its name is declared in its body,
and a call of it leaves no value. TcUnit calls each of these functions only as a
statement (`--allow-function-call-statement`), and never assigns to the
function's name, so IronPLC rejects both other uses: calling one in an
expression is P4115 (`rule_function_call_without_result`), and assigning to its
name is an assignment to an undeclared variable (P4007). A `VOID` spelling of the
return type is not accepted; TcUnit does not use one.

#### 3.13 Calling an Element of an Array of Function Block Instances

```
TestDuplicateNameTrigger[IteratorCounter](CLK := TRUE);
```

TwinCAT calls an element of an array of function block instances, and the
call runs that element (confirmed in XAE 4024.66, issue 2702); TcUnit 1.3.1
does so in `FB_TestSuite`. IEC 61131-3 does not: Ed. 2 calls an instance by
`fb_name`, an identifier, and Ed. 3 by `FB_Instance_Name`, a name a namespace
may qualify and `^` may dereference. The parser accepts the call in every
dialect when its instance is a variable reference that ends in a subscript
(`arr[i]`, `grid[i, j]`, `gvl.arr[i]`), as an `FbCall` whose `InstancePath`
follows those steps, and `rule_array_element_fb_call_allowed` enforces
`--allow-array-element-fb-call` (P4123; ADR-0040), on for the `twincat`
dialect only. CODESYS was not checked. The element is checked as a named
instance is, and its subscripts as any variable reference's. Lowering
selects the element once, before the inputs (REQ-LOW-lowering-230). The
bytecode backend lays out an array of instances that a program declares,
that is a global (REQ-LOW-codegen-231), or that a function block's field
holds (REQ-LOW-codegen-232); one that a function or a method declares, or
that a function block declares in `VAR_TEMP`, is P9999 (issue 2211).

#### 3.14 A Variable Reached Through a GVL's Name

```
GVL_TcUnit.AdsMessageQueue.WriteLog(MsgCtrlMask := ADSLOG_MSGTYPE_HINT, ...);
nCount := GVL_A.Counter + 1;
```

TwinCAT reaches a variable that a global variable list (`.TcGVL`) declares
through the list's name, and requires it for a list with
`{attribute 'qualified_only'}`; TcUnit 1.3.1 does so throughout. The parser
reads `GVL.x` as a field of a variable, and the analyzer decides when the
name before the period is a list ([Variable Binding](variable-binding.md),
section 6). No `--allow` flag gates the reference: the list itself is the
extension, which `--allow-top-level-var-global` enables. Each of a list's
variables is a global of the lowered program (REQ-EM-lowering-055,
REQ-LOW-lowering-231).

#### 3.15 An Array Element as a FOR Control Variable

```
FOR Offset[1] := 0 TO SizeOfExpecteds[1] - 1 DO
```

TcUnit 1.3.1 counts with an element of a local array in the
`AssertArray2dEquals_*` and `AssertArray3dEquals_*` methods of
`FB_TestSuite`, always with integer literal subscripts (issue 3022). IEC
61131-3 does not: Ed. 2 has `control_variable ::= identifier`, and Ed. 3's
control variable is an identifier too. Neither the TwinCAT nor the CODESYS
documentation says what the counter may be, so the basis is what TwinCAT is
observed to accept: TcUnit builds with it. The parser accepts an identifier
followed by one subscript list in every dialect, and
`rule_for_control_allowed` enforces `--allow-array-element-for-control`
(P4134; ADR-0040), on for the `twincat` dialect only. CODESYS was not
checked. A structure member or a dereference as the control variable is
still a syntax error.

With the flag, a subscript that is not an integer literal (after constant
folding) is P4135. No toolchain documents whether such a subscript is
evaluated once or on every iteration, and the two count different elements
when the body changes it, so IronPLC accepts neither until one is observed.
The element is otherwise checked as a variable is: its element type is held
to an integer (P4091), and the loop writes the array. Lowering counts with
the element in place (REQ-LOW-lowering-237).

#### 3.16 A `CASE` Label Written With Its Type

```
CASE nState OF
    INT#5..INT#7: bRun := TRUE;
END_CASE
```

Beckhoff and CODESYS both document that "you can use typed constants wherever
you can use normal constants", and that a `CASE` label is a constant, a
literal or a constant expression. IEC 61131-3 Ed. 2 has a `signed_integer`,
which has no type. RuSTy parses an expression as a label. The parser accepts
the type in every dialect, and `rule_typed_case_label_allowed` enforces
`--allow-typed-case-labels` (P4136), on for `rusty`, `codesys` and `twincat`.

A typed label is the value it states: it must be a value of its own type and
one the selector's type can hold (P2026), but the two types need not be the
same.

#### 3.17 A Subrange's Default Written With Its Type

```
nLevel : INT(1..5) := INT#3;
```

Beckhoff and CODESYS both document that "you can use typed constants wherever
you can use normal constants". IEC 61131-3 Ed. 2 has a `signed_integer`,
which has no type, as a subrange's default. RuSTy parses an expression there.
The parser accepts the type in every dialect, and
`rule_typed_subrange_default_allowed` enforces
`--allow-typed-subrange-default` (P4137), on for `rusty`, `codesys` and
`twincat`.

#### 3.18 An Incomplete Address on a Structure's Element

```
TYPE ST_Io : STRUCT
    bStart AT %I* : BOOL;
END_STRUCT END_TYPE
```

Beckhoff's *AT-Declaration* page describes `AT` on "structure or function
block components". CODESYS's *Structure* page says "the AT declaration is not
permitted here". RuSTy parses an address on a structure's element, complete
or not, and collects it in its hardware map.
`rule_structure_member_address_allowed` enforces
`--allow-structure-member-address` (P4138), on for `rusty` and `twincat`. A
complete address on an element is still a syntax error: it would put every
variable of the type at one address, which IronPLC does not implement. No
toolchain is known to take an address on a union's element, so that is a
syntax error too.

## Parser Integration

### Dialect Gating: Token Transforms as the Gate

The dialect gate lives in the **token transform layer**, not in the parser. The parser grammar rules for TwinCAT constructs (e.g., `METHOD ... END_METHOD`, `EXTENDS`, `INTERFACE`) are always present in the PEG grammar. They simply never fire in standard mode because the tokens that trigger them (`Method`, `Extends`, `Interface`, etc.) are only produced by the TwinCAT keyword promotion transform.

This means the parser itself needs no dialect awareness or `CompilerOptions` access for most features. A grammar rule like `tok(TokenType::Method) _ name() _ ...` will never match when parsing standard IEC 61131-3 because `METHOD` remains an `Identifier` token — it is never promoted to `Method`.

The only exception would be grammar rules that must distinguish between standard and TwinCAT behavior for the *same* token. No such cases have been identified in the current design — all TwinCAT grammar extensions use tokens that only exist after promotion.

### Token Transform Pipeline

TwinCAT dialect tokens are handled by the shared transform pipeline described in [dialect-token-transforms.md](dialect-token-transforms.md). The TwinCAT dialect applies:

1. **Keyword promotion** — all OOP keywords, type keywords, and variable section keywords (see table below)
2. **Pragma collapsing** — `{ ... }` → single `Pragma` token (shared with Siemens SCL)

No token rewriting or filtering is needed for TwinCAT — double-quoted strings remain `DoubleByteString` (WSTRING literals), and there is no `#` variable prefix.

Multi-token constructs (`POINTER TO`, `REFERENCE TO`) are composed by the parser, not by token promotion. The parser sees `Pointer` + `To` (where `To` is already a standard keyword) and recognizes the type constructor. Extended assignment operators (`S=`, `R=`, `REF=`) are also handled at the parser level in assignment context (see section 3.6).

### TwinCAT XML Parser Changes

The `twincat_parser.rs` module currently handles `POU`, `GVL`, and `DUT` XML elements. It needs to be extended:

1. **Method elements** — iterate over `<Method>` children of a POU and parse each as a **standalone declaration**
2. **Property elements** — iterate over `<Property>` children together with `<Method>` children, in document order, and rebuild each as `PROPERTY ... GET ... END_GET SET ... END_SET END_PROPERTY` (see §1.2)
3. **Interface elements** — handle `<Itf>` as a new top-level object type alongside POU/GVL/DUT

Each sub-element is parsed independently following the existing CDATA extraction pattern: extract Declaration CDATA, extract Implementation/ST CDATA (if present), concatenate with closing keyword, parse, adjust positions. The parsed results are then attached to the parent FB's AST node.

In real TwinCAT projects, methods and properties are **always separate XML elements** — they never appear inline in the function block's ST body. The FB's Declaration CDATA has the header + VARs, its Implementation CDATA has the body, and methods are sibling `<Method>` elements. The `twincat_parser.rs` module orchestrates parsing each piece and assembling the final AST.

### ST Parser Changes

The ST parser (`compiler/parser/`) needs:

1. **New `TokenType` variants** — approximately 30 new variants (see full list below), but these are only added to the enum, **not** to the logos lexer grammar
2. **Grammar extensions** — method/property declarations, interface declarations, `EXTENDS`/`IMPLEMENTS` clauses, pointer/reference types, union types, access modifiers on methods/properties, extended assignment operators
3. **No dialect-aware parsing needed** — grammar rules are self-gating through token promotion (see "Dialect Gating" above)

### New TokenType Variants

These are added to the `TokenType` enum **without** `#[token(...)]` attributes — they have no logos lexer rules. They are populated exclusively by the dialect keyword promotion transform.

| Token | Promoted from `Identifier` text | Priority |
|-------|-------------------------------|----------|
| `Method` | `METHOD` | 1 |
| `EndMethod` | `END_METHOD` | 1 |
| `Property` | `PROPERTY` | 1 |
| `EndProperty` | `END_PROPERTY` | 1 |
| `EndGet` | `END_GET` | 1 |
| `EndSet` | `END_SET` | 1 |
| `Interface` | `INTERFACE` | 1 |
| `EndInterface` | `END_INTERFACE` | 1 |
| `Extends` | `EXTENDS` | 1 |
| `Implements` | `IMPLEMENTS` | 1 |
| `Abstract` | `ABSTRACT` | 1 |
| `This` | `THIS` | 1 |
| `Super` | `SUPER` | 1 |
| `Pointer` | `POINTER` | 2 |
| `Reference` | `REFERENCE` | 2 |
| `Union` | `UNION` | 2 |
| `EndUnion` | `END_UNION` | 2 |
| `Ltime` | `LTIME` | 2 |
| `Ldate` | `LDATE` | 2 |
| `LtimeOfDay` | `LTOD` / `LTIME_OF_DAY` | 2 |
| `LdateAndTime` | `LDT` / `LDATE_AND_TIME` | 2 |
| `VarInst` | `VAR_INST` | 3 |
| `VarStat` | `VAR_STAT` | 3 |
| `AndThen` | `AND_THEN` | 3 |
| `OrElse` | `OR_ELSE` | 3 |
| `Continue` | `CONTINUE` | 3 |

`PUBLIC`, `PRIVATE`, `PROTECTED`, `INTERNAL`, `FINAL` and `OVERRIDE` are not tokens: they are matched by text in the qualifier slot only (§1.5).

Multi-token constructs handled by parser context (not promotion):
- `POINTER TO` — parser sees `Pointer` + `To` (standard keyword)
- `REFERENCE TO` — parser sees `Reference` + `To`
- `REF=` — parser sees `Identifier("REF")` + `Equal` in assignment context (see section 3.6)
- `S=` / `R=` — parser sees `Identifier("S"|"R")` + `Equal` in assignment context (see section 3.6)

Note: Identifiers starting with `__` (`__NEW`, `__DELETE`, `__POUNAME`, `__POSITION`, `__QUERYINTERFACE`, `__ISVALIDREF`, `__VARINFO`) are already valid identifiers — they need no promotion, only semantic recognition.

## AST Extensions (DSL Crate)

These are the concrete changes needed in the `compiler/dsl/` crate to represent TwinCAT constructs. The DSL must represent parsed constructs, not just parse them — downstream analysis and future code generation depend on having a complete AST.

### New Declaration Types

These types are added to `compiler/dsl/src/common.rs`.

**Top-level: `LibraryElementKind` extension**

```rust
pub enum LibraryElementKind {
    // ... existing variants ...
    InterfaceDeclaration(InterfaceDeclaration),  // NEW
}
```

**`FunctionBlockDeclaration` extension**

```rust
pub struct FunctionBlockDeclaration {
    pub name: TypeName,
    pub variables: Vec<VarDecl>,
    pub edge_variables: Vec<EdgeVarDecl>,
    pub body: FunctionBlockBodyKind,
    pub span: SourceSpan,
    // NEW fields:
    pub extends: Option<TypeName>,          // EXTENDS base_name
    pub implements: Vec<TypeName>,          // IMPLEMENTS I_Foo, I_Bar
    pub methods: Vec<MethodDeclaration>,    // METHOD ... END_METHOD
    pub properties: Vec<PropertyDeclaration>, // PROPERTY ... END_PROPERTY
}
```

**New structs**

```rust
/// An interface declaration: INTERFACE name ... END_INTERFACE
pub struct InterfaceDeclaration {
    pub name: Id,
    pub extends: Option<TypeName>,         // interfaces can extend other interfaces
    pub methods: Vec<MethodSignature>,     // method signatures (no bodies)
    pub properties: Vec<PropertySignature>, // property signatures (no bodies)
    pub span: SourceSpan,
}

/// A method signature (interface context — no body).
pub struct MethodSignature {
    pub name: Id,
    pub return_type: Option<TypeName>,
    pub variables: Vec<VarDecl>,           // VAR_INPUT, VAR_OUTPUT params
    pub span: SourceSpan,
}

/// A property signature (interface context — no body).
pub struct PropertySignature {
    pub name: Id,
    pub prop_type: TypeName,
    pub span: SourceSpan,
}

/// A method declaration with optional body (function block context).
pub struct MethodDeclaration {
    pub name: Id,
    pub return_type: Option<TypeName>,
    pub qualifiers: MemberQualifiers,      // source order, see §1.5
    pub variables: Vec<VarDecl>,
    pub body: Vec<StmtKind>,
    pub span: SourceSpan,
}

/// A property declaration (function block context). Each accessor is a
/// method, see §1.2.
pub struct PropertyDeclaration {
    pub name: Id,
    pub property_type: FunctionReturnType,
    pub get: Option<MethodDeclaration>,
    pub set: Option<MethodDeclaration>,
    pub span: SourceSpan,
}

/// Qualifiers are `MemberQualifiers` in `dsl/src/member_qualifier.rs`:
/// `AccessSpecifier` (Public, Private, Protected, Internal), Abstract,
/// Final, Override.
```

### New Variable Section Type

```rust
pub enum VariableType {
    // ... existing variants ...
    Instance,   // VAR_INST (NEW) — instance vars in methods
    Static,     // VAR_STAT (NEW) — static vars in functions
}
```

### New Type Variants

```rust
// In the type specification representation:
TypeSpec:
    + PointerTo(Box<TypeSpec>)     // POINTER TO type
    + ReferenceTo(Box<TypeSpec>)   // REFERENCE TO type

// In structure declarations (UNION ... END_UNION, see union-types.md):
pub struct StructureDeclaration {
    // ... existing fields ...
    pub layout: MemberLayout,  // NEW: Sequential (STRUCT) or Overlapping (UNION)
}

// Enum extension for underlying type:
pub struct EnumerationDeclaration {
    // ... existing fields ...
    pub underlying_type: Option<TypeName>,  // NEW: the optional UINT/INT after )
}
```

### New Expression Variants

```rust
// In compiler/dsl/src/textual.rs:
pub enum ExprKind {
    // ... existing variants ...
    ThisRef(SourceSpan),           // THIS — self-reference
    SuperRef(SourceSpan),          // SUPER — parent-reference
    Dereference(Box<ExprKind>),    // expr^ — pointer dereference
}
```

Note: `THIS^` and `SUPER^` are parsed as `ThisRef`/`SuperRef` + dereference. The `^` applies the existing dereference operator to the self/parent reference. Member access (`THIS^.method()`) uses the existing member access expression with a `ThisRef` or `SuperRef` as the base.

### New Statement Variants

```rust
pub enum StmtKind {
    // ... existing variants ...
    SetAssign {                    // bVar S= bOperand;
        target: Variable,
        operand: ExprKind,
        span: SourceSpan,
    },
    ResetAssign {                  // bVar R= bOperand;
        target: Variable,
        operand: ExprKind,
        span: SourceSpan,
    },
    RefAssign {                    // refVar REF= sourceVar;
        target: Variable,
        source: ExprKind,
        span: SourceSpan,
    },
    Continue(SourceSpan),          // CONTINUE;
}
```

### New Operator Variants

```rust
// For AND_THEN / OR_ELSE short-circuit operators. These join the other
// boolean/bitwise combinators, which live in CompareOp rather than Operator:
pub enum CompareOp {
    // ... existing variants ...
    AndThen,   // AND_THEN — short-circuit AND
    OrElse,    // OR_ELSE — short-circuit OR
}
```

## Language Extension Trait and Semantic Rule

### The `LanguageExtension` Trait

Every AST node representing a non-standard construct implements this trait. It provides the metadata needed for the `P9999 NotImplemented` diagnostic without any per-instance runtime data.

```rust
/// Marker trait for AST nodes representing non-standard language extensions.
///
/// Nodes implementing this trait are parsed and represented in the AST but
/// not yet semantically analyzed or supported in code generation. The semantic
/// rule `rule_unsupported_extension` walks the AST and emits P9999 for every
/// node that implements this trait.
///
/// As each extension graduates to full support, remove its LanguageExtension
/// impl. The semantic rule automatically stops flagging it.
pub trait LanguageExtension {
    /// Human-readable name of this extension (e.g., "METHOD declaration").
    fn extension_name(&self) -> &'static str;

    /// The source span for diagnostic reporting.
    fn extension_span(&self) -> SourceSpan;
}
```

**Example implementations:**

```rust
// METHOD declaration
impl LanguageExtension for MethodDeclaration {
    fn extension_name(&self) -> &'static str { "METHOD declaration" }
    fn extension_span(&self) -> SourceSpan { self.span }
}

// VAR_STAT section
impl LanguageExtension for VarStatSection {
    fn extension_name(&self) -> &'static str { "VAR_STAT section" }
    fn extension_span(&self) -> SourceSpan { self.span }
}

// CONTINUE statement
impl LanguageExtension for ContinueStatement {
    fn extension_name(&self) -> &'static str { "CONTINUE statement" }
    fn extension_span(&self) -> SourceSpan { self.span }
}
```

### Problem Code: `P9999 — NotImplemented`

Unsupported extensions are reported with the general-purpose `P9999 NotImplemented` diagnostic, constructed via `Diagnostic::not_implemented`. The message identifies the specific extension:

```
P9999 - Capability is not implemented (yet!)
  --> project/FB_Motor.TcPOU:15:1
   |
15 | METHOD Start : BOOL
   | ^^^^^^^^^^^^^^^^^^^^ METHOD declaration is recognized but not yet supported
   |                      by IronPLC
```

### Semantic Rule: `rule_unsupported_extension.rs`

A single visitor walks the AST and emits `P9999` for every `LanguageExtension` node. The visitor checks each AST node type that could be an extension:

```rust
pub fn apply(lib: &Library, _context: &SemanticContext) -> SemanticResult {
    let mut visitor = RuleUnsupportedExtension { diagnostics: Vec::new() };
    visitor.walk(lib).map_err(|e| vec![e])?;
    if !visitor.diagnostics.is_empty() {
        return Err(visitor.diagnostics);
    }
    Ok(())
}

impl RuleUnsupportedExtension {
    fn flag(&mut self, ext: &dyn LanguageExtension) {
        self.diagnostics.push(Diagnostic::not_implemented(Label::span(
            ext.extension_span(),
            format!(
                "{} is recognized but not yet supported by IronPLC",
                ext.extension_name(),
            ),
        )));
    }
}
```

The visitor overrides `visit_*` for each extension node type (MethodDeclaration, PropertyDeclaration, InterfaceDeclaration, etc.) and calls `check_extension`. As extensions graduate to full support, their `visit_*` override is removed (or their `LanguageExtension` impl is removed) and the rule stops flagging them.

### Graduation Path

When an extension moves from "parsed but unsupported" to "fully supported":

1. Remove the `LanguageExtension` impl from the AST node
2. Remove the `visit_*` override in `rule_unsupported_extension.rs`
3. Add real semantic rules for the construct
4. The `P9999` diagnostic automatically stops appearing for that construct

## Testing Strategy

### XML-level tests (twincat_parser.rs)

- POU with Method child elements
- POU with Property child elements (Get, Set, both, Get-only)
- Interface (`<Itf>`) elements
- Verify position adjustment works for method/property CDATA sections

### ST-level tests (parser)

- `FUNCTION_BLOCK` with `EXTENDS` and `IMPLEMENTS`
- `METHOD` and `END_METHOD` within function blocks
- `PROPERTY` with `GET`/`SET` accessors
- `INTERFACE` with method signatures
- Access modifiers on methods and properties
- `POINTER TO` and `REFERENCE TO` type declarations
- `UNION` type declarations
- `VAR_INST` and `VAR_STAT` sections
- `{attribute}` pragmas (verify they're skipped cleanly)
- Additional time types (`LTIME`, `LDT`, etc.)
- Enum with underlying type
- `S=` / `R=` / `REF=` extended assignment operators
- `S=`/`R=` chained on a single line
- `AND_THEN` / `OR_ELSE` short-circuit operators
- `CONTINUE` statement in loops

### Keyword safety regression test (MUST be added before any keyword promotion)

Before adding any keyword promotion code, add a test that proves every planned keyword is a valid identifier in standard mode. This is a **prerequisite** — it must exist and pass before any dialect transforms are implemented.

The test defines a function block where every planned TwinCAT/Siemens keyword is used as a variable name, and verifies it parses successfully in standard mode:

```rust
/// Proves that all planned dialect keywords remain valid identifiers
/// in standard IEC 61131-3 mode. If keyword promotion accidentally
/// leaks into standard parsing, this test will fail.
#[test]
fn parse_when_standard_mode_then_dialect_keywords_are_valid_identifiers() {
    let program = "
FUNCTION_BLOCK ALL_KEYWORDS_AS_VARS
VAR
    METHOD : INT;
    PROPERTY : INT;
    INTERFACE : INT;
    EXTENDS : INT;
    IMPLEMENTS : INT;
    PUBLIC : INT;
    PRIVATE : INT;
    PROTECTED : INT;
    INTERNAL : INT;
    ABSTRACT : INT;
    FINAL : INT;
    OVERRIDE : INT;
    THIS : INT;
    SUPER : INT;
    POINTER : INT;
    REFERENCE : INT;
    UNION : INT;
    CONTINUE : INT;
    LTIME : INT;
    LDATE : INT;
    GET : INT;
    SET : INT;
END_VAR

METHOD := 1;
PROPERTY := 2;
INTERFACE := 3;
EXTENDS := 4;
IMPLEMENTS := 5;
PUBLIC := 6;
PRIVATE := 7;
PROTECTED := 8;
INTERNAL := 9;
ABSTRACT := 10;
FINAL := 11;
OVERRIDE := 12;
THIS := 13;
SUPER := 14;
POINTER := 15;
REFERENCE := 16;
UNION := 17;
CONTINUE := 18;
LTIME := 19;
LDATE := 20;
GET := 21;
SET := 22;
END_FUNCTION_BLOCK
";
    // Parse with default (standard) options — no dialect
    let result = parse_program(program, &FileId::default(), &CompilerOptions::default());
    assert!(result.is_ok(), "Dialect keywords must remain valid identifiers in standard mode");
}
```

This test lives in `compiler/parser/src/tests/` alongside the other parser tests. It must be added **before** any `TokenType` variants for dialect keywords are created, and must continue to pass after they are added.

### Regression tests

- All existing TwinCAT XML tests continue to pass
- All existing standard ST tests continue to pass
- Standard ST files parsed with TwinCAT dialect produce identical results

### Integration tests

- Parse representative open-source TwinCAT projects without errors

## Phased Implementation

0. **Phase 0 — Prerequisites** (before any dialect code):
   - Keyword safety regression test: function block with all planned keywords as variable names, parsed in standard mode
   - `LanguageExtension` trait in the DSL crate
   - `rule_unsupported_extension.rs` semantic rule (empty initially — no extension nodes exist yet), emitting `P9999 NotImplemented`


1. **Phase 1 — Core OOP and pragmas** (enables parsing most real TwinCAT projects):
   - `Dialect` enum and `CompilerOptions` extension (shared infrastructure)
   - Token transform pipeline: keyword promotion + pragma collapsing (shared with Siemens SCL)
   - `{ }` pragma collapsing
   - `METHOD` / `END_METHOD` parsing in ST
   - `PROPERTY` / `END_PROPERTY` with `GET`/`SET` parsing in ST
   - `EXTENDS` / `IMPLEMENTS` on function blocks (virtually every FB uses these)
   - Method, Property, and Interface XML element handling in `twincat_parser.rs`
   - `INTERFACE` / `END_INTERFACE`
   - DSL: `MethodDeclaration`, `PropertyDeclaration`, `InterfaceDeclaration`, `extends`/`implements` fields
   - `LanguageExtension` impls on all new AST nodes; `rule_unsupported_extension` visitor overrides

2. **Phase 2 — Access modifiers and expressions**:
   - Access modifiers on methods/properties (`PUBLIC`, `PRIVATE`, `PROTECTED`, `INTERNAL`)
   - `ABSTRACT` / `FINAL` / `OVERRIDE` method modifiers
   - `THIS^` / `SUPER^` expressions
   - DSL: `MemberQualifiers`, `ThisRef`, `SuperRef`
   - `LanguageExtension` impls on new nodes

3. **Phase 3 — Type system extensions**:
   - `POINTER TO` / `REFERENCE TO`
   - `REF=` operator (parser-level, assignment context)
   - `UNION` / `END_UNION`
   - Additional time types (`LTIME`, `LDT`, `LTOD`, `LDATE`)
   - `VAR_INST`, `VAR_STAT`
   - Enum underlying types
   - `AND_THEN` / `OR_ELSE` short-circuit operators
   - `CONTINUE` statement
   - DSL: `PointerTo`, `ReferenceTo`, `MemberLayout`, `RefAssign`, `Continue`, `AndThen`/`OrElse`
   - `LanguageExtension` impls on new nodes

4. **Phase 4 — Advanced features**:
   - `S=` / `R=` extended assignment operators (parser-level, assignment context)
   - `__TRY` / `__CATCH` / `__FINALLY` / `__ENDTRY`
   - Conditional compilation pragmas (`{IF defined(...)}` / `{END_IF}`)
   - DSL: `SetAssign`, `ResetAssign`
   - `LanguageExtension` impls on new nodes

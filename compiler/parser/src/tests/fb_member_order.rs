//! Where a function block's methods and properties go: between its variable
//! blocks and its body, in any order among themselves. A body before a member
//! is rejected (see the comment on `function_block_declaration`).

use super::common::*;

#[test]
fn parse_when_members_precede_body_then_members_and_body_kept() {
    let source = "
FUNCTION_BLOCK FB_Motor
VAR
    speed : REAL;
END_VAR
METHOD Start
    speed := 1.0;
END_METHOD
PROPERTY Running : BOOL
GET
    Running := speed > 0.0;
END_GET
END_PROPERTY
METHOD Stop
    speed := 0.0;
END_METHOD
    speed := speed * 0.5;
    speed := speed + 0.1;
END_FUNCTION_BLOCK";
    let library = parse_program(source, &FileId::default(), &opts_with_fb_inheritance()).unwrap();
    let fb = extract_fb(&library);

    let methods: Vec<&Id> = fb.methods.iter().map(|m| &m.name).collect();
    assert_eq!(methods, [&Id::from("Start"), &Id::from("Stop")]);
    assert_eq!(fb.properties.len(), 1);
    let body = cast!(&fb.body, FunctionBlockBodyKind::Statements);
    assert_eq!(body.body.len(), 2);
}

/// The syntax error points at the first member after the body, not at the
/// body itself.
#[rstest]
#[case::method_after_body(
    "
FUNCTION_BLOCK FB_Motor
VAR
    speed : REAL;
END_VAR
    speed := 0.0;
METHOD Start
    speed := 1.0;
END_METHOD
END_FUNCTION_BLOCK",
    "METHOD"
)]
#[case::property_after_body(
    "
FUNCTION_BLOCK FB_Motor
VAR
    speed : REAL;
END_VAR
    speed := 0.0;
PROPERTY Speed : REAL
GET
    Speed := speed;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK",
    "PROPERTY"
)]
#[case::method_between_body_statements(
    "
FUNCTION_BLOCK FB_Motor
VAR
    speed : REAL;
END_VAR
METHOD Start
    speed := 1.0;
END_METHOD
    speed := 0.0;
METHOD Stop
    speed := 0.0;
END_METHOD
    speed := 2.0;
END_FUNCTION_BLOCK",
    "METHOD Stop"
)]
fn parse_when_member_follows_body_then_p0002_at_member(#[case] source: &str, #[case] member: &str) {
    let error = parse_program(source, &FileId::default(), &opts_with_fb_inheritance())
        .expect_err("a member after the body must be rejected");

    assert_eq!(error.code, "P0002");
    assert_eq!(error.primary.location.start, source.find(member).unwrap());
}

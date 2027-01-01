//! Validates SARIF logs.

use serde_json::Value;

/// Asserts that `log` is valid by the schema OASIS publishes at
/// <https://github.com/oasis-tcs/sarif-spec/blob/main/sarif-2.1/schema/sarif-schema-2.1.0.json>.
pub fn assert_valid_sarif(log: &Value) {
    let schema = include_str!("../../resources/test/sarif/sarif-schema-2.1.0.json");
    let schema: Value = serde_json::from_str(schema).unwrap();
    let validator = jsonschema::options()
        .should_validate_formats(true)
        .build(&schema)
        .unwrap();
    let errors: Vec<String> = validator.iter_errors(log).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
}

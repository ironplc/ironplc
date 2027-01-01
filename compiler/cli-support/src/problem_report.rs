//! Reports problems to another program: the `--error-format` option and the
//! SARIF 2.1.0 log it selects.
//!
//! [SARIF](https://docs.oasis-open.org/sarif/sarif/v2.1.0/sarif-v2.1.0.html) is
//! the OASIS standard JSON format for the results of static analysis. ADR-0099
//! says why it is the format.
//!
//! The programs have different error types, and the virtual machine must not
//! depend on the compiler's, so each program converts its own to [`Problem`].
//! The text format is not here: it is what each program already prints.

use std::io::{stdout, Write};

use ironplc_problems::docs_url::problem_help_url;
use log::error;
use serde_json::{json, Value};

/// How a command line program reports problems.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum ErrorFormat {
    /// Text for a person, on standard error.
    #[default]
    Text,
    /// A SARIF 2.1.0 log (JSON) for a program, on standard output.
    Sarif,
}

/// The options of the commands that report problems.
#[derive(clap::Args, Clone, Copy, Debug)]
pub struct ErrorArgs {
    /// How to report problems. A run with no problems writes nothing in
    /// either format.
    #[arg(long = "error-format", value_enum, default_value_t = ErrorFormat::Text)]
    pub error_format: ErrorFormat,
}

/// The program that reports the problems.
#[derive(Clone, Copy, Debug)]
pub struct Reporter {
    /// The name of the executable.
    pub name: &'static str,
    pub version: &'static str,
    /// The origin that links to the documentation carry (see
    /// [`problem_help_url`]).
    pub channel: &'static str,
}

/// One problem to report.
#[derive(Clone, Debug)]
pub struct Problem {
    /// The problem code, such as `P0001` or `V4001`.
    pub code: String,
    /// What the code means, whichever problem has it, if the program knows.
    pub summary: Option<String>,
    /// What is wrong this time.
    pub message: String,
    /// Where the problem is. `None` if it is not in a file, so that a program
    /// does not take a made-up position for a real one.
    pub location: Option<Location>,
    /// Other places that explain the problem, each with what is there.
    pub related: Vec<(Location, String)>,
}

/// A file, or a part of one.
#[derive(Clone, Debug)]
pub struct Location {
    /// The absolute URI of the file.
    pub uri: String,
    /// `None` for the whole file.
    pub region: Option<Region>,
}

/// A part of a file. Lines and columns count from 1, columns in code points,
/// and the end is the position after the last character.
#[derive(Clone, Copy, Debug)]
pub struct Region {
    pub start_line: u32,
    pub start_column: u32,
    pub end_line: u32,
    pub end_column: u32,
}

impl Reporter {
    /// Writes the SARIF log that reports `problems` to standard output.
    pub fn write_sarif(&self, problems: &[Problem]) {
        if let Err(err) = writeln!(stdout(), "{}", self.sarif(problems)) {
            error!("Failed writing to standard output: {err}");
        }
    }

    /// Builds the SARIF log that reports `problems`, in their order.
    fn sarif(&self, problems: &[Problem]) -> Value {
        let mut rules: Vec<&Problem> = vec![];
        let mut results = vec![];
        for problem in problems {
            let rule_index = rules
                .iter()
                .position(|rule| rule.code == problem.code)
                .unwrap_or_else(|| {
                    rules.push(problem);
                    rules.len() - 1
                });
            results.push(result(problem, rule_index));
        }
        let rules: Vec<Value> = rules.into_iter().map(|rule| self.rule(rule)).collect();

        json!({
            "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
            "version": "2.1.0",
            "runs": [{
                "tool": {"driver": {
                    "name": self.name,
                    "version": self.version,
                    "rules": rules,
                }},
                "columnKind": "unicodeCodePoints",
                "results": results,
            }],
        })
    }

    /// Describes the problem code of `problem`. GitHub code scanning reads
    /// the descriptions and `help` as well as `helpUri`.
    fn rule(&self, problem: &Problem) -> Value {
        let url = problem_help_url(&problem.code, self.version, self.channel, None, None);
        let mut rule = json!({
            "id": problem.code,
            "help": message(&format!("Learn more: {url}")),
            "helpUri": url,
        });
        if let Some(summary) = &problem.summary {
            rule["shortDescription"] = message(summary);
            rule["fullDescription"] = message(summary);
        }
        rule
    }
}

fn result(problem: &Problem, rule_index: usize) -> Value {
    let mut result = json!({
        "ruleId": problem.code,
        "ruleIndex": rule_index,
        "level": "error",
        "message": message(&problem.message),
    });
    if let Some(location) = &problem.location {
        result["locations"] = json!([{ "physicalLocation": physical_location(location) }]);
    }
    if !problem.related.is_empty() {
        let related = problem.related.iter().map(|(location, text)| {
            json!({"physicalLocation": physical_location(location), "message": message(text)})
        });
        result["relatedLocations"] = related.collect();
    }
    result
}

/// Builds a SARIF message. SARIF reads `{0}` in a message as a placeholder,
/// so a literal brace is written twice (section 3.11.5).
fn message(text: &str) -> Value {
    json!({ "text": text.replace('{', "{{").replace('}', "}}") })
}

fn physical_location(location: &Location) -> Value {
    let mut physical = json!({"artifactLocation": {"uri": location.uri}});
    if let Some(region) = location.region {
        physical["region"] = json!({
            "startLine": region.start_line,
            "startColumn": region.start_column,
            "endLine": region.end_line,
            "endColumn": region.end_column,
        });
    }
    physical
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORTER: Reporter = Reporter {
        name: "ironplctest",
        version: "1.2.3",
        channel: "test",
    };

    fn problem(code: &str) -> Problem {
        Problem {
            code: code.to_string(),
            summary: None,
            message: String::from("wrong"),
            location: None,
            related: vec![],
        }
    }

    /// The one run of the log that reports `problems`.
    fn run_of(problems: &[Problem]) -> Value {
        REPORTER.sarif(problems)["runs"][0].clone()
    }

    #[test]
    fn sarif_when_all_parts_then_log_validates_and_has_each() {
        let location = |line| Location {
            uri: String::from("file:///a.st"),
            region: Some(Region {
                start_line: line,
                start_column: 2,
                end_line: line,
                end_column: 4,
            }),
        };
        let log = REPORTER.sarif(&[Problem {
            summary: Some(String::from("What it means")),
            location: Some(location(3)),
            related: vec![(location(1), String::from("declared here"))],
            ..problem("P0001")
        }]);

        ironplc_test::assert_valid_sarif(&log);
        let run = &log["runs"][0];
        let rule = &run["tool"]["driver"]["rules"][0];
        assert_eq!(rule["shortDescription"]["text"], "What it means");
        let url = rule["helpUri"].as_str().unwrap();
        assert!(url.contains("/P0001.html?version=1.2.3&channel=test"));
        let result = &run["results"][0];
        assert_eq!(
            result["locations"][0]["physicalLocation"],
            json!({
                "artifactLocation": {"uri": "file:///a.st"},
                "region": {"startLine": 3, "startColumn": 2, "endLine": 3, "endColumn": 4},
            })
        );
        let related = &result["relatedLocations"][0];
        assert_eq!(related["message"]["text"], "declared here");
        assert_eq!(related["physicalLocation"]["region"]["startLine"], 1);
    }

    #[test]
    fn sarif_when_only_code_and_message_then_log_validates_without_locations() {
        let log = REPORTER.sarif(&[problem("V4001")]);

        ironplc_test::assert_valid_sarif(&log);
        let result = &log["runs"][0]["results"][0];
        assert!(result.get("locations").is_none());
        assert!(result.get("relatedLocations").is_none());
    }

    #[test]
    fn sarif_when_whole_file_then_location_has_no_region() {
        let location = Some(Location {
            uri: String::from("file:///a.st"),
            region: None,
        });
        let run = run_of(&[Problem {
            location,
            ..problem("P0001")
        }]);

        assert_eq!(
            run["results"][0]["locations"][0]["physicalLocation"],
            json!({"artifactLocation": {"uri": "file:///a.st"}})
        );
    }

    #[test]
    fn sarif_when_message_has_braces_then_escaped() {
        let run = run_of(&[Problem {
            message: String::from("found {0}"),
            ..problem("P0001")
        }]);

        assert_eq!(run["results"][0]["message"]["text"], "found {{0}}");
    }

    #[test]
    fn sarif_when_code_repeats_then_one_rule() {
        let run = run_of(&[problem("P0001"), problem("P0002"), problem("P0001")]);

        let rules = run["tool"]["driver"]["rules"].as_array().unwrap();
        assert_eq!(rules.len(), 2);
        for result in run["results"].as_array().unwrap() {
            let index = result["ruleIndex"].as_u64().unwrap() as usize;
            assert_eq!(rules[index]["id"], result["ruleId"]);
        }
    }
}

//! Where the documentation of a problem code is on www.ironplc.com.

/// The documented problem-code families: a code's leading letter paired with
/// the www.ironplc.com reference section its page lives in.
///
/// This is the table [`docs_section`] reads. It is a table rather than a `match`
/// arm so that it can also be handed to callers that cannot call into Rust — the
/// playground's front end asks the WASM crate for it instead of testing code
/// prefixes itself, which is how a fourth copy of this mapping was removed.
pub const DOCS_SECTIONS: &[(char, &str)] = &[('P', "compiler"), ('V', "runtime"), ('E', "editor")];

/// The section reported for a code whose family is not in [`DOCS_SECTIONS`].
pub const UNKNOWN_DOCS_SECTION: &str = "unknown";

/// The www.ironplc.com reference section that documents a problem code, derived
/// from its leading letter: `P####` → `compiler`, `V####` → `runtime`,
/// `E####` → `editor`.
///
/// Returns [`UNKNOWN_DOCS_SECTION`] for any unrecognized prefix rather than
/// guessing a section: a `…/reference/unknown/problems/…` URL 404s honestly
/// instead of confidently pointing at the wrong docs. The
/// `docs_section_covers_every_documented_code` test in this module walks the
/// docs tree and fails if any documented code's prefix is left unmapped, so
/// adding a new code family without updating [`DOCS_SECTIONS`] is caught at test
/// time rather than shipping a broken link.
pub fn docs_section(code: &str) -> &'static str {
    let Some(prefix) = code.chars().next() else {
        return UNKNOWN_DOCS_SECTION;
    };
    DOCS_SECTIONS
        .iter()
        .find(|(letter, _)| *letter == prefix)
        .map_or(UNKNOWN_DOCS_SECTION, |(_, section)| *section)
}

/// Builds the www.ironplc.com documentation URL for a problem `code`, tagged
/// with the `channel` it was surfaced through.
///
/// Every channel — CLI, LSP/editor, MCP — funnels through here rather than
/// formatting the URL itself, so the section can only ever come from
/// [`docs_section`]. The language server used to format its own URL with the
/// section written out as `compiler`, which sent any non-`P` diagnostic to a
/// page that does not exist; a single builder makes that class of bug
/// unrepresentable rather than merely fixed. The
/// `problem_help_url_is_the_only_place_rust_names_the_docs_host` test fails if
/// another Rust module starts minting these URLs again.
///
/// The URL is a working docs link regardless of the query string. `version`
/// carries the client version, which the out-of-date banner in
/// docs/_static/version-check.js reads, and PostHog captures `version` and
/// `channel` as breakdown dimensions via `custom_campaign_params` in
/// docs/_static/posthog-init.js, so we can see where and on which version
/// people reach these pages. `source_file`/`source_line` — the Rust source
/// location that raised the diagnostic — are appended when present so a
/// maintainer can see what a remote user hit.
///
/// `source_file` comes from `file!()`, which uses the path separator of the
/// machine that built the compiler. A Windows build therefore records
/// backslashes, which are not legal in a URL: the language server's URI parser
/// rejects them, and the editor then shows the problem code with no link at
/// all. The separator is written as `/` on every platform, which also gives one
/// location one spelling in PostHog.
pub fn problem_help_url(
    code: &str,
    version: &str,
    channel: &str,
    source_file: Option<&str>,
    source_line: Option<u32>,
) -> String {
    let mut url = format!(
        "https://www.ironplc.com/reference/{section}/problems/{code}.html?version={version}&channel={channel}",
        section = docs_section(code),
    );
    if let Some(file) = source_file {
        url.push_str(&format!("&file={}", file.replace('\\', "/")));
    }
    if let Some(line) = source_line {
        url.push_str(&format!("&line={line}"));
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docs_section_when_known_prefix_then_matches_reference_section() {
        assert_eq!(docs_section("P0001"), "compiler");
        assert_eq!(docs_section("V6008"), "runtime");
        assert_eq!(docs_section("E0001"), "editor");
    }

    #[test]
    fn docs_section_when_unknown_prefix_then_unknown() {
        // A future code family must not be silently attributed to an existing
        // section; it falls back to "unknown" (a 404) until mapped.
        assert_eq!(docs_section("D0001"), "unknown");
        assert_eq!(docs_section(""), "unknown");
    }

    /// The repository root, relative to this crate.
    fn repo_root() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    /// Every documented problem code, paired with the reference section whose
    /// `problems/` directory actually holds its page, read from the real docs
    /// tree. Shared by the two tests below so the tree walk exists once.
    fn documented_codes() -> Vec<(String, String)> {
        let reference = repo_root().join("docs/reference");
        let mut codes = Vec::new();

        for section_entry in std::fs::read_dir(&reference)
            .unwrap_or_else(|e| panic!("read {}: {e}", reference.display()))
            .flatten()
        {
            let section = section_entry.file_name().to_string_lossy().to_string();
            let problems_dir = section_entry.path().join("problems");
            let Ok(files) = std::fs::read_dir(&problems_dir) else {
                continue; // Not every reference section has a problems/ dir.
            };

            for file in files.flatten() {
                let name = file.file_name().to_string_lossy().to_string();
                let Some(code) = name.strip_suffix(".rst") else {
                    continue;
                };
                // Problem-code files are <LETTER><digits> (e.g. P0001); skip
                // index.rst and any other prose pages.
                let mut chars = code.chars();
                let is_code = matches!(chars.next(), Some(c) if c.is_ascii_uppercase())
                    && !code[1..].is_empty()
                    && code[1..].chars().all(|c| c.is_ascii_digit());
                if !is_code {
                    continue;
                }

                codes.push((section.clone(), code.to_string()));
            }
        }

        assert!(
            !codes.is_empty(),
            "found no documented problem codes under {} — test wiring is broken",
            reference.display()
        );
        codes
    }

    // Guards against a new documented code family (a new
    // docs/reference/<section>/problems/ directory) slipping past `docs_section`
    // and shipping a wrong or 404 problem-code link. Walks the real docs tree
    // and asserts every documented code's prefix maps to the section directory
    // that actually contains its page. If this fails, add the new prefix to
    // `docs_section`.
    #[test]
    fn docs_section_covers_every_documented_code() {
        for (section, code) in documented_codes() {
            assert_eq!(
                docs_section(&code),
                section,
                "docs_section({code}) should be {section:?} (its page lives in \
                 docs/reference/{section}/problems/); a new code family needs a \
                 matching arm in docs_section",
            );
        }
    }

    #[test]
    fn problem_help_url_when_known_prefix_then_links_to_that_section() {
        assert!(problem_help_url("P0001", "1.0.0", "cli", None, None)
            .starts_with("https://www.ironplc.com/reference/compiler/problems/P0001.html?"));
        assert!(problem_help_url("V6008", "1.0.0", "cli", None, None)
            .starts_with("https://www.ironplc.com/reference/runtime/problems/V6008.html?"));
        assert!(problem_help_url("E0001", "1.0.0", "cli", None, None)
            .starts_with("https://www.ironplc.com/reference/editor/problems/E0001.html?"));
    }

    #[test]
    fn problem_help_url_when_unknown_prefix_then_unknown_section() {
        // An unmapped family must 404 honestly rather than be attributed to an
        // existing section, which would look like a working link to the wrong
        // page.
        assert!(problem_help_url("D0001", "1.0.0", "cli", None, None)
            .contains("/reference/unknown/problems/D0001.html"));
    }

    #[test]
    fn problem_help_url_when_channel_given_then_tagged_with_version_and_channel() {
        let url = problem_help_url("P0001", "1.2.3", "mcp", None, None);
        assert!(url.ends_with("?version=1.2.3&channel=mcp"));
        assert!(!url.contains("&file="));
        assert!(!url.contains("&line="));
    }

    #[test]
    fn problem_help_url_when_source_location_then_appends_file_and_line() {
        let url = problem_help_url(
            "P0001",
            "1.2.3",
            "extension",
            Some("compiler/analyzer/src/rule_example.rs"),
            Some(42),
        );
        assert!(url.contains("&file=compiler/analyzer/src/rule_example.rs"));
        assert!(url.contains("&line=42"));
    }

    #[test]
    fn problem_help_url_when_windows_source_path_then_uses_forward_slashes() {
        let url = problem_help_url(
            "P9998",
            "1.2.3",
            "extension",
            Some(r"analyzer\src\rule_example.rs"),
            Some(42),
        );
        assert!(url.ends_with("&file=analyzer/src/rule_example.rs&line=42"));
    }

    // The end-to-end guard: for every code that has a documentation page, the
    // URL we actually hand a user must point at the directory that page lives
    // in. `docs_section_covers_every_documented_code` checks the mapping;
    // this checks the thing built from it, so a builder that ignored
    // `docs_section` (as the language server once did) fails here.
    #[test]
    fn problem_help_url_when_every_documented_code_then_points_at_its_page() {
        for (section, code) in documented_codes() {
            let url = problem_help_url(&code, "1.0.0", "cli", None, None);
            assert!(
                url.contains(&format!("/reference/{section}/problems/{code}.html")),
                "problem_help_url({code}) is {url}, but the page lives in \
                 docs/reference/{section}/problems/",
            );
        }
    }

    // Keeps the fix for the language server's hardcoded `compiler` section from
    // coming back in a new channel. `problem_help_url` is the only place in the
    // compiler allowed to name the documentation host; anything else formatting
    // its own URL is free to pick the wrong section, which is exactly the bug
    // this consolidation removed. A new channel calls the builder.
    #[test]
    fn problem_help_url_is_the_only_place_rust_names_the_docs_host() {
        const HOST: &str = "ironplc.com/reference";
        let compiler = repo_root().join("compiler");
        let this_file = compiler.join("problems/src/docs_url.rs");

        let mut offenders = Vec::new();
        let mut dirs = vec![compiler.clone()];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir)
                .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
                .flatten()
            {
                let path = entry.path();
                if path.is_dir() {
                    // Build output is not source; it contains our own strings.
                    if entry.file_name() == "target" {
                        continue;
                    }
                    dirs.push(path);
                } else if path.extension().is_some_and(|e| e == "rs")
                    && path.canonicalize().ok() != this_file.canonicalize().ok()
                    && std::fs::read_to_string(&path).is_ok_and(|t| t.contains(HOST))
                {
                    offenders.push(path.display().to_string());
                }
            }
        }

        assert!(
            offenders.is_empty(),
            "these build a documentation URL instead of calling problem_help_url, so \
             nothing stops them naming the wrong reference section: {}",
            offenders.join(", "),
        );
    }
}

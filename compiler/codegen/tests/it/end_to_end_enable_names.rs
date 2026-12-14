//! End-to-end tests of variables named `EN` and `ENO`. They are keywords
//! (IEC 61131-3:2003, annex C) that `--allow-keywords-as-names` makes names
//! anywhere, so a program may name its own variables after them.

use ironplc_parser::options::CompilerOptions;

e2e_i32_with!(
    end_to_end_when_keywords_as_names_and_program_variables_named_en_and_eno_then_read_and_written,
    CompilerOptions {
        allow_keywords_as_names: true,
        ..CompilerOptions::default()
    },
    "
PROGRAM main
  VAR
    en : BOOL := FALSE;
    ENO : BOOL;
  END_VAR
  ENO := NOT en;
END_PROGRAM
",
    &[("en", 0), ("ENO", 1)],
);

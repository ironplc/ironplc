//! End-to-end tests of variables named `EN` and `ENO`, names like any other
//! (IEC 61131-3 does not reserve them, 2003, annex C).

e2e_i32!(
    end_to_end_when_program_variables_named_en_and_eno_then_read_and_written,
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

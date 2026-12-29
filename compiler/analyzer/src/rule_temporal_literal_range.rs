//! Semantic rule that a temporal literal names a value its type can hold:
//! one whose count fits the type's storage (P2038, P2039), and one the
//! type's unit expresses exactly (P2052).
//!
//! A literal is never cut to fit its type. `T#1.5ms` is not a `TIME`, which
//! counts whole milliseconds, and `DT#2024-01-02-10:00:00.75` is not a
//! `DATE_AND_TIME`, which counts whole seconds: each is reported rather than
//! silently stored as 1 ms or as 10:00:00 (#2992).
//!
//! A temporal value is an integer count in a fixed unit: milliseconds for a
//! `TIME` or a time of day, nanoseconds for an `LTIME`, seconds since
//! 1970-01-01 for a date or a date-and-time. The literal's type decides how wide that count is and
//! whether it is signed, so the same question answers all four families —
//! *does this count fit the storage this type gives it?*
//!
//! | Type | Storage | Range |
//! |---|---|---|
//! | `TIME` | signed 32-bit ms | ±24.8 days |
//! | `LTIME` | 64-bit ns, signed or unsigned as `policy_ltime_storage` selects (ADR-0087) | ±292 years, or 0 to 584 years |
//! | `DATE`, `DATE_AND_TIME` | unsigned 32-bit s | 1970-01-01 to 2106-02-07 |
//! | `LDATE`, `LDATE_AND_TIME` | unsigned 64-bit s | 1970-01-01 onwards |
//! | `TIME_OF_DAY`, `LTIME_OF_DAY` | unsigned ms | bounded by construction |
//!
//! The count and its storage come from the literal
//! ([`StoredCount`](ironplc_dsl::time::StoredCount)) and the comparison from
//! [`value_range::fits`](crate::value_range::fits) — the same comparison
//! codegen makes when it emits the value, so a program that analyzes cleanly
//! cannot then fail to compile for the reason this rule exists to report.
//!
//! ## The range is the literal's own
//!
//! A literal states its type in its prefix, so it is held to that type's range
//! wherever it is written — the way `rule_constant_range` holds `INT#40000` to
//! `INT` whatever it is stored into. `DATE#2200-01-01` is out of range even
//! when assigned to an `LDATE`, and the fix is to write `LDATE#2200-01-01`,
//! not to widen the variable.
//!
//! Before the prefix survived parsing, every temporal literal was the 32-bit
//! member of its family, so an `LDATE` reached no further than a `DATE`
//! (issue #1560) and an out-of-range count wrapped rather than being
//! reported: `LDATE#2200-01-01` became 2063-11-24, and `T#30d` became a
//! *negative* 19.7 days.
//!
//! ## Passes
//!
//! ```ignore
//! PROGRAM main
//!    VAR
//!       last32 : DATE := DATE#2106-02-07;
//!       far : LDATE := LDATE#2200-01-01;   (* 64 bits reach further *)
//!       wait : TIME := T#24d;
//!       long_wait : LTIME := LTIME#30d;
//!    END_VAR
//! END_PROGRAM
//! ```
//!
//! ## Fails
//!
//! ```ignore
//! PROGRAM main
//!    VAR
//!       past32 : DATE := DATE#2106-02-08;   (* past 2106-02-07 *)
//!       historic : DATE := DATE#1969-12-31; (* before the epoch *)
//!       too_long : TIME := T#30d;           (* past 24.8 days *)
//!    END_VAR
//! END_PROGRAM
//! ```
use ironplc_dsl::{
    common::{ElementaryTypeName, Library},
    core::SourceSpan,
    diagnostic::{Diagnostic, Label},
    temporal_storage::{TemporalPolicies, TemporalStorage, TemporalUnit},
    time::{DateAndTimeLiteral, DateLiteral, DurationLiteral, StoredCount, TimeOfDayLiteral},
    visitor::Visitor,
};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;
use std::convert::Infallible;

use crate::{
    result::SemanticResult,
    rule_support::{run_rule, DiagnosticVisitor},
    semantic_context::SemanticContext,
    value_range,
};

pub fn apply(
    lib: &Library,
    _context: &SemanticContext,
    options: &CompilerOptions,
) -> SemanticResult {
    run_rule(
        RuleTemporalLiteralRange {
            policies: options.temporal_policies(),
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleTemporalLiteralRange {
    /// The behavior policies that decide each type's storage (ADR-0087).
    policies: TemporalPolicies,
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleTemporalLiteralRange {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl RuleTemporalLiteralRange {
    /// Reports `literal` when its type cannot hold the count it names.
    ///
    /// Every family is checked the same way and differs only in what it is
    /// called and how it spells its value, because one count and one storage
    /// decide the outcome for all of them.
    fn check(
        &mut self,
        stored: StoredCount,
        type_name: ElementaryTypeName,
        value: String,
        problem: Problem,
        span: &SourceSpan,
    ) {
        if value_range::fits(stored.count, stored.bits, stored.signed) {
            return;
        }

        let type_name = type_name.to_string();
        self.diagnostics.push(
            Diagnostic::problem(
                problem,
                Label::span(span.clone(), format!("{type_name} cannot hold this value")),
            )
            .with_context("value", &value)
            .with_context("type", &type_name),
        );
    }
}

impl RuleTemporalLiteralRange {
    /// Reports `literal`, written `text`, when its value has a part finer than
    /// the unit its type counts.
    fn check_exact(
        &mut self,
        storage: TemporalStorage,
        nanoseconds: i128,
        type_name: ElementaryTypeName,
        text: String,
        span: &SourceSpan,
    ) {
        if storage.is_exact(nanoseconds) {
            return;
        }

        let type_name = type_name.to_string();
        let unit = match storage.unit {
            TemporalUnit::Nanoseconds => "nanoseconds",
            TemporalUnit::Milliseconds => "milliseconds",
            TemporalUnit::Seconds => "seconds",
        };
        self.diagnostics.push(
            Diagnostic::problem(
                Problem::TemporalLiteralNotExact,
                Label::span(span.clone(), format!("{type_name} stores whole {unit}")),
            )
            .with_context("value", &text)
            .with_context("type", &type_name),
        );
    }
}

impl Visitor<Infallible> for RuleTemporalLiteralRange {
    type Value = ();

    fn visit_duration_literal(&mut self, node: &DurationLiteral) -> Result<(), Infallible> {
        let stored = node.stored_count(self.policies);
        self.check(
            stored,
            node.type_name(),
            format!("{}ms", stored.count),
            Problem::DurationLiteralOutOfRange,
            &node.span,
        );
        self.check_exact(
            node.storage(self.policies),
            node.nanoseconds(),
            node.type_name(),
            node.to_string(),
            &node.span,
        );
        Ok(())
    }

    fn visit_time_of_day_literal(&mut self, node: &TimeOfDayLiteral) -> Result<(), Infallible> {
        self.check(
            node.stored_count(self.policies),
            node.type_name(),
            node.daytime_text(),
            Problem::DurationLiteralOutOfRange,
            &node.span,
        );
        self.check_exact(
            node.storage(self.policies),
            node.nanoseconds(),
            node.type_name(),
            node.to_string(),
            &node.span,
        );
        Ok(())
    }

    fn visit_date_literal(&mut self, node: &DateLiteral) -> Result<(), Infallible> {
        let (year, month, day) = node.ymd();
        self.check(
            node.stored_count(self.policies),
            node.type_name(),
            format!("{year}-{month:02}-{day:02}"),
            Problem::DateLiteralOutOfRange,
            &node.span,
        );
        Ok(())
    }

    fn visit_date_and_time_literal(&mut self, node: &DateAndTimeLiteral) -> Result<(), Infallible> {
        let (year, month, day) = node.ymd();
        self.check(
            node.stored_count(self.policies),
            node.type_name(),
            format!("{year}-{month:02}-{day:02}-{}", node.daytime_text()),
            Problem::DateLiteralOutOfRange,
            &node.span,
        );
        self.check_exact(
            node.storage(self.policies),
            node.nanoseconds(),
            node.type_name(),
            node.to_string(),
            &node.span,
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::test_helpers::edition3_options;
    use ironplc_parser::options::{CompilerOptions, LtimeStorage, TimeStorage};
    use ironplc_problems::Problem;

    /// A `TIME` stored as an unsigned count, as the TwinCAT, CODESYS and
    /// RuSTy profiles select.
    fn unsigned_time_options() -> CompilerOptions {
        CompilerOptions {
            policy_time_storage: TimeStorage::UnsignedMilliseconds,
            ..CompilerOptions::default()
        }
    }

    /// Edition 3, with an `LTIME` stored as an unsigned count, as the
    /// TwinCAT, CODESYS and RuSTy profiles select.
    fn unsigned_ltime_options() -> CompilerOptions {
        CompilerOptions {
            policy_ltime_storage: LtimeStorage::UnsignedNanoseconds,
            ..edition3_options()
        }
    }

    // The 64-bit members need Edition 3: `LTIME`, `LDATE`, `LTOD` and `LDT`
    // are Edition 3 keywords, and are identifiers without them.

    // --- The 32-bit boundary, from both sides ---
    //
    // The ranges this rule reports are only as true as these: each pair pins
    // the last value the storage holds and the first it does not.

    rule_ok!(
        apply_when_date_is_last_representable_then_ok,
        "
PROGRAM main
VAR
    d : DATE := DATE#2106-02-07;
END_VAR
END_PROGRAM"
    );

    rule_err_at!(
        apply_when_date_is_past_last_representable_then_error,
        "
PROGRAM main
VAR
    d : DATE := DATE#2106-02-08;
END_VAR
END_PROGRAM",
        Problem::DateLiteralOutOfRange,
        "DATE#2106-02-08"
    );

    rule_ok!(
        apply_when_date_is_epoch_then_ok,
        "
PROGRAM main
VAR
    d : DATE := DATE#1970-01-01;
END_VAR
END_PROGRAM"
    );

    rule_err_at!(
        apply_when_date_is_before_epoch_then_error,
        "
PROGRAM main
VAR
    d : DATE := DATE#1969-12-31;
END_VAR
END_PROGRAM",
        Problem::DateLiteralOutOfRange,
        "DATE#1969-12-31"
    );

    rule_ok!(
        apply_when_date_and_time_is_last_representable_then_ok,
        "
PROGRAM main
VAR
    d : DT := DT#2106-02-07-06:28:15;
END_VAR
END_PROGRAM"
    );

    rule_err_at!(
        apply_when_date_and_time_is_past_last_representable_then_error,
        "
PROGRAM main
VAR
    d : DT := DT#2106-02-07-06:28:16;
END_VAR
END_PROGRAM",
        Problem::DateLiteralOutOfRange,
        "DT#2106-02-07-06:28:16"
    );

    // A fraction of a second is not a `DATE_AND_TIME`, which counts whole
    // seconds: it is reported, not cut to the last representable second.
    rule_err_at!(
        apply_when_date_and_time_has_fraction_of_second_then_not_exact,
        "
PROGRAM main
VAR
    d : DT := DT#2106-02-07-06:28:15.999;
END_VAR
END_PROGRAM",
        Problem::TemporalLiteralNotExact,
        "DT#2106-02-07-06:28:15.999"
    );

    // --- A duration is signed, so both ends are 32-bit two's complement ---

    rule_ok!(
        apply_when_duration_is_last_representable_then_ok,
        "
PROGRAM main
VAR
    t : TIME := T#2147483647ms;
END_VAR
END_PROGRAM"
    );

    rule_err_at!(
        apply_when_duration_is_past_last_representable_then_error,
        "
PROGRAM main
VAR
    t : TIME := T#30d;
END_VAR
END_PROGRAM",
        Problem::DurationLiteralOutOfRange,
        "T#30d"
    );

    rule_err_at!(
        apply_when_duration_is_below_first_representable_then_error,
        "
PROGRAM main
VAR
    t : TIME := T#-30d;
END_VAR
END_PROGRAM",
        Problem::DurationLiteralOutOfRange,
        "T#-30d"
    );

    // --- The 64-bit members reach further, which is issue #1560's second
    //     problem: each of these was reported before the literal carried the
    //     type its prefix named.

    rule_ok!(
        apply_when_ldate_is_past_the_32_bit_ceiling_then_ok,
        "
PROGRAM main
VAR
    d : LDATE := LDATE#2200-01-01;
END_VAR
END_PROGRAM",
        edition3_options()
    );

    rule_ok!(
        apply_when_ldt_is_past_the_32_bit_ceiling_then_ok,
        "
PROGRAM main
VAR
    d : LDT := LDT#2200-01-01-00:00:00;
END_VAR
END_PROGRAM",
        edition3_options()
    );

    rule_ok!(
        apply_when_ltime_is_past_the_32_bit_ceiling_then_ok,
        "
PROGRAM main
VAR
    t : LTIME := LTIME#30d;
END_VAR
END_PROGRAM",
        edition3_options()
    );

    // --- A `TIME` is signed or not as its policy says (ADR-0088) ---

    rule_ok!(
        apply_when_unsigned_time_is_largest_twincat_time_then_ok,
        "
PROGRAM main
VAR
    t : TIME := T#49d17h2m47s295ms;
END_VAR
END_PROGRAM",
        unsigned_time_options()
    );

    rule_err_at!(
        apply_when_unsigned_time_is_past_its_range_then_error,
        "
PROGRAM main
VAR
    t : TIME := T#49d17h2m47s296ms;
END_VAR
END_PROGRAM",
        Problem::DurationLiteralOutOfRange,
        "T#49d17h2m47s296ms",
        unsigned_time_options()
    );

    rule_err_at!(
        apply_when_unsigned_time_is_negative_then_error,
        "
PROGRAM main
VAR
    t : TIME := T#-1ms;
END_VAR
END_PROGRAM",
        Problem::DurationLiteralOutOfRange,
        "T#-1ms",
        unsigned_time_options()
    );

    // --- An `LTIME` counts nanoseconds, signed or not as the policy says ---
    //
    // The signed maximum is 2^63 - 1 ns, 106751d23h47m16s854.775807ms; the
    // unsigned maximum 2^64 - 1 ns, 213503d23h34m33s709.551615ms (ADR-0087).

    rule_ok!(
        apply_when_signed_ltime_is_last_whole_millisecond_then_ok,
        "
PROGRAM main
VAR
    t : LTIME := LTIME#106751d23h47m16s854ms;
    n : LTIME := LTIME#-106751d23h47m16s854ms;
END_VAR
END_PROGRAM",
        edition3_options()
    );

    rule_err_at!(
        apply_when_signed_ltime_is_past_its_range_then_error,
        "
PROGRAM main
VAR
    t : LTIME := LTIME#106751d23h47m16s855ms;
END_VAR
END_PROGRAM",
        Problem::DurationLiteralOutOfRange,
        "LTIME#106751d23h47m16s855ms",
        edition3_options()
    );

    rule_ok!(
        apply_when_unsigned_ltime_is_largest_twincat_whole_millisecond_then_ok,
        "
PROGRAM main
VAR
    t : LTIME := LTIME#213503d23h34m33s709ms;
END_VAR
END_PROGRAM",
        unsigned_ltime_options()
    );

    rule_err_at!(
        apply_when_unsigned_ltime_is_past_its_range_then_error,
        "
PROGRAM main
VAR
    t : LTIME := LTIME#213503d23h34m33s710ms;
END_VAR
END_PROGRAM",
        Problem::DurationLiteralOutOfRange,
        "LTIME#213503d23h34m33s710ms",
        unsigned_ltime_options()
    );

    rule_err_at!(
        apply_when_unsigned_ltime_is_negative_then_error,
        "
PROGRAM main
VAR
    t : LTIME := LTIME#-1ms;
END_VAR
END_PROGRAM",
        Problem::DurationLiteralOutOfRange,
        "LTIME#-1ms",
        unsigned_ltime_options()
    );

    // A 64-bit date is still bounded below by the epoch: the count is
    // unsigned at both widths.
    rule_err!(
        apply_when_ldate_is_before_epoch_then_error,
        "
PROGRAM main
VAR
    d : LDATE := LDATE#1969-12-31;
END_VAR
END_PROGRAM",
        [Problem::DateLiteralOutOfRange],
        edition3_options()
    );

    // --- The literal's own type decides, not the variable's ---

    // `DATE#` names a `DATE` whatever it is stored into, the way `INT#40000`
    // names an `INT`. Widening the variable does not widen the literal.
    rule_err_at!(
        apply_when_short_literal_is_out_of_range_in_a_long_variable_then_error,
        "
PROGRAM main
VAR
    d : LDATE := DATE#2200-01-01;
END_VAR
END_PROGRAM",
        Problem::DateLiteralOutOfRange,
        "DATE#2200-01-01"
    );

    // --- Every position a literal can be written in ---

    rule_err_at!(
        apply_when_out_of_range_literal_is_assigned_then_error,
        "
PROGRAM main
VAR
    t : TIME;
END_VAR
    t := T#30d;
END_PROGRAM",
        Problem::DurationLiteralOutOfRange,
        "T#30d"
    );

    rule_err_at!(
        apply_when_out_of_range_literal_is_compared_then_error,
        "
PROGRAM main
VAR
    d : DATE;
    late : BOOL;
END_VAR
    late := d > DATE#2200-01-01;
END_PROGRAM",
        Problem::DateLiteralOutOfRange,
        "DATE#2200-01-01"
    );

    // --- Every violation is reported, not just the first ---

    rule_err!(
        apply_when_several_literals_are_out_of_range_then_reports_every_one,
        "
PROGRAM main
VAR
    a : DATE := DATE#2200-01-01;
    b : DATE := DATE#1969-12-31;
END_VAR
END_PROGRAM",
        [Problem::DateLiteralOutOfRange; 2]
    );

    // --- What the rule does not report ---

    rule_ok!(
        apply_when_literals_are_in_range_then_ok,
        "
PROGRAM main
VAR
    d : DATE := DATE#2024-06-15;
    t : TIME_OF_DAY := TOD#23:59:59;
    s : DT := DT#2024-06-15-12:30:00;
    i : TIME := T#1d;
END_VAR
END_PROGRAM"
    );

    // A time of day is bounded by construction at either width, so neither
    // can be out of range.
    rule_ok!(
        apply_when_time_of_day_is_end_of_day_then_ok,
        "
PROGRAM main
VAR
    t : TIME_OF_DAY := TOD#23:59:59;
    l : LTIME_OF_DAY := LTOD#23:59:59;
END_VAR
END_PROGRAM",
        edition3_options()
    );

    // --- A literal the type's unit expresses exactly ---

    rule_err_at!(
        apply_when_duration_has_fraction_of_millisecond_then_not_exact,
        "
PROGRAM main
VAR
    t : TIME := T#1.5ms;
END_VAR
END_PROGRAM",
        Problem::TemporalLiteralNotExact,
        "T#1.5ms"
    );

    rule_err_at!(
        apply_when_negative_duration_has_fraction_of_millisecond_then_not_exact,
        "
PROGRAM main
VAR
    t : TIME := T#-0.25ms;
END_VAR
END_PROGRAM",
        Problem::TemporalLiteralNotExact,
        "T#-0.25ms"
    );

    // An `LTIME` counts nanoseconds (ADR-0087), so a fraction of a
    // millisecond is a value it holds.
    rule_ok!(
        apply_when_long_duration_has_fraction_of_millisecond_then_ok,
        "
PROGRAM main
VAR
    t : LTIME := LTIME#1.5ms;
END_VAR
END_PROGRAM",
        edition3_options()
    );

    rule_ok!(
        apply_when_fraction_of_larger_unit_is_whole_milliseconds_then_ok,
        "
PROGRAM main
VAR
    t : TIME := T#1.5s;
    u : TIME := T#0.001s;
END_VAR
END_PROGRAM"
    );

    rule_err_at!(
        apply_when_time_of_day_has_fraction_of_millisecond_then_not_exact,
        "
PROGRAM main
VAR
    t : TOD := TOD#10:00:00.0009;
END_VAR
END_PROGRAM",
        Problem::TemporalLiteralNotExact,
        "TOD#10:00:00.0009"
    );

    rule_ok!(
        apply_when_time_of_day_has_whole_milliseconds_then_ok,
        "
PROGRAM main
VAR
    t : TOD := TOD#10:00:00.250;
END_VAR
END_PROGRAM"
    );

    rule_err_at!(
        apply_when_long_date_and_time_has_fraction_of_second_then_not_exact,
        "
PROGRAM main
VAR
    d : LDT := LDT#2024-01-02-10:00:00.5;
END_VAR
END_PROGRAM",
        Problem::TemporalLiteralNotExact,
        "LDT#2024-01-02-10:00:00.5",
        edition3_options()
    );

    // The literal is checked wherever it is written, not only as an
    // initial value.
    rule_err_at!(
        apply_when_inexact_duration_in_expression_then_not_exact,
        "
PROGRAM main
VAR
    t : TIME;
END_VAR
    t := t + T#0.5ms;
END_PROGRAM",
        Problem::TemporalLiteralNotExact,
        "T#0.5ms"
    );

    // --- `us` and `ns` parts (REQ-TL-014), which Edition 3 enables ---

    rule_err_at!(
        apply_when_time_has_microseconds_finer_than_millisecond_then_not_exact,
        "
PROGRAM main
VAR
    t : TIME := T#1ms500us;
END_VAR
END_PROGRAM",
        Problem::TemporalLiteralNotExact,
        "T#1ms500us",
        edition3_options()
    );

    rule_ok!(
        apply_when_time_microseconds_come_to_whole_milliseconds_then_ok,
        "
PROGRAM main
VAR
    t : TIME := T#999us1000ns;
END_VAR
END_PROGRAM",
        edition3_options()
    );

    rule_ok!(
        apply_when_ltime_has_microseconds_and_nanoseconds_then_ok,
        "
PROGRAM main
VAR
    t : LTIME := LTIME#1000D15H23M12S34MS2US44NS;
END_VAR
END_PROGRAM",
        edition3_options()
    );
}

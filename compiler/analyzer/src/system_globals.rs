//! The globals the compiler provides: the uptime, and the time of day.
//!
//! The `__` prefix marks a name only the compiler can provide (see
//! `specs/design/compatibility-libraries.md`, *Non-Goals*). Every place that
//! seeds, types, lays out or guards these names reads this one table, so a
//! new reserved global is added here and nowhere else.

use ironplc_base_sets::{BaseSet, SystemGlobals};
use ironplc_parser::options::CompilerOptions;

/// A compiler-provided global: what it is in the execution model, its name,
/// the name of its type and the flag that declares it.
pub struct SystemGlobal {
    pub kind: ironplc_ir::execution::SystemGlobal,
    pub name: &'static str,
    pub type_name: &'static str,
    pub flag: &'static str,
}

/// Every implicit global, in variable-table order: the VM writes them in the
/// first slots, so codegen lays them out first.
pub const SYSTEM_GLOBALS: [SystemGlobal; 3] = [
    SystemGlobal {
        kind: ironplc_ir::execution::SystemGlobal::UpTime,
        name: "__SYSTEM_UP_TIME",
        type_name: "TIME",
        flag: "--allow-system-uptime-global",
    },
    SystemGlobal {
        kind: ironplc_ir::execution::SystemGlobal::UpLTime,
        name: "__SYSTEM_UP_LTIME",
        type_name: "LTIME",
        flag: "--allow-system-uptime-global",
    },
    SystemGlobal {
        kind: ironplc_ir::execution::SystemGlobal::TimeOfDay,
        name: "__SYSTEM_TIME_OF_DAY",
        type_name: "TIME_OF_DAY",
        flag: "--allow-system-time-of-day-global",
    },
];

/// The implicit globals a compilation with `options` has: those a flag
/// allows, and those the selected base set's ST sources read. The base set is
/// asked too because `--base-set` selects one under any dialect, and its
/// sources must compile there.
pub fn system_globals(options: &CompilerOptions) -> impl Iterator<Item = &'static SystemGlobal> {
    // A base set that does not parse fails the compilation where the standard
    // names are declared (`base_set::standard_environments`).
    let base_set = BaseSet::bundled(options.base_set).ok();
    let needs = |globals| {
        base_set
            .as_ref()
            .is_some_and(|base_set| base_set.system_globals().contains(&globals))
    };
    let uptime = options.allow_system_uptime_global || needs(SystemGlobals::Uptime);
    let time_of_day = options.allow_system_time_of_day_global || needs(SystemGlobals::TimeOfDay);
    SYSTEM_GLOBALS.iter().filter(move |global| {
        use ironplc_ir::execution::SystemGlobal as Kind;
        match global.kind {
            Kind::UpTime | Kind::UpLTime => uptime,
            Kind::TimeOfDay => time_of_day,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironplc_parser::options::{BaseSetName, Dialect};
    use rstest::rstest;

    const UPTIME: [&str; 2] = ["__SYSTEM_UP_TIME", "__SYSTEM_UP_LTIME"];
    const TIME_OF_DAY: &str = "__SYSTEM_TIME_OF_DAY";

    fn names(options: &CompilerOptions) -> Vec<&'static str> {
        system_globals(options).map(|global| global.name).collect()
    }

    /// Under every dialect a compilation has the globals its base set names,
    /// and each flag adds its own.
    #[spec_test_macro::spec_test(REQ_BSD_analyzer_026)]
    #[rstest]
    #[case::iec_ed2(BaseSetName::Iec61131_3Ed2, &[])]
    #[case::iec_ed3(BaseSetName::Iec61131_3Ed3, &[])]
    #[case::codesys(BaseSetName::Codesys, &UPTIME)]
    #[case::twincat(BaseSetName::TwinCat, &UPTIME)]
    #[case::rusty(BaseSetName::Rusty, &[TIME_OF_DAY])]
    fn system_globals_when_base_set_and_flags_then_globals_of_both(
        #[case] base_set: BaseSetName,
        #[case] of_base_set: &[&str],
    ) {
        for dialect in Dialect::ALL {
            let no_flags = CompilerOptions {
                base_set,
                allow_system_uptime_global: false,
                allow_system_time_of_day_global: false,
                ..CompilerOptions::from_dialect(*dialect)
            };
            assert_eq!(names(&no_flags), of_base_set, "{dialect}");

            let uptime = names(&CompilerOptions {
                allow_system_uptime_global: true,
                ..no_flags
            });
            assert!(uptime.starts_with(&UPTIME), "{dialect}: {uptime:?}");
            assert_eq!(
                uptime.contains(&TIME_OF_DAY),
                of_base_set.contains(&TIME_OF_DAY),
                "{dialect}"
            );

            let time_of_day = names(&CompilerOptions {
                allow_system_time_of_day_global: true,
                ..no_flags
            });
            assert!(time_of_day.ends_with(&[TIME_OF_DAY]), "{dialect}");
            assert_eq!(
                time_of_day.contains(&UPTIME[0]),
                of_base_set.contains(&UPTIME[0]),
                "{dialect}"
            );
        }
    }
}

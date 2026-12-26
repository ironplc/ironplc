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

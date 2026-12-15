//! Resolving a variable by name, and reading or writing its value.
//!
//! The VM backend reads and writes through `ironplc-vm-variables`, the API
//! every IronPLC surface reads and writes a variable's value with
//! (`specs/design/vm-variable-access.md`, "One path for values"). Nothing
//! here knows how the VM stores a value: this module only converts between
//! the API's values and the [`Value`] a test compares.

use ironplc_container::{Container, VarIndex};
use ironplc_vm::{VariableView, VmRunning};
use ironplc_vm_variables::{self as api, ValueType, Variable};

use super::backend::Declared;
use super::value::Value;

/// The program and global variables of a compiled container.
///
/// A name resolves through the container's debug section, as the debugger,
/// `--dump-vars` and every other surface resolve it. No test code holds a
/// copy of the variable layout.
pub(super) struct Variables {
    api: api::Variables,
}

impl Variables {
    pub(super) fn of(container: &Container) -> Self {
        Variables {
            api: api::Variables::new(container)
                .expect("the compiled container has a debug section"),
        }
    }

    /// The program or global variable called `name`, matched without regard
    /// to case as IEC identifiers are. A function's locals are not candidates.
    fn variable(&self, name: &str) -> Variable {
        self.api.find(name).unwrap_or_else(|_| {
            let declared: Vec<&str> = self.api.iter().map(Variable::name).collect();
            panic!(
                "the program declares no variable `{name}`; it declares {}",
                declared.join(", ")
            )
        })
    }

    /// The names of the program and global variables a test reads by name,
    /// in the order the debug section lists them: every one the API reads.
    /// A structure, an array or a function block instance is read through a
    /// path into it, and a reference is not a value.
    pub(super) fn names(&self) -> Vec<String> {
        self.api
            .iter()
            .filter(|variable| variable.value_type().is_some())
            .map(|variable| variable.name().to_string())
            .collect()
    }

    /// The declared type of the program or global variable `name`.
    pub(super) fn declared(&self, name: &str) -> Declared {
        let variable = self.variable(name);
        Declared {
            value_type: variable.value_type(),
            described: describe(&variable),
        }
    }

    /// The value the variable `name` holds in `vm`.
    pub(super) fn read(&self, name: &str, vm: &impl VariableView) -> Value {
        let variable = self.variable(name);
        let value = variable
            .read(vm)
            .unwrap_or_else(|error| panic!("reading `{name}` {}: {error}", describe(&variable)));
        from_api(value)
    }

    /// Writes `value` to the variable `name` of `vm`. Fails the test when
    /// the variable cannot be written or its declared type cannot hold
    /// `value`.
    pub(super) fn write(&self, name: &str, vm: &mut VmRunning<'_>, value: &Value) {
        let variable = self.variable(name);
        let value = to_api(value, variable.value_type());
        variable
            .write(vm, &value)
            .unwrap_or_else(|error| panic!("writing `{name}` {}: {error}", describe(&variable)));
    }
}

/// The variable as a message about it names it.
fn describe(variable: &Variable) -> String {
    format!("({})", variable.type_name())
}

/// The value a test compares for the API's `value`.
fn from_api(value: api::Value) -> Value {
    match value {
        api::Value::Bool(b) => Value::Bool(b),
        api::Value::Int(i) => Value::Int(i),
        api::Value::Bits(bits) => Value::Int(bits.into()),
        api::Value::Real(r) => Value::Real(r),
        api::Value::Duration(nanoseconds) => {
            Value::Duration(time::Duration::nanoseconds_i128(nanoseconds))
        }
        api::Value::Date(date) => Value::Date(date),
        api::Value::TimeOfDay(time) => Value::TimeOfDay(time),
        api::Value::DateAndTime(both) => Value::DateAndTime(both),
        api::Value::String(text) => Value::Str(text),
        api::Value::Enumerated(member) => Value::Enumerated(member),
        other => panic!("the harness does not compare {other:?}"),
    }
}

/// The API's value for `value`, written to a variable of type `value_type`.
///
/// A test writes a bit string as an integer, and a `BOOL` as the integer 1 or
/// 0 as `INT_TO_BOOL` converts them (REQ-OBS-codegen-045). Any other value is
/// passed as it is, and the API refuses what the type cannot hold.
fn to_api(value: &Value, value_type: Option<ValueType>) -> api::Value {
    match (value_type, value) {
        (Some(ValueType::Bool), Value::Int(i @ (0 | 1))) => api::Value::Bool(*i == 1),
        (
            Some(ValueType::Byte | ValueType::Word | ValueType::Dword | ValueType::Lword),
            Value::Int(i),
        ) => match u64::try_from(*i) {
            Ok(bits) => api::Value::Bits(bits),
            Err(_) => api::Value::Int(*i),
        },
        (_, Value::Bool(b)) => api::Value::Bool(*b),
        (_, Value::Int(i)) => api::Value::Int(*i),
        (_, Value::Real(r)) => api::Value::Real(*r),
        (_, Value::Duration(d)) => api::Value::Duration(d.whole_nanoseconds()),
        (_, Value::Date(date)) => api::Value::Date(*date),
        (_, Value::TimeOfDay(time)) => api::Value::TimeOfDay(*time),
        (_, Value::DateAndTime(both)) => api::Value::DateAndTime(*both),
        (_, Value::Str(text)) => api::Value::String(text.clone()),
        (_, Value::Enumerated(member)) => api::Value::Enumerated(member.clone()),
    }
}

/// The slot the VM holds the program or global variable `name` in, for the
/// tests whose subject is the VM or the layout. Every other test reads by
/// name and never sees a slot.
pub fn vm_var_index(container: &Container, name: &str) -> VarIndex {
    let debug = container
        .debug_section
        .as_ref()
        .expect("the compiled container has a debug section");
    debug
        .program_variable(name)
        .unwrap_or_else(|| panic!("the program declares no variable `{name}`"))
        .var_index
}

//! The variables an OIP module lists, where each sits in the I/O image, and
//! what the manifest says of each.
//!
//! The variables come from `ironplc-vm-variables`, so every name the module
//! looks up is one `Variables::find` accepts. The compiler's lowered program
//! adds what the container does not record: the program instance's name and
//! each variable's direct address (`specs/design/oip-controller-module.md`
//! §4.2).

use ironplc_container::Container;
use ironplc_ir::execution::InstanceOf;
use ironplc_ir::lowered::{AddressArea, DirectAddress, Owner, Program};
use ironplc_oip_module::encoding::Encoding;
use ironplc_oip_module::payload::Scope;
use ironplc_oip_module::IMAGE_SIZE;
use ironplc_vm_variables::{VarSection, Variables};

/// Which way OIP moves a variable's value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    /// OIP writes it before each scan.
    In,
    /// OIP reads it after each scan.
    Out,
}

impl Dir {
    /// The manifest's spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            Dir::In => "in",
            Dir::Out => "out",
        }
    }
}

/// A variable the module lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedVariable {
    /// The manifest's name: `Instance.Variable`, or a global's own name.
    pub manifest_name: String,
    /// Where it is declared, which says how the module finds it.
    pub scope: Scope,
    /// Its own name, which `Variables::find_in` (in its instance) or
    /// `Variables::find` (a global) accepts.
    pub name: String,
    /// The offset of its bytes from the start of the I/O image.
    pub offset: u32,
    pub encoding: Encoding,
    pub dir: Option<Dir>,
    /// The direct address as IEC 61131-3 writes it.
    pub address: Option<String>,
    /// Whether only the program may write it.
    pub constant: bool,
}

/// The program instance a module runs, and the variables it lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listing {
    /// The name of each program instance, by its position in the task table.
    pub instances: Vec<String>,
    pub variables: Vec<ListedVariable>,
}

/// Why the program's variables cannot be listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListingError {
    /// The container has no debug section to find variables in.
    NoDebugSection,
    /// The variables do not fit in the I/O image; `needed` is the number of
    /// bytes they take.
    ImageTooSmall { needed: usize },
    /// The task table holds more program instances than the compiler's
    /// model, so some instance has no name. A compiler defect.
    InstanceMismatch { task_table: usize, model: usize },
    /// A string variable whose `length` in OIP's encoding would pass the
    /// 32,767 OIP takes.
    StringTooLong { name: String },
}

/// Lists the variables of `container`, which the compiler built from
/// `program`: each program instance's variables, instance by instance in
/// task-table order, then the globals (REQ-OIP-oip-020).
pub fn list(program: &Program, container: &Container) -> Result<Listing, ListingError> {
    let variables = Variables::new(container).map_err(|_| ListingError::NoDebugSection)?;
    let model_names = instance_names(program);
    let count = container.task_table.programs.len();
    if count > model_names.len() {
        return Err(ListingError::InstanceMismatch {
            task_table: count,
            model: model_names.len(),
        });
    }
    // The instance at position `p` of the task table is the model's `p`-th
    // (REQ-OIP-oip-015).
    let instances: Vec<String> = model_names.into_iter().take(count).collect();

    let mut scoped = Vec::new();
    for (position, instance) in instances.iter().enumerate() {
        let scope = Scope::Instance(u16::try_from(position).map_err(|_| {
            ListingError::InstanceMismatch {
                task_table: count,
                model: count,
            }
        })?);
        let fields = instance_fields(program, position);
        for variable in variables.iter_in(position) {
            let location = fields
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(variable.name()))
                .and_then(|(_, location)| location.clone());
            scoped.push((
                scope,
                format!("{instance}.{}", variable.name()),
                location,
                variable,
            ));
        }
    }
    for variable in variables
        .iter()
        .filter(|v| v.section() == Some(VarSection::Global))
    {
        scoped.push((
            Scope::Global,
            variable.name().to_string(),
            global_location(program, variable.name()),
            variable,
        ));
    }

    let mut listed = Vec::new();
    let mut end = 0usize;
    for (scope, manifest_name, location, variable) in scoped {
        let encoding = match variable.value_type().as_ref().map(Encoding::for_value_type) {
            Some(Ok(Some(encoding))) => encoding,
            Some(Err(_)) => {
                return Err(ListingError::StringTooLong {
                    name: manifest_name,
                })
            }
            _ => continue,
        };
        let align = encoding.alignment();
        let offset = end.div_ceil(align) * align;
        end = offset + encoding.size();

        listed.push(ListedVariable {
            manifest_name,
            scope,
            name: variable.name().to_string(),
            offset: u32::try_from(offset).unwrap_or(u32::MAX),
            encoding,
            dir: dir(variable.section(), location.as_ref()),
            address: location.as_ref().map(ToString::to_string),
            constant: !variable.is_writable(),
        });
    }
    if end > IMAGE_SIZE {
        return Err(ListingError::ImageTooSmall { needed: end });
    }
    Ok(Listing {
        instances,
        variables: listed,
    })
}

/// The direction of a variable declared in `section` at `location`
/// (REQ-OIP-oip-024). The location decides first: it is where the
/// simulator wires the variable.
fn dir(section: Option<VarSection>, location: Option<&DirectAddress>) -> Option<Dir> {
    match location.map(|l| l.area) {
        Some(AddressArea::Input) => Some(Dir::In),
        Some(AddressArea::Output) => Some(Dir::Out),
        Some(AddressArea::Memory) => None,
        None => match section {
            Some(VarSection::Input) => Some(Dir::In),
            Some(VarSection::Output) => Some(Dir::Out),
            _ => None,
        },
    }
}

/// The name of each program instance, in the model's order. An implicit
/// instance, which a program without a configuration runs as, is named
/// after its program.
pub fn instance_names(program: &Program) -> Vec<String> {
    let model = program.execution();
    model
        .instances()
        .map(|instance| match (&instance.name, &instance.program) {
            (Some(name), _) => name.to_string(),
            (None, InstanceOf::Program(id)) => model
                .program(*id)
                .map(|p| p.name.to_string())
                .unwrap_or_default(),
            (None, InstanceOf::Unresolved(type_name)) => type_name.to_string(),
        })
        .collect()
}

/// The name and direct address of each field of the program instance at
/// `position`: a program's variables are fields of its instance.
fn instance_fields(program: &Program, position: usize) -> Vec<(String, Option<DirectAddress>)> {
    let Some(instance) = program.bindings().instance(position) else {
        return Vec::new();
    };
    let Some(variable) = program.variables().get(instance) else {
        return Vec::new();
    };
    program
        .types()
        .fields(variable.ty())
        .unwrap_or_default()
        .iter()
        .map(|field| (field.name.to_string(), field.location.clone()))
        .collect()
}

/// The direct address of the global called `name`, if it has one.
fn global_location(program: &Program, name: &str) -> Option<DirectAddress> {
    program
        .variables()
        .iter()
        .find(|(_, v)| {
            v.owner() == Owner::Global && v.name().to_string().eq_ignore_ascii_case(name)
        })
        .and_then(|(_, v)| v.location().cloned())
}

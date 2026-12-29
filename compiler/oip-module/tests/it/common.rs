//! Compiling a program into a payload, and an image the tests can look at.

use ironplc_codegen::EmptyLookup;
use ironplc_dsl::core::FileId;
use ironplc_oip_module::controller::{Controller, Fault, Image};
use ironplc_oip_module::encoding::Encoding;
use ironplc_oip_module::payload::{ImageVariable, Payload, Scope};

thread_local! {
    /// The budget the next payload carries; the default unless a test sets
    /// another with [`with_fuel`].
    static FUEL: std::cell::Cell<u64> =
        const { std::cell::Cell::new(ironplc_oip_module::DEFAULT_FUEL_PER_SCAN) };
}

fn fuel_per_scan() -> u64 {
    FUEL.with(std::cell::Cell::get)
}

/// Runs `test` with payloads that carry `fuel` as their budget.
pub fn with_fuel<T>(fuel: u64, test: impl FnOnce() -> T) -> T {
    FUEL.with(|f| f.set(fuel));
    let result = test();
    FUEL.with(|f| f.set(ironplc_oip_module::DEFAULT_FUEL_PER_SCAN));
    result
}
use ironplc_parser::options::CompilerOptions;
use ironplc_project::MemoryBackedProject;
use ironplc_vm_variables::{Value, VarSection, Variables};

/// An image in host memory.
pub struct VecImage(pub Vec<u8>);

impl Image for VecImage {
    fn load(&self, offset: usize, out: &mut [u8]) {
        out.copy_from_slice(&self.0[offset..offset + out.len()]);
    }

    fn store(&mut self, offset: usize, bytes: &[u8]) {
        self.0[offset..offset + bytes.len()].copy_from_slice(bytes);
    }
}

/// A program started for OIP, with its image and the layout of the image.
pub struct Started {
    pub controller: Controller,
    pub image: VecImage,
    pub variables: Vec<ImageVariable>,
}

impl Started {
    fn variable(&self, name: &str) -> &ImageVariable {
        self.variables
            .iter()
            .find(|v| v.name.eq_ignore_ascii_case(name))
            .unwrap_or_else(|| panic!("{name} is not in the image"))
    }

    /// The value the image holds for `name`.
    pub fn get(&self, name: &str) -> Value {
        let v = self.variable(name);
        let at = v.offset as usize;
        v.encoding.decode(&self.image.0[at..]).unwrap()
    }

    /// Stores `value` in the image for `name`, as OIP writes an input.
    pub fn set(&mut self, name: &str, value: Value) {
        let v = self.variable(name).clone();
        let at = v.offset as usize;
        v.encoding.encode(&value, &mut self.image.0[at..]).unwrap();
    }

    /// Stores raw bytes in the image for `name`.
    pub fn set_bytes(&mut self, name: &str, bytes: &[u8]) {
        let at = self.variable(name).offset as usize;
        self.image.0[at..at + bytes.len()].copy_from_slice(bytes);
    }

    pub fn run(&mut self, task: i32, now_ns: i64) -> Result<(), Fault> {
        self.controller.run_task(task, now_ns, &mut self.image)
    }
}

/// Compiles `source` into a payload that lists every elementary variable,
/// each aligned to its size in declaration order.
pub fn payload(source: &str) -> (Vec<u8>, Vec<ImageVariable>) {
    payload_with(source, CompilerOptions::default())
}

/// [`payload`], compiled with `options`.
pub fn payload_with(source: &str, options: CompilerOptions) -> (Vec<u8>, Vec<ImageVariable>) {
    let mut project = MemoryBackedProject::new(options);
    project.add_source(FileId::from_string("main.st"), source.to_owned());
    let output = ironplc_project::compile(&mut project, &EmptyLookup, Vec::new());
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let container = output.container.unwrap();
    let mut container_bytes = Vec::new();
    container.write_to(&mut container_bytes).unwrap();

    // Each instance's program variables, then the globals, as the manifest
    // writer lists them.
    let all = Variables::new(&container).unwrap();
    let instances = container.task_table.programs.len();
    let scoped = (0..instances)
        .flat_map(|p| all.iter_in(p).map(move |v| (Scope::Instance(p as u16), v)))
        .chain(
            all.iter()
                .filter(|v| v.section() == Some(VarSection::Global))
                .map(|v| (Scope::Global, v)),
        );
    let mut variables = Vec::new();
    let mut end = 0usize;
    for (scope, v) in scoped {
        let Some(encoding) = v
            .value_type()
            .as_ref()
            .and_then(|t| Encoding::for_value_type(t).unwrap())
        else {
            continue;
        };
        let align = encoding.alignment();
        let offset = end.div_ceil(align) * align;
        end = offset + encoding.size();
        variables.push(ImageVariable {
            scope,
            name: v.name().to_string(),
            offset: offset as u32,
            encoding,
        });
    }
    let payload = Payload {
        fuel_per_scan: fuel_per_scan(),
        container: container_bytes,
        variables: variables.clone(),
    };
    (payload.encode().unwrap(), variables)
}

/// Compiles and starts `source`.
pub fn start(source: &str) -> Started {
    try_start(source).unwrap()
}

/// Compiles `source` with `options` and starts it.
pub fn start_with(source: &str, options: CompilerOptions) -> Started {
    let (bytes, variables) = payload_with(source, options);
    let mut image = VecImage(vec![0; 4096]);
    let controller = Controller::start(&bytes, &mut image).unwrap();
    Started {
        controller,
        image,
        variables,
    }
}

/// Compiles `source` and starts it, or returns the fault starting raised.
pub fn try_start(source: &str) -> Result<Started, Fault> {
    let (bytes, variables) = payload(source);
    let mut image = VecImage(vec![0; 4096]);
    let controller = Controller::start(&bytes, &mut image)?;
    Ok(Started {
        controller,
        image,
        variables,
    })
}

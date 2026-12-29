use std::{
    env,
    error::Error,
    fs::{self, File},
    io::Write,
    path::PathBuf,
    process,
};

struct VCodeDef {
    code: String,
    name: String,
    /// Pattern fragment used after the variant name in generated match arms:
    /// `""` for unit variants, `"(..)"` for tuple variants, `" { .. }"` for
    /// struct variants. Source: the `VariantShape` column of
    /// `resources/problem-codes.csv` (`none` / `tuple` / `struct`).
    pattern: &'static str,
}

fn generate_trap_codes() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=resources/problem-codes.csv");

    let mut src_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    src_path.push("resources");
    src_path.push("problem-codes.csv");

    let src = fs::read_to_string(src_path).expect("Unable to read 'problem-codes.csv'");
    let src = src.as_bytes();

    let mut defs = vec![];
    let mut rdr = csv::Reader::from_reader(src);
    for result in rdr.records() {
        let record = result?;
        let code = record
            .get(0)
            .ok_or_else(|| format!("Record {record:?} is not valid at column 0"))?
            .to_string();
        let name = record
            .get(1)
            .ok_or_else(|| format!("Record {record:?} is not valid at column 1"))?
            .to_string();
        let variant_shape = record
            .get(3)
            .ok_or_else(|| format!("Record {record:?} is not valid at column 3"))?;
        let pattern = match variant_shape {
            "none" => "",
            "tuple" => "(..)",
            "struct" => " { .. }",
            other => {
                return Err(format!(
                    "Record {record:?} has unrecognized VariantShape {other:?} \
                     (expected 'none', 'tuple', or 'struct')",
                )
                .into());
            }
        };
        defs.push(VCodeDef {
            code,
            name,
            pattern,
        });
    }

    let out_path = PathBuf::from(env::var("OUT_DIR")?).join("trap_codes.rs");
    let mut out = File::create(out_path)?;

    out.write_all(b"impl Trap {\n")?;

    // Generate v_code()
    out.write_all(b"    /// Returns the V-code string for this trap (e.g., \"V4001\").\n")?;
    out.write_all(b"    ///\n")?;
    out.write_all(
        b"    /// V4xxx codes are runtime execution errors caused by the user's program.\n",
    )?;
    out.write_all(
        b"    /// V9xxx codes are internal VM errors indicating a compiler or VM bug.\n",
    )?;
    out.write_all(b"    pub fn v_code(&self) -> &'static str {\n")?;
    out.write_all(b"        match self {\n")?;
    for def in &defs {
        out.write_all(
            format!(
                "            Trap::{}{} => \"{}\",\n",
                def.name, def.pattern, def.code,
            )
            .as_bytes(),
        )?;
    }
    out.write_all(b"        }\n")?;
    out.write_all(b"    }\n\n")?;

    // Generate exit_code()
    out.write_all(b"    /// Returns the process exit code for this trap's category.\n")?;
    out.write_all(b"    ///\n")?;
    out.write_all(b"    /// - 1: Runtime execution error (user's program faulted)\n")?;
    out.write_all(b"    /// - 3: Internal VM error (compiler or VM bug)\n")?;
    out.write_all(b"    pub fn exit_code(&self) -> u8 {\n")?;
    out.write_all(b"        match self {\n")?;
    for def in &defs {
        let exit_code = if def.code.starts_with("V4") {
            1
        } else if def.code.starts_with("V9") {
            3
        } else {
            panic!("Unexpected V-code prefix for trap: {}", def.code);
        };
        out.write_all(
            format!(
                "            Trap::{}{} => {exit_code},\n",
                def.name, def.pattern,
            )
            .as_bytes(),
        )?;
    }
    out.write_all(b"        }\n")?;
    out.write_all(b"    }\n")?;

    out.write_all(b"}\n")?;
    out.flush()?;

    Ok(())
}

fn main() {
    if let Err(err) = generate_trap_codes() {
        eprintln!("problem generating trap_codes.rs: {err}");
        process::exit(1);
    }
    ironplc_spec_requirements_gen::generate(&[
        "runtime-execution-model.md",
        // The container format (`REQ-CF-vm-*`): the check of the object
        // table when a container is loaded.
        "bytecode-container-format.md",
        // Pointers and the bytes of a value (`REQ-PMM-vm-*`): the check of
        // every access through a reference.
        "pointer-memory-model.md",
        // Behavior policies (`REQ-BP-vm-*`): the STRING_TO_<numeric> scan
        // and failure semantics.
        "behavior-policies.md",
        // Counter widths (`REQ-CW-vm-*`): each width counts in its own type.
        "counter-widths.md",
        // Value-level variable access (`REQ-VA-vm-*`): storing a string from
        // outside the program.
        "vm-variable-access.md",
        // Advancing to a host-given time (`REQ-AT-vm-*`).
        "vm-advance-to.md",
        // Running one task at a host-given time (`REQ-RTK-vm-*`): the task
        // listing and `VmRunning::run_task`.
        "vm-run-task.md",
        // Fuel (`REQ-FU-vm-*`): the host's deterministic limit on how long a
        // program runs.
        "vm-instruction-budget.md",
        // Bit shift operands (`REQ-BS-vm-*`): the right shift of a signed
        // integer.
        "bit-shift-operands.md",
    ]);
}

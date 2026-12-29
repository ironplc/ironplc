// Worker message contracts and shared data shapes for the playground.
//
// The browser thread (app.ts) sends WorkerRequest values to worker.ts, which
// dispatches into the WASM crate and posts back WorkerResponse. The WASM crate
// returns JSON strings that app.ts parses into RunResult / LoadResult.

// What the compile runs with: a JSON object holding the profile, the base set
// and the activated libraries' names, as `{"profile": "twincat", "base_set":
// "", "libraries": ["Tc2_Standard"]}`, or a bare dialect name. "" uses the
// playground default. The authoritative lists of profiles and base sets come
// from the WASM `profiles()` and `base_sets()` exports (see PickerOption), so
// no enumeration is duplicated here — this alias just documents the contract.
export type Selection = string;

// One selectable entry of a picker, produced by the WASM `profiles()` and
// `base_sets()` exports and used to build the pickers so they never drift from
// the compiler.
export interface PickerOption {
  value: string;
  label: string;
  is_default: boolean;
}

// A JSON array of plain-text compatibility-library sources to activate — the
// served `.st` files the browser fetched. Omitted (or "") activates none.
export type Libraries = string;

export interface CompileRequest {
  id: number;
  command: "compile";
  source: string;
  selection?: Selection;
  allows?: string;
  libraries?: Libraries;
}

export interface RunRequest {
  id: number;
  command: "run";
  bytecodeBase64: string;
  scans: number;
}

export interface RunSourceRequest {
  id: number;
  command: "run_source";
  source: string;
  scans: number;
  selection?: Selection;
  allows?: string;
  libraries?: Libraries;
}

export interface LoadProgramRequest {
  id: number;
  command: "load_program";
  source: string;
  cycleTimeUs: number;
  selection?: Selection;
  allows?: string;
  libraries?: Libraries;
}

export interface StepRequest {
  id: number;
  command: "step";
  scans: number;
}

export interface ResetRequest {
  id: number;
  command: "reset";
}

export type WorkerRequest =
  | CompileRequest
  | RunRequest
  | RunSourceRequest
  | LoadProgramRequest
  | StepRequest
  | ResetRequest;

export interface ReadyMessage {
  type: "ready";
  version: string;
  profiles: PickerOption[];
  baseSets: PickerOption[];
  // Problem-code prefix ("P", "V", ...) to the reference-site section that
  // documents that family, from the WASM `doc_sections()` export. The front end
  // builds "learn more" links from this rather than testing code prefixes
  // itself, so the mapping lives only in the compiler.
  docSections: Record<string, string>;
}

export interface ErrorMessage {
  id?: number;
  type: "error";
  error: string;
}

export interface ResultMessage {
  id: number;
  type: "result";
  json: string;
  // Milliseconds the worker spent in the WASM call that produced `json`,
  // measured inside the worker. Unlike a round trip timed on the browser
  // thread, it excludes message passing and any time the browser thread spent
  // on other work (rendering, garbage collection) before reading the reply.
  execMs: number;
}

export type WorkerResponse = ReadyMessage | ErrorMessage | ResultMessage;

export interface Variable {
  index: number;
  name?: string;
  type_name: string;
  value: string;
  valid?: boolean;
}

export interface Diagnostic {
  code: string;
  message: string;
  label?: string;
  /** Guidance on how to resolve the problem (e.g. "use `(* *)` comments"). */
  help?: string[];
  start_line: number;
  start_column: number;
  /** Compiler source file that produced the diagnostic (P9999/P9998 family). */
  compiler_file?: string;
  /** Compiler source line paired with `compiler_file`. */
  compiler_line?: number;
}

export interface RunResultOk {
  ok: true;
  total_scans: number;
  variables: Variable[];
}

/**
 * A structured runtime error. Shares its `message`/`code` shape with
 * {@link Diagnostic} so the front end can render runtime failures and compiler
 * diagnostics through a single path.
 */
export interface RunError {
  message: string;
  /**
   * The error's stable code — a faulting trap's v-code (e.g. "V4001"), or
   * "P9998" for a host illegal state. Absent only on legacy payloads.
   */
  code?: string;
  /**
   * For a P9998 host illegal state, the WASM host file/line where it was
   * detected — the same contract a P9xxx {@link Diagnostic} carries. Absent for
   * VM traps.
   */
  compiler_file?: string;
  /** Host source line paired with `compiler_file`. */
  compiler_line?: number;
}

export interface RunResultErr {
  ok: false;
  diagnostics?: Diagnostic[];
  error?: RunError;
  variables?: Variable[];
}

export type RunResult = RunResultOk | RunResultErr;

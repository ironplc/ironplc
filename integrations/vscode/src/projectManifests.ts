// The TwinCAT project files the extension knows about.
//
// Kept free of any `vscode` import so it can be unit-tested directly.

/**
 * The languages contributed for the project files a user opens: a solution
 * (`.sln`) and a PLC project (`.plcproj`).
 *
 * They exist so that opening such a file starts IronPLC, which then loads the
 * project the file names. They hold no Structured Text, so nothing that
 * applies to source files (debugging, for example) applies to them.
 *
 * A solution is not specific to TwinCAT, so its language has the plain name
 * `sln`: another extension that contributes the same name shares it.
 */
export const MANIFEST_LANGUAGE_IDS: readonly string[] = ['sln', 'twincat-plcproj'];

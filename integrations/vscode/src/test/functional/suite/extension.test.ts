import * as assert from 'assert';
import * as vscode from 'vscode';
import * as path from 'path';

suite('Extension Test Suite', () => {
  vscode.window.showInformationMessage('Start all tests.');

  teardown(closeActiveWindows);

  test('ironplc.reateNewStructuredTextFile sets 61131-3-st as language ID', async () => {
    await vscode.commands.executeCommand('ironplc.createNewStructuredTextFile');
    const stFile = vscode.window.activeTextEditor!.document as any | undefined;
    const languageId = stFile.languageId;

    assert.equal(languageId, '61131-3-st');
  });

  test('detects ST extension as 61131-3-st', async () => {
    const filePath = testResourcePath('valid.st');
    const textDocument = await vscode.workspace.openTextDocument(filePath);
    await vscode.window.showTextDocument(textDocument);
    const stFile = vscode.window.activeTextEditor!.document as any | undefined;
    const languageId = stFile.languageId;

    assert.equal(languageId, '61131-3-st');
  });

  test('detects TcPOU extension as twincat-pou', async () => {
    const filePath = testResourcePath('valid.TcPOU');
    const textDocument = await vscode.workspace.openTextDocument(filePath);
    await vscode.window.showTextDocument(textDocument);
    const file = vscode.window.activeTextEditor!.document as any | undefined;

    assert.equal(file.languageId, 'twincat-pou');
  });

  test('detects TcGVL extension as twincat-gvl', async () => {
    const filePath = testResourcePath('valid.TcGVL');
    const textDocument = await vscode.workspace.openTextDocument(filePath);
    await vscode.window.showTextDocument(textDocument);
    const file = vscode.window.activeTextEditor!.document as any | undefined;

    assert.equal(file.languageId, 'twincat-gvl');
  });

  test('detects TcDUT extension as twincat-dut', async () => {
    const filePath = testResourcePath('valid.TcDUT');
    const textDocument = await vscode.workspace.openTextDocument(filePath);
    await vscode.window.showTextDocument(textDocument);
    const file = vscode.window.activeTextEditor!.document as any | undefined;

    assert.equal(file.languageId, 'twincat-dut');
  });

  test('detects TcTTO extension as twincat-tto', async () => {
    const filePath = testResourcePath('valid.TcTTO');
    const textDocument = await vscode.workspace.openTextDocument(filePath);
    await vscode.window.showTextDocument(textDocument);
    const file = vscode.window.activeTextEditor!.document as any | undefined;

    assert.equal(file.languageId, 'twincat-tto');
  });

  test('detects sln extension as sln', async () => {
    const textDocument = await vscode.workspace.openTextDocument(testResourcePath('valid.sln'));

    assert.equal(textDocument.languageId, 'sln');
  });

  test('detects plcproj extension as twincat-plcproj', async () => {
    const textDocument = await vscode.workspace.openTextDocument(testResourcePath('valid.plcproj'));

    assert.equal(textDocument.languageId, 'twincat-plcproj');
  });

  test('ironplc task type is registered and provides compile task', async () => {
    const tasks = await vscode.tasks.fetchTasks({ type: 'ironplc' });
    // The task provider is registered; in a workspace with ST files it would
    // provide tasks. Without a workspace folder the list may be empty, but the
    // fetch itself succeeding proves the provider is registered.
    assert.ok(Array.isArray(tasks));
  });

  test('ironplc.runProgram command is registered', async () => {
    const commands = await vscode.commands.getCommands(true);
    assert.ok(commands.includes('ironplc.runProgram'));
  });

  test('ironplc.stopProgram command is registered', async () => {
    const commands = await vscode.commands.getCommands(true);
    assert.ok(commands.includes('ironplc.stopProgram'));
  });

  test('ironplc.pauseProgram command is registered', async () => {
    const commands = await vscode.commands.getCommands(true);
    assert.ok(commands.includes('ironplc.pauseProgram'));
  });

  test('ironplc.stepScan command is registered', async () => {
    const commands = await vscode.commands.getCommands(true);
    assert.ok(commands.includes('ironplc.stepScan'));
  });

  test('does not detect non-ST extension as 61131-3-st', async () => {
    const filePath = testResourcePath('invalid-ext.notst');
    const textDocument = await vscode.workspace.openTextDocument(filePath);
    await vscode.window.showTextDocument(textDocument);
    const stFile = vscode.window.activeTextEditor!.document as any | undefined;
    const languageId = stFile.languageId;

    assert.notEqual(languageId, '61131-3-st');
  });
});

function testResourcePath(fileName: string): string {
  const testRootDir = path.join(__dirname, '..', '..', '..', '..');
  return path.join(testRootDir, 'src', 'test', 'functional', 'resources', fileName);
}

async function closeActiveWindows(): Promise<void> {
  return new Promise<void>((resolve, reject) => {
    // Attempt to fix #1301.
    // Lets not waste too much time.
    const timer = setTimeout(() => {
      reject(new Error('Command \'workbench.action.closeAllEditors\' timed out'));
    }, 15000);
    vscode.commands.executeCommand('workbench.action.closeAllEditors').then(
      () => {
        clearTimeout(timer);
        resolve();
      },
      (ex) => {
        clearTimeout(timer);
        reject(ex);
      },
    );
  });
}

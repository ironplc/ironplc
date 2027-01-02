import * as assert from 'assert';
import { EventEmitter, once } from 'events';
import * as vscode from 'vscode';
import { ExtensionExports } from '../../../extension';
import { VariableHistorySource } from '../../../variableHistoryRequests';

/** A program with the variable `n`. Emits `asked` with the variables whose
 *  values it is asked for. */
class FakeProgram extends EventEmitter implements VariableHistorySource {
  readonly answersWhileRunning = true;

  async variableList() {
    return { historyId: 1, capacity: 200, variables: [{ evaluateName: 'n', name: 'n', typeName: 'DINT' }] };
  }

  async variableHistory({ evaluateNames }: { evaluateNames: string[] }) {
    this.emit('asked', evaluateNames);
    return { historyId: 1, firstScan: 0, scans: [], variables: [] };
  }
}

/** Runs `command`, and returns the variables whose values the view then asks
 *  for: those with a row on screen, as the page reports them. */
async function askedAfter(command: string, program: FakeProgram): Promise<string[]> {
  const asked = once(program, 'asked');
  await vscode.commands.executeCommand(command);
  const [evaluateNames] = await asked;
  return evaluateNames;
}

suite('ironplc.variableHistory', () => {
  test('shows the program that runs, each time it is opened', async () => {
    const extension = vscode.extensions.all.find(e => e.packageJSON.publisher === 'ironplc')!;
    const { variableHistory }: ExtensionExports = await extension.activate();
    const program = new FakeProgram();
    await variableHistory.follow('main.st', program).refresh();

    assert.deepStrictEqual(await askedAfter('ironplc.showVariablesHistory', program), ['n']);
    assert.deepStrictEqual(await askedAfter('workbench.action.closePanel', program), []);
    assert.deepStrictEqual(await askedAfter('ironplc.showVariablesHistory', program), ['n']);
  }).timeout(30_000);
});

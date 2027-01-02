import * as assert from 'assert';
import * as vscode from 'vscode';
import { ExtensionExports } from '../../../extension';
import { IRONPLC_DEBUG_TYPE } from '../../../debugAdapter';
import { ViewUpdate } from '../../../variableHistoryModel';

/** What the debug adapter says in its answer to a request, if anything. */
const ANSWERS = new Map<string, unknown>([
  ['initialize', { supportsConfigurationDoneRequest: true }],
  ['threads', { threads: [{ id: 1, name: 'plc' }] }],
  ['stackTrace', { stackFrames: [], totalFrames: 0 }],
  ['ironplc/variableList', {
    historyId: 1,
    capacity: 200,
    variables: [{ evaluateName: 'n', name: 'n', typeName: 'DINT' }],
  }],
  ['ironplc/variableHistory', { historyId: 1, firstScan: 0, scans: [[0, 0]], variables: [] }],
]);

/** The event that the debug adapter sends after it answered a request. */
const EVENTS = new Map<string, { event: string; body?: unknown }>([
  ['initialize', { event: 'initialized' }],
  ['configurationDone', { event: 'stopped', body: { reason: 'entry', threadId: 1, allThreadsStopped: true } }],
]);

/** A debug adapter for a program that stops when it starts. */
class FakeDebugAdapter implements vscode.DebugAdapter {
  private readonly messages = new vscode.EventEmitter<vscode.DebugProtocolMessage>();
  readonly onDidSendMessage = this.messages.event;

  handleMessage(request: vscode.DebugProtocolMessage & { seq: number; command: string }): void {
    const { seq, command } = request;
    // eslint-disable-next-line @typescript-eslint/naming-convention
    this.messages.fire({ type: 'response', request_seq: seq, success: true, command, body: ANSWERS.get(command) });
    if (EVENTS.has(command)) {
      this.messages.fire({ type: 'event', ...EVENTS.get(command) });
    }
  }

  dispose(): void {
    this.messages.dispose();
  }
}

/** Waits until the view shows what `expected` accepts. */
async function waitForView(
  { variableHistory }: ExtensionExports,
  expected: (shown: ViewUpdate) => boolean,
): Promise<void> {
  const deadline = Date.now() + 10_000;
  let shown: ViewUpdate | undefined;
  while (Date.now() < deadline) {
    shown = variableHistory.model.everything();
    if (shown && expected(shown)) {
      return;
    }
    await new Promise(resolve => setTimeout(resolve, 20));
  }
  assert.fail(`The view shows ${JSON.stringify(shown)}`);
}

suite('debugged program', () => {
  test('is in the Variables History view until its session ends, and after', async () => {
    const extension = vscode.extensions.all.find(e => e.packageJSON.publisher === 'ironplc')!;
    const ironplc: ExtensionExports = await extension.activate();
    const factory = vscode.debug.registerDebugAdapterDescriptorFactory(IRONPLC_DEBUG_TYPE, {
      createDebugAdapterDescriptor: () => new vscode.DebugAdapterInlineImplementation(new FakeDebugAdapter()),
    });

    await vscode.debug.startDebugging(undefined, {
      type: IRONPLC_DEBUG_TYPE,
      request: 'launch',
      name: 'Debug',
      program: '/work/debugged.iplc',
    });
    await waitForView(ironplc, ({ program, state, variables }) =>
      program === 'debugged.iplc' && state === 'Paused' && variables!.length === 1);
    await vscode.debug.stopDebugging();
    await waitForView(ironplc, ({ state, variables }) => state === 'Ended' && variables!.length === 1);

    factory.dispose();
  }).timeout(30_000);
});

import * as assert from 'assert';
import * as fs from 'fs';
import * as path from 'path';
import { VariableHistoryModel, ViewUpdate } from '../../variableHistoryModel';
import {
  createVariableHistorySource,
  VariableHistory,
  VariableHistoryArguments,
  VariableHistorySource,
  VariableList,
} from '../../variableHistoryRequests';

/** Answers that the tests of the servers check that the servers give. */
const EXAMPLES = JSON.parse(fs.readFileSync(
  path.join(__dirname, '../../../../../compiler/resources/test/variable_history.json'),
  'utf-8',
)) as { variableList: VariableList; variableHistory: VariableHistory };

/** A server that runs a program with a counter `n` and a flag `on`. */
class FakeServer {
  historyId = 1;
  scan = 0;
  readonly asked: VariableHistoryArguments[] = [];
  readonly source: VariableHistorySource = createVariableHistorySource(
    async (method, params) => method === 'ironplc/variableList'
      ? this.list()
      : this.history(params as VariableHistoryArguments),
  );

  private list(): VariableList {
    return {
      historyId: this.historyId,
      capacity: 200,
      variables: [
        { evaluateName: 'n', name: 'n', typeName: 'DINT', chart: 'line' },
        { evaluateName: 'on', name: 'on', typeName: 'BOOL', chart: 'stepped' },
      ],
    };
  }

  private history(args: VariableHistoryArguments): VariableHistory {
    this.asked.push(args);
    const scans = Array.from({ length: this.scan + 1 }, (_, i): [number, number] => [i, i * 100]);
    const values = new Map([['n', String(this.scan)], ['on', 'TRUE']]);
    return {
      historyId: this.historyId,
      firstScan: 0,
      scans: scans.slice((args.after ?? -1) + 1),
      variables: args.evaluateNames.map(evaluateName => ({
        evaluateName,
        value: values.get(evaluateName)!,
        points: [],
      })),
    };
  }
}

/** A model that follows the program of a server, and the updates it gave. */
function followServer(): { model: VariableHistoryModel; server: FakeServer; updates: ViewUpdate[] } {
  const updates: ViewUpdate[] = [];
  const model = new VariableHistoryModel(update => updates.push(update));
  const server = new FakeServer();
  model.follow('main.st', server.source);
  return { model, server, updates };
}

function last<T>(items: T[]): T {
  return items[items.length - 1];
}

suite('VariableHistoryModel', () => {
  test('refresh_when_example_answers_then_shows_each_variable_and_value', async () => {
    const model = new VariableHistoryModel(() => {});
    model.follow('main.st', createVariableHistorySource(async method =>
      method === 'ironplc/variableList' ? EXAMPLES.variableList : EXAMPLES.variableHistory));

    await model.refresh('all');

    const shown = model.everything()!;
    assert.deepStrictEqual(shown.variables!.map(v => `${v.name} : ${v.typeName}`), [
      'Scans : INT',
      'Buzzer : BOOL',
      'Level : REAL',
      'Label : STRING',
      'Lamp : LIGHT',
      'Started : DATE_AND_TIME',
      'Pulse : TON',
    ]);
    assert.deepStrictEqual(shown.values, [
      { evaluateName: 'Buzzer', value: 'FALSE' },
      { evaluateName: 'Level', value: '16' },
      { evaluateName: 'Label', value: '\'ok\'' },
      { evaluateName: 'Lamp', value: 'GREEN (1)' },
      { evaluateName: 'Started', value: 'DT#2026-01-02-03:04:05' },
      { evaluateName: 'Pulse', value: '<TON>' },
    ]);
  });

  test('everything_when_no_program_followed_then_undefined', async () => {
    const updates: ViewUpdate[] = [];
    const model = new VariableHistoryModel(update => updates.push(update));

    model.setState('ended');
    await model.refresh();

    assert.strictEqual(model.everything(), undefined);
    assert.deepStrictEqual(updates, []);
  });

  test('refresh_when_first_then_gives_rows_and_later_only_values', async () => {
    const { model, updates } = followServer();

    await model.refresh();
    assert.deepStrictEqual(last(updates).variables!.map(v => v.name), ['n', 'on']);
    await model.setOnScreen(['on']);

    assert.deepStrictEqual(last(updates), {
      program: 'main.st',
      state: 'Running',
      error: undefined,
      values: [{ evaluateName: 'on', value: 'TRUE' }],
    });
  });

  test('refresh_when_called_then_asks_for_rows_on_screen_after_newest_scan', async () => {
    const { model, server } = followServer();
    await model.setOnScreen(['n']);
    server.scan = 5;
    await model.refresh();

    // No scan has run since, so the newest one stays the same.
    await model.refresh();
    await model.refresh('all');

    assert.deepStrictEqual(server.asked, [
      { evaluateNames: ['n'], after: undefined },
      { evaluateNames: ['n'], after: 0 },
      { evaluateNames: ['n'], after: 5 },
      { evaluateNames: ['n', 'on'], after: 5 },
    ]);
  });

  test('refresh_when_program_started_over_then_discards_what_it_held', async () => {
    const { model, server, updates } = followServer();
    server.scan = 5;
    await model.refresh('all');
    await model.setOnScreen(['n']);

    server.historyId = 2;
    server.scan = 1;
    await model.refresh();

    assert.deepStrictEqual(last(server.asked), { evaluateNames: ['n'] });
    assert.deepStrictEqual(last(updates).variables!.map(v => v.name), ['n', 'on']);
    assert.deepStrictEqual(model.everything()!.values, [{ evaluateName: 'n', value: '1' }]);
    await model.refresh();
    assert.strictEqual(last(server.asked).after, 1);
  });

  test('refresh_when_other_program_followed_before_answer_then_answer_is_dropped', async () => {
    const { model, updates } = followServer();
    const refreshed = model.refresh('all');
    model.follow('other.st', new FakeServer().source);
    const before = updates.length;

    await refreshed;

    assert.strictEqual(updates.length, before);
    assert.deepStrictEqual(model.everything(), {
      program: 'other.st',
      state: 'Running',
      error: undefined,
      variables: [],
      values: [],
    });
  });

  test('refresh_when_program_ended_or_did_not_start_then_not_asked', async () => {
    const { model, server } = followServer();
    await model.refresh('all');
    const asked = server.asked.length;

    model.setState('ended');
    await model.refresh('all');
    model.setState('notStarted', 'Syntax error');
    await model.refresh('all');

    assert.strictEqual(server.asked.length, asked);
    assert.strictEqual(model.everything()!.values.length, 2);
  });

  test('setState_when_fault_then_shows_message_and_still_asks_for_values', async () => {
    const { model, server, updates } = followServer();
    await model.refresh('all');

    model.setState('fault', 'VM trap: divide by zero');
    assert.deepStrictEqual(last(updates), {
      program: 'main.st',
      state: 'Stopped at a fault',
      error: 'VM trap: divide by zero',
      values: [],
    });
    server.scan = 3;
    await model.refresh('all');

    assert.deepStrictEqual(last(updates).values[0], { evaluateName: 'n', value: '3' });
  });

  test('refresh_when_request_fails_then_rejects', async () => {
    const model = new VariableHistoryModel(() => {});
    model.follow('main.st', createVariableHistorySource(() => Promise.reject(new Error('No program loaded.'))));

    await assert.rejects(model.refresh(), /No program loaded/);
  });
});

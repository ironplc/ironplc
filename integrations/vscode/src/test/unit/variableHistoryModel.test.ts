import * as assert from 'assert';
import * as fs from 'fs';
import * as path from 'path';
import { mock } from 'node:test';
import { FollowedProgram, VariableHistoryModel, ViewUpdate } from '../../variableHistoryModel';
import {
  createVariableHistorySource,
  VariableHistory,
  VariableHistorySource,
  VariableList,
} from '../../variableHistoryRequests';
import { FakeServer } from './fakeServer';

/** Answers that the tests of the servers check that the servers give. */
const EXAMPLES = JSON.parse(fs.readFileSync(
  path.join(__dirname, '../../../../../compiler/resources/test/variable_history.json'),
  'utf-8',
)) as { variableList: VariableList; variableHistory: VariableHistory };

/** The program that `server` runs. */
function sourceOf(server: FakeServer, answersWhileRunning = true): VariableHistorySource {
  return createVariableHistorySource((method, params) => server.sendRequest(method, params), answersWhileRunning);
}

/** A model that follows the program of a server, and the updates it gave. */
function followServer({ answersWhileRunning } = { answersWhileRunning: true }): {
  model: VariableHistoryModel;
  program: FollowedProgram;
  server: FakeServer;
  updates: ViewUpdate[];
} {
  const updates: ViewUpdate[] = [];
  const model = new VariableHistoryModel(update => updates.push(update));
  const server = new FakeServer();
  const program = model.follow('main.st', sourceOf(server, answersWhileRunning));
  return { model, program, server, updates };
}

function last<T>(items: T[]): T {
  return items[items.length - 1];
}

/** What an update puts into the rows, as `name=value`. */
function valuesIn({ values }: ViewUpdate): string[] {
  return values.map(({ evaluateName, value }) => `${evaluateName}=${value}`);
}

/** The scans in which a variable changed, as an update gives them. */
function changesOf(name: string, { values }: ViewUpdate): number[] {
  return values.find(({ evaluateName }) => evaluateName === name)!.points.map(({ scan }) => scan);
}

function scansIn({ scans }: ViewUpdate): number[] {
  return scans.map(([scan]) => scan);
}

suite('VariableHistoryModel', () => {
  test('refresh_when_example_answers_then_shows_each_variable_and_value', async () => {
    const model = new VariableHistoryModel(() => {});
    const program = model.follow('main.st', createVariableHistorySource(async method =>
      method === 'ironplc/variableList' ? EXAMPLES.variableList : EXAMPLES.variableHistory, true));

    await program.refresh('all');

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
    assert.deepStrictEqual(valuesIn(shown), [
      'Buzzer=FALSE',
      'Level=16',
      'Label=\'ok\'',
      'Lamp=GREEN (1)',
      'Started=DT#2026-01-02-03:04:05',
      'Pulse=<TON>',
    ]);
    assert.deepStrictEqual(shown.scans, [[3, 200], [4, 300], [5, 400]]);
    assert.strictEqual(shown.capacity, 200);
  });

  test('everything_when_no_program_followed_then_undefined', async () => {
    const updates: ViewUpdate[] = [];
    const model = new VariableHistoryModel(update => updates.push(update));

    await model.setOnScreen(['n']);

    assert.strictEqual(model.everything(), undefined);
    assert.deepStrictEqual(updates, []);
  });

  test('refresh_when_first_then_gives_rows_and_later_only_values', async () => {
    const { model, program, updates } = followServer();

    await program.refresh();
    assert.deepStrictEqual(last(updates).variables!.map(v => v.name), ['n', 'on']);
    await model.setOnScreen(['on']);

    assert.deepStrictEqual(last(updates), {
      program: 'main.st',
      state: 'Running',
      error: undefined,
      values: [{ evaluateName: 'on', value: 'TRUE', points: [{ scan: 0, number: 1, text: 'TRUE' }] }],
      known: undefined,
      isOutdated: false,
      scans: [[0, 0]],
      capacity: 200,
    });
  });

  test('refresh_when_called_then_asks_for_rows_on_screen_after_newest_scan', async () => {
    const { model, program, server } = followServer();
    await model.setOnScreen(['n']);
    server.scan = 5;
    await program.refresh();

    // No scan has run since, so the newest one stays the same.
    await program.refresh();

    assert.deepStrictEqual(server.asked, [
      { evaluateNames: ['n'], after: undefined },
      { evaluateNames: ['n'], after: 0 },
      { evaluateNames: ['n'], after: 5 },
    ]);
  });

  test('refresh_when_new_scans_then_adds_them_to_the_history', async () => {
    const { program, server, updates } = followServer();
    server.scan = 1;
    await program.refresh('all');

    server.scan = 3;
    await program.refresh('all');

    assert.deepStrictEqual(last(updates).scans, [[0, 0], [1, 100], [2, 200], [3, 300]]);
    assert.deepStrictEqual(changesOf('n', last(updates)), [0, 1, 2, 3]);
    assert.deepStrictEqual(changesOf('on', last(updates)), [0]);
  });

  test('refresh_when_history_is_full_then_drops_what_the_server_dropped', async () => {
    const { program, server, updates } = followServer();
    server.capacity = 4;
    server.scan = 3;
    await program.refresh('all');

    server.scan = 5;
    await program.refresh('all');

    assert.deepStrictEqual(scansIn(last(updates)), [2, 3, 4, 5]);
    assert.deepStrictEqual(changesOf('n', last(updates)), [2, 3, 4, 5]);
    // It has the value of scan 0 in scan 2, too.
    assert.deepStrictEqual(changesOf('on', last(updates)), [0]);
  });

  test('refresh_when_server_dropped_all_it_held_then_holds_the_answer', async () => {
    const { program, server, updates } = followServer();
    server.capacity = 4;
    await program.refresh('all');

    server.scan = 9;
    await program.refresh('all');

    assert.deepStrictEqual(scansIn(last(updates)), [6, 7, 8, 9]);
    assert.deepStrictEqual(changesOf('n', last(updates)), [6, 7, 8, 9]);
    assert.deepStrictEqual(changesOf('on', last(updates)), [6]);
  });

  test('refresh_when_row_comes_on_screen_then_asks_for_every_scan', async () => {
    const { model, server, updates } = followServer();
    server.scan = 2;
    await model.setOnScreen(['n']);

    server.scan = 3;
    await model.setOnScreen(['n', 'on']);

    assert.deepStrictEqual(last(server.asked), { evaluateNames: ['n', 'on'], after: undefined });
    assert.deepStrictEqual(scansIn(last(updates)), [0, 1, 2, 3]);
    assert.deepStrictEqual(changesOf('n', last(updates)), [0, 1, 2, 3]);
  });

  test('everything_when_row_missed_scans_then_leaves_it_out', async () => {
    const { model, server } = followServer();
    await model.setOnScreen(['n', 'on']);

    server.scan = 1;
    await model.setOnScreen(['on']);

    assert.deepStrictEqual(valuesIn(model.everything()!), ['on=TRUE']);
  });

  test('everything_when_history_starts_over_then_has_nothing_of_the_old_one', async () => {
    const { model, program, server } = followServer();
    await program.refresh('all');
    await model.setOnScreen(['on']);

    server.historyId = 2;
    await program.refresh();

    assert.deepStrictEqual(valuesIn(model.everything()!), ['on=TRUE']);
  });

  test('everything_when_no_scan_since_then_has_rows_off_screen', async () => {
    const { model, program } = followServer();
    await program.refresh('all');

    await model.setOnScreen(['on']);

    assert.deepStrictEqual(valuesIn(model.everything()!), ['n=0', 'on=TRUE']);
  });

  test('refresh_when_last_one_not_answered_then_continues_after_its_answer', async () => {
    const { program, server, updates } = followServer();
    server.scan = 2;

    await Promise.all([program.refresh('all'), program.refresh('all')]);

    assert.deepStrictEqual(server.asked.map(({ after }) => after), [undefined, 2]);
    assert.deepStrictEqual(changesOf('n', last(updates)), [0, 1, 2]);
  });

  test('refresh_when_last_program_never_answers_then_asks_next_one', async () => {
    const model = new VariableHistoryModel(() => {});
    void model.follow('main.st', createVariableHistorySource(() => new Promise(() => {}), true)).refresh('all');

    await model.follow('next.st', sourceOf(new FakeServer())).refresh('all');

    assert.deepStrictEqual(valuesIn(model.everything()!), ['n=0', 'on=TRUE']);
  });

  test('refresh_when_program_started_over_then_discards_what_it_held', async () => {
    const { model, program, server, updates } = followServer();
    server.scan = 5;
    await program.refresh('all');
    await model.setOnScreen(['n']);

    server.historyId = 2;
    server.scan = 1;
    await program.refresh();

    assert.deepStrictEqual(last(server.asked), { evaluateNames: ['n'], after: undefined });
    assert.deepStrictEqual(last(updates).variables!.map(v => v.name), ['n', 'on']);
    assert.deepStrictEqual(valuesIn(model.everything()!), ['n=1']);
    assert.deepStrictEqual(scansIn(last(updates)), [0, 1]);
    assert.deepStrictEqual(changesOf('n', last(updates)), [0, 1]);
    await program.refresh();
    assert.strictEqual(last(server.asked).after, 1);
  });

  test('refresh_when_other_program_followed_before_answer_then_answer_is_dropped', async () => {
    const { model, program, updates } = followServer();
    const refreshed = program.refresh('all');
    model.follow('other.st', sourceOf(new FakeServer()));
    const before = updates.length;

    await refreshed;

    assert.strictEqual(updates.length, before);
    assert.deepStrictEqual(model.everything(), {
      program: 'other.st',
      state: 'Running',
      error: undefined,
      variables: [],
      values: [],
      known: undefined,
      isOutdated: false,
      scans: [],
      capacity: 0,
    });
  });

  test('follow_when_other_program_followed_then_first_has_no_effect', async () => {
    const { model, program, server, updates } = followServer();
    model.follow('other.st', sourceOf(new FakeServer()));
    const before = updates.length;

    program.setState('fault', 'VM trap: divide by zero');
    await program.refresh('all');

    assert.strictEqual(updates.length, before);
    assert.strictEqual(model.everything()!.state, 'Running');
    assert.deepStrictEqual(server.requests, []);
  });

  test('refresh_when_program_ended_or_did_not_start_then_not_asked', async () => {
    const { model, program, server } = followServer();
    await program.refresh('all');
    const asked = server.asked.length;

    program.setState('ended');
    await program.refresh('all');
    program.setState('notStarted', 'Syntax error');
    await program.refresh('all');

    assert.strictEqual(server.asked.length, asked);
    assert.strictEqual(model.everything()!.values.length, 2);
  });

  test('refresh_when_server_answers_only_at_stop_then_not_asked_before_one', async () => {
    const { model, program, server, updates } = followServer({ answersWhileRunning: false });
    await model.setOnScreen(['n']);
    assert.deepStrictEqual(server.requests, []);

    program.setState('paused');
    await program.refresh();

    assert.deepStrictEqual(valuesIn(last(updates)), ['n=0']);
  });

  test('setState_when_runs_on_without_answers_then_last_stop_is_outdated', async () => {
    const { model, program, updates } = followServer({ answersWhileRunning: false });
    program.setState('paused');
    await model.setOnScreen(['n']);
    assert.strictEqual(last(updates).isOutdated, false);
    assert.strictEqual(last(updates).known, undefined);

    program.setState('running');

    assert.strictEqual(last(updates).isOutdated, true);
    assert.deepStrictEqual(last(updates).known, ['n']);
    assert.deepStrictEqual(valuesIn(model.everything()!), ['n=0']);
  });

  test('setState_when_runs_on_with_answers_then_page_can_ask_for_other_rows', async () => {
    const { model, program, updates } = followServer();
    await model.setOnScreen(['n']);

    program.setState('running');

    assert.strictEqual(last(updates).isOutdated, false);
    assert.strictEqual(last(updates).known, undefined);
  });

  test('setState_when_ended_then_only_rows_of_last_stop_are_known', async () => {
    const { model, program, updates } = followServer({ answersWhileRunning: false });
    program.setState('paused');
    await model.setOnScreen(['n']);
    // The next stop is in the same scan, and has other rows on screen.
    program.setState('paused');
    await model.setOnScreen(['on']);

    program.setState('ended');

    assert.deepStrictEqual(last(updates).known, ['on']);
    assert.strictEqual(last(updates).isOutdated, false);
  });

  test('setState_when_fault_then_shows_message_and_still_asks_for_values', async () => {
    const { program, server, updates } = followServer();
    await program.refresh('all');

    program.setState('fault', 'VM trap: divide by zero');
    assert.strictEqual(last(updates).state, 'Stopped at a fault');
    assert.strictEqual(last(updates).error, 'VM trap: divide by zero');
    assert.deepStrictEqual(last(updates).values, []);
    server.scan = 3;
    await program.refresh('all');

    assert.deepStrictEqual(valuesIn(last(updates)), ['n=3', 'on=TRUE']);
  });

  test('refresh_when_server_does_not_answer_then_keeps_what_it_shows', async () => {
    const { model, program, server } = followServer();
    await program.refresh('all');
    const before = model.everything();
    const logged = mock.method(console, 'error', () => {});
    server.sendRequest = () => Promise.reject(new Error('No program loaded.'));

    await program.refresh('all');

    assert.deepStrictEqual(model.everything(), before);
    assert.strictEqual(logged.mock.callCount(), 1);
    logged.mock.restore();
  });
});

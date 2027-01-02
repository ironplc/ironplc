import * as assert from 'assert';
import { mock } from 'node:test';
import { AdapterMessage, DebuggedProgram } from '../../debuggedProgram';
import { VariableHistoryModel, ViewUpdate } from '../../variableHistoryModel';
import { FakeServer } from './fakeServer';

const PAUSED: AdapterMessage = { type: 'event', event: 'stopped', body: { reason: 'breakpoint' } };
const FAULT: AdapterMessage = {
  type: 'event',
  event: 'stopped',
  body: { reason: 'exception', text: 'V4001 - runtime error: divide by zero' },
};
const TERMINATED: AdapterMessage = { type: 'event', event: 'terminated' };

/** The answer of the debug adapter to the request `command`. */
function answerTo(command: string, success = true): AdapterMessage {
  return { type: 'response', command, success };
}

/** A program that a debug session has loaded but not started, with the row of
 *  `n` on screen. */
function load(model = new VariableHistoryModel(() => {})) {
  const server = new FakeServer();
  void model.setOnScreen(['n']);
  const program = new DebuggedProgram('main.st', (method, params) => server.sendRequest(method, params), model);
  return { model, server, program };
}

/** A program that has started. */
function start(capabilities = {}) {
  const loaded = load();
  loaded.program.receive({ type: 'response', command: 'initialize', success: true, body: capabilities });
  loaded.program.receive(answerTo('configurationDone'));
  return loaded;
}

/** A program that has stopped, and whose values have arrived. */
async function startAndStop(stopped = PAUSED) {
  const started = start();
  started.program.receive(stopped);
  await pass(0);
  return started;
}

/** Lets time pass, and the answers arrive that are due in it. */
async function pass(milliseconds: number): Promise<void> {
  mock.timers.tick(milliseconds);
  await new Promise(resolve => setImmediate(resolve));
}

function valueOfN(model: VariableHistoryModel): string | undefined {
  return model.everything()!.values.find(({ evaluateName }) => evaluateName === 'n')?.value;
}

/** What the view says that the program does, and whether its rows are older. */
function shown(model: VariableHistoryModel): Pick<ViewUpdate, 'state' | 'isOutdated'> {
  const { state, isOutdated } = model.everything()!;
  return { state, isOutdated };
}

suite('DebuggedProgram', () => {
  setup(() => mock.timers.enable({ apis: ['setInterval', 'setTimeout'] }));
  teardown(() => mock.timers.reset());

  test('receive_when_program_not_started_then_view_stays_as_it_is', () => {
    const { model, program } = load();

    program.receive(answerTo('initialize'));
    program.receive(answerTo('launch', false));
    program.receive(answerTo('configurationDone', false));
    program.end();

    assert.strictEqual(model.everything(), undefined);
  });

  test('receive_when_program_starts_then_view_follows_it', async () => {
    const { model, server } = start();

    await pass(1000);

    assert.strictEqual(model.everything()!.program, 'main.st');
    assert.strictEqual(model.everything()!.state, 'Running');
    assert.deepStrictEqual(server.requests, []);
  });

  test('receive_when_program_stops_then_shows_values', async () => {
    const { model, server, program } = start();
    server.scan = 3;

    program.receive(PAUSED);
    await pass(0);

    assert.deepStrictEqual(shown(model), { state: 'Paused', isOutdated: false });
    assert.strictEqual(valueOfN(model), '3');
  });

  for (const command of ['continue', 'next', 'stepIn', 'stepOut', 'ironplc/stepScan']) {
    test(`receive_when_${command}_answered_then_last_stop_is_outdated`, async () => {
      const { model, server, program } = await startAndStop();
      const sent = server.requests.length;

      program.receive(answerTo(command));
      await pass(1000);

      assert.deepStrictEqual(shown(model), { state: 'Running', isOutdated: true });
      assert.strictEqual(valueOfN(model), '0');
      assert.strictEqual(server.requests.length, sent);
    });
  }

  test('receive_when_adapter_resumes_program_then_last_stop_is_outdated', async () => {
    const { model, program } = await startAndStop();

    program.receive({ type: 'event', event: 'continued' });
    await pass(1000);

    assert.deepStrictEqual(shown(model), { state: 'Running', isOutdated: true });
  });

  test('receive_when_request_refused_then_stays_paused', async () => {
    const { model, program } = await startAndStop();

    program.receive(answerTo('continue', false));
    await pass(1000);

    assert.deepStrictEqual(shown(model), { state: 'Paused', isOutdated: false });
  });

  test('receive_when_step_is_short_then_never_says_running', async () => {
    const { model, server, program } = await startAndStop();
    server.scan = 1;

    program.receive(answerTo('next'));
    await pass(50);
    const during = shown(model);
    program.receive(PAUSED);
    await pass(1000);

    assert.deepStrictEqual(during, { state: 'Paused', isOutdated: false });
    assert.deepStrictEqual(shown(model), { state: 'Paused', isOutdated: false });
    assert.strictEqual(valueOfN(model), '1');
  });

  test('receive_when_adapter_answers_while_running_then_asks_every_500_ms', async () => {
    const { model, server, program } = start({ supportsVariableHistoryWhileRunning: true });
    await pass(200);
    const asked = server.asked.length;

    server.scan = 7;
    await pass(500);
    await pass(500);

    assert.strictEqual(server.asked.length, asked + 2);
    assert.deepStrictEqual(shown(model), { state: 'Running', isOutdated: false });
    assert.strictEqual(valueOfN(model), '7');

    program.end();
    await pass(1000);
    assert.strictEqual(server.asked.length, asked + 2);
  });

  test('receive_when_program_faults_then_shows_why_and_values_at_fault', async () => {
    const { model } = await startAndStop(FAULT);

    assert.strictEqual(model.everything()!.state, 'Stopped at a fault');
    assert.strictEqual(model.everything()!.error, 'V4001 - runtime error: divide by zero');
    assert.strictEqual(valueOfN(model), '0');
  });

  test('end_when_program_faulted_then_still_shows_why', async () => {
    const { model, program } = await startAndStop(FAULT);

    program.end();

    assert.strictEqual(model.everything()!.state, 'Ended');
    assert.strictEqual(model.everything()!.error, 'V4001 - runtime error: divide by zero');
  });

  test('receive_when_program_terminates_then_keeps_last_stop', async () => {
    const { model, program } = await startAndStop();

    program.receive(answerTo('continue'));
    program.receive(TERMINATED);
    await pass(1000);

    assert.deepStrictEqual(shown(model), { state: 'Ended', isOutdated: false });
    assert.strictEqual(valueOfN(model), '0');
  });

  test('receive_when_other_program_started_since_then_view_stays_with_that', async () => {
    const { model, program } = await startAndStop();
    const other = load(model);
    other.program.receive(answerTo('configurationDone'));

    program.receive(PAUSED);
    program.end();
    await pass(0);

    assert.strictEqual(model.everything()!.state, 'Running');
    assert.deepStrictEqual(model.everything()!.values, []);
  });
});

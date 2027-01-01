import * as assert from 'assert';
import { mock } from 'node:test';
import { RunResult, RunSession, RunState } from '../../runSession';
import { VariableHistoryModel, ViewUpdate } from '../../variableHistoryModel';
import { FakeServer } from './fakeServer';

const SOURCE = 'PROGRAM main END_PROGRAM';
const FAULT: RunResult = { ok: false, error: 'VM trap: divide by zero' };

/** A session with a server, and what it tells a person. */
function createSession() {
  const server = new FakeServer();
  const model = new VariableHistoryModel(() => {});
  const reveals: { preserveFocus: boolean }[] = [];
  const display = {
    model,
    follow: async (...program: Parameters<typeof model.follow>) => model.follow(...program),
    reveal: async (options: { preserveFocus: boolean }) => {
      reveals.push(options);
    },
  };
  const states: RunState[] = [];
  const errors: (string | undefined)[] = [];
  const session = new RunSession(server, display, (state, error) => {
    states.push(state);
    errors.push(error);
  });
  return { session, server, model, reveals, states, errors };
}

/** A session whose program runs, with the row of `n` on screen. */
async function startSession() {
  const started = createSession();
  await started.session.start('main.st', SOURCE);
  await started.model.setOnScreen(['n']);
  return started;
}

/** Lets time pass, and the answers arrive that are due in it. */
async function pass(milliseconds: number): Promise<void> {
  for (let i = 0; i < milliseconds; i += 100) {
    mock.timers.tick(100);
    await new Promise(resolve => setImmediate(resolve));
  }
}

function value({ values }: ViewUpdate, name: string): string | undefined {
  return values.find(({ evaluateName }) => evaluateName === name)?.value;
}

suite('RunSession', () => {
  setup(() => mock.timers.enable({ apis: ['setInterval'] }));
  teardown(() => mock.timers.reset());

  test('getState_when_no_program_started_then_idle', () => {
    assert.strictEqual(createSession().session.getState(), 'idle');
  });

  test('start_when_program_compiles_then_runs_it', async () => {
    const { session, server, states } = createSession();

    await session.start('main.st', SOURCE);
    await pass(300);

    assert.deepStrictEqual(server.requests[0], {
      method: 'ironplc/run',
      params: { source: SOURCE, cycleTimeUs: 100_000 },
    });
    assert.strictEqual(session.getState(), 'running');
    assert.deepStrictEqual(states, ['running']);
    assert.strictEqual(server.count('ironplc/step'), 3);
  });

  test('start_when_program_compiles_then_shows_it_and_leaves_focus_alone', async () => {
    const { session, model, reveals } = createSession();

    await session.start('main.st', SOURCE);

    const shown = model.everything()!;
    assert.strictEqual(shown.program, 'main.st');
    assert.strictEqual(shown.state, 'Running');
    assert.deepStrictEqual(shown.variables!.map(v => v.name), ['n', 'on']);
    assert.deepStrictEqual(reveals, [{ preserveFocus: true }]);
  });

  test('start_when_program_does_not_compile_then_shows_why_and_runs_nothing', async () => {
    const { session, server, model, reveals, errors } = createSession();
    server.runResult = { ok: false, error: 'Syntax error' };

    await session.start('main.st', SOURCE);
    await pass(1000);

    assert.strictEqual(session.getState(), 'notStarted');
    assert.deepStrictEqual(errors, ['Syntax error']);
    const shown = model.everything()!;
    assert.strictEqual(shown.program, 'main.st');
    assert.strictEqual(shown.state, 'Did not start');
    assert.strictEqual(shown.error, 'Syntax error');
    assert.deepStrictEqual(shown.values, []);
    assert.strictEqual(reveals.length, 1);
    assert.strictEqual(server.requests.length, 1);
  });

  test('start_when_other_program_runs_then_ends_that_first', async () => {
    const { session, server, model } = await startSession();

    await session.start('other.st', SOURCE);

    const programs = server.requests.map(r => r.method).filter(m => /run|stop/.test(m));
    assert.deepStrictEqual(programs, ['ironplc/run', 'ironplc/stop', 'ironplc/run']);
    assert.strictEqual(session.getState(), 'running');
    assert.strictEqual(model.everything()!.program, 'other.st');
  });

  test('start_when_called_twice_at_once_then_runs_one_scan_at_a_time', async () => {
    const { session, server } = createSession();

    await Promise.all([session.start('main.st', SOURCE), session.start('main.st', SOURCE)]);
    await pass(300);

    assert.strictEqual(server.count('ironplc/step'), 3);
  });

  test('step_when_program_runs_then_shows_values_every_500_ms', async () => {
    const { server, model } = await startSession();
    const asked = server.asked.length;

    await pass(400);
    assert.strictEqual(server.asked.length, asked);
    await pass(600);

    assert.strictEqual(server.asked.length, asked + 2);
    assert.strictEqual(value(model.everything()!, 'n'), '10');
  });

  test('step_when_last_not_answered_then_sends_no_other', async () => {
    const { server } = await startSession();
    server.holdSteps = true;

    await pass(500);

    assert.strictEqual(server.count('ironplc/step'), 1);
  });

  test('step_when_last_answered_then_sends_next', async () => {
    const { server } = await startSession();
    server.holdSteps = true;

    await pass(300);
    server.answerStep({ ok: true });
    await pass(300);

    assert.strictEqual(server.count('ironplc/step'), 2);
  });

  test('step_when_scan_faults_then_shows_why_and_values_at_fault', async () => {
    const { session, server, model, errors } = await startSession();
    server.holdSteps = true;

    await pass(300);
    server.answerStep(FAULT);
    await pass(1000);

    assert.strictEqual(session.getState(), 'fault');
    assert.strictEqual(server.count('ironplc/step'), 1);
    assert.deepStrictEqual(errors, [undefined, 'VM trap: divide by zero']);
    const shown = model.everything()!;
    assert.strictEqual(shown.state, 'Stopped at a fault');
    assert.strictEqual(shown.error, 'VM trap: divide by zero');
    assert.strictEqual(value(shown, 'n'), '1');
  });

  test('pause_when_running_then_shows_values_and_runs_no_scan', async () => {
    const { session, server, model } = await startSession();
    await pass(300);

    await session.pause();
    await pass(1000);

    assert.strictEqual(session.getState(), 'paused');
    assert.strictEqual(server.count('ironplc/step'), 3);
    assert.strictEqual(model.everything()!.state, 'Paused');
    assert.strictEqual(value(model.everything()!, 'n'), '3');
  });

  test('pause_when_idle_then_stays_idle', async () => {
    const { session, states } = createSession();

    await session.pause();

    assert.deepStrictEqual(states, []);
  });

  test('resume_when_paused_then_runs_on', async () => {
    const { session, server } = await startSession();
    await session.pause();

    session.resume();
    await pass(200);

    assert.strictEqual(session.getState(), 'running');
    assert.strictEqual(server.count('ironplc/step'), 2);
  });

  test('resume_when_idle_then_stays_idle', () => {
    const { session, states } = createSession();

    session.resume();

    assert.deepStrictEqual(states, []);
  });

  test('stop_when_running_then_keeps_the_value_of_every_variable', async () => {
    const { session, server, model } = await startSession();
    await pass(300);

    const stopped = session.stop();
    await pass(1000);
    await stopped;

    assert.strictEqual(session.getState(), 'ended');
    assert.deepStrictEqual(server.requests.slice(-2).map(r => r.method), [
      'ironplc/variableHistory',
      'ironplc/stop',
    ]);
    assert.strictEqual(server.count('ironplc/step'), 3);
    const shown = model.everything()!;
    assert.strictEqual(shown.state, 'Ended');
    assert.strictEqual(value(shown, 'n'), '3');
    assert.strictEqual(value(shown, 'on'), 'TRUE');
    assert.deepStrictEqual(shown.values[0].points.map(point => point.scan), [0, 1, 2, 3]);
  });

  test('stop_when_paused_then_ends_program', async () => {
    const { session, server } = await startSession();
    await session.pause();

    await session.stop();

    assert.strictEqual(session.getState(), 'ended');
    assert.strictEqual(server.count('ironplc/stop'), 1);
  });

  test('stop_when_no_program_runs_then_sends_nothing', async () => {
    const { session, server, states } = createSession();

    await session.stop();

    assert.deepStrictEqual(server.requests, []);
    assert.deepStrictEqual(states, []);
  });

  test('stop_when_last_step_faults_then_fault_stays_on_display', async () => {
    const { session, server, model } = await startSession();
    server.holdSteps = true;
    await pass(100);

    const stopped = session.stop();
    server.answerStep(FAULT);
    await stopped;

    assert.strictEqual(session.getState(), 'fault');
    assert.strictEqual(server.count('ironplc/stop'), 0);
    assert.strictEqual(model.everything()!.error, 'VM trap: divide by zero');
  });

  test('dispose_when_running_then_sends_nothing_more', async () => {
    const { session, server } = await startSession();
    const sent = server.requests.length;

    session.dispose();
    await pass(1000);

    assert.strictEqual(server.requests.length, sent);
  });
});

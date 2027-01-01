import { LanguageClientLike } from './iplcEditorLogic';
import { ProgramState, VariableHistoryModel } from './variableHistoryModel';
import { createVariableHistorySource, VariableHistorySource } from './variableHistoryRequests';

/** The answer of the language server to a run, step or stop request. */
export type RunResult = { ok: true } | { ok: false; error: string };

/** What the program of a session does. `idle` until the first one starts. */
export type RunState = 'idle' | ProgramState;

/** The view that shows the program of a session. */
export interface ProgramDisplay {
  readonly model: VariableHistoryModel;
  follow(name: string, source: VariableHistorySource): Promise<void>;
  reveal(options: { preserveFocus: boolean }): Promise<void>;
}

/** Program time from one scan to the next, in microseconds (100 ms). */
const CYCLE_TIME_US = 100_000;

/** Interval between step requests in milliseconds. */
const STEP_INTERVAL_MS = 100;

/** Interval between updates of the display in milliseconds. */
const DISPLAY_INTERVAL_MS = 500;

/**
 * Repeats an action, and skips a turn while the last one has not finished.
 *
 * The server answers requests in order, so requests it cannot keep up with
 * would queue up, and stopping the program would have to wait for all of them.
 */
class Repeater {
  private timer: ReturnType<typeof setInterval> | undefined;
  private busy = false;

  constructor(private readonly intervalMs: number, private readonly action: () => Promise<void>) {}

  start(): void {
    this.timer = setInterval(() => this.takeTurn(), this.intervalMs);
  }

  stop(): void {
    clearInterval(this.timer);
  }

  private async takeTurn(): Promise<void> {
    if (this.busy) {
      return;
    }
    this.busy = true;
    try {
      await this.action();
    }
    finally {
      this.busy = false;
    }
  }
}

/**
 * Runs one program at a time in the language server, and shows it.
 *
 * Communicates with the server via the ironplc/run, ironplc/step and
 * ironplc/stop custom requests. The display asks for the values itself.
 */
export class RunSession {
  private state: RunState = 'idle';
  private readonly source: VariableHistorySource;
  private readonly steps = new Repeater(STEP_INTERVAL_MS, () => this.step());
  private readonly displayUpdates = new Repeater(DISPLAY_INTERVAL_MS, () => this.display.model.refresh());

  constructor(
    private readonly client: LanguageClientLike,
    private readonly display: ProgramDisplay,
    private readonly onStateChange: (state: RunState, error?: string) => void,
  ) {
    this.source = createVariableHistorySource((method, params) => client.sendRequest(method, params));
  }

  getState(): RunState {
    return this.state;
  }

  /** Runs the program `name` from its source text, in place of the one that
   *  runs now. */
  async start(name: string, source: string): Promise<void> {
    await this.stop();

    const result = await this.client.sendRequest('ironplc/run', {
      source,
      cycleTimeUs: CYCLE_TIME_US,
    }) as RunResult;

    await this.display.follow(name, this.source);
    if (result.ok) {
      this.setState('running');
    }
    else {
      this.setState('notStarted', result.error);
    }
    await this.display.reveal({ preserveFocus: true });
    await this.display.model.refresh();
  }

  /** Pause execution (stops stepping but keeps the program loaded). */
  async pause(): Promise<void> {
    if (this.state !== 'running') {
      return;
    }
    this.setState('paused');
    await this.display.model.refresh();
  }

  /** Resume execution after pause. */
  resume(): void {
    if (this.state !== 'paused') {
      return;
    }
    this.setState('running');
  }

  /** Ends the program, unless it ended by itself. */
  async stop(): Promise<void> {
    this.stopRepeating();
    // The server forgets the values with the program, and a person can still
    // scroll to rows that are not on screen now.
    await this.display.model.refresh('all');
    // A fault stays on display, one that the last step ended in included.
    if (this.state === 'running' || this.state === 'paused') {
      await this.client.sendRequest('ironplc/stop', {});
      this.setState('ended');
    }
  }

  /** Clean up resources. Call when the session is no longer needed. */
  dispose(): void {
    this.stopRepeating();
  }

  private setState(state: ProgramState, error?: string): void {
    this.state = state;
    this.stopRepeating();
    if (state === 'running') {
      this.steps.start();
      this.displayUpdates.start();
    }
    this.display.model.setState(state, error);
    this.onStateChange(state, error);
  }

  private stopRepeating(): void {
    this.steps.stop();
    this.displayUpdates.stop();
  }

  /** Runs one scan. */
  private async step(): Promise<void> {
    const result = await this.client.sendRequest('ironplc/step', { scans: 1 }) as RunResult;
    if (!result.ok) {
      this.setState('fault', result.error);
      await this.display.model.refresh();
    }
  }
}

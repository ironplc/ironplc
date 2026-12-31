import {
  ListedVariable,
  ScanNumber,
  VariableHistorySource,
  VariableList,
} from './variableHistoryRequests';

/** What a program that the view follows does. */
export type ProgramState = 'running' | 'paused' | 'fault' | 'ended' | 'notStarted';

const STATE_TEXT: Record<ProgramState, string> = {
  running: 'Running',
  paused: 'Paused',
  fault: 'Stopped at a fault',
  ended: 'Ended',
  notStarted: 'Did not start',
};

/** What the page has to show, or what changed in it. */
export interface ViewUpdate {
  /** The name of the program. */
  program: string;
  /** What the program does, as text. */
  state: string;
  /** Why the program did not start or stopped at a fault. */
  error?: string;
  /** The rows, in order. Absent when they are the same as before. */
  variables?: ListedVariable[];
  /** The values to put into the rows. A row that is not among them keeps the
   *  one it has. */
  values: ShownValue[];
}

export interface ShownValue {
  evaluateName: string;
  value: string;
}

/** What is known of one program. */
interface FollowedProgram {
  name: string;
  state: ProgramState;
  error?: string;
  source: VariableHistorySource;
  list?: VariableList;
  newestScan?: ScanNumber;
  values: Map<string, string>;
}

/**
 * What the Variable History view shows: the program started most recently, and
 * the values of its variables (specs/design/variable-history.md §4).
 *
 * It outlives the page, which VS Code discards while the view is hidden.
 */
export class VariableHistoryModel {
  private followed: FollowedProgram | undefined;
  private onScreen: string[] = [];

  constructor(private readonly onUpdate: (update: ViewUpdate) => void) {}

  /** Follows the program `name`, which `source` answers for, from now on. */
  follow(name: string, source: VariableHistorySource): void {
    this.followed = { name, state: 'running', source, values: new Map() };
    this.onUpdate(describeAll(this.followed));
  }

  /** Sets what the program does and, for one that failed, why. */
  setState(state: ProgramState, error?: string): void {
    if (!this.followed) {
      return;
    }
    this.followed.state = state;
    this.followed.error = error;
    this.onUpdate(describe(this.followed, []));
  }

  /** Sets which rows are on screen, and asks for their values. */
  async setOnScreen(evaluateNames: string[]): Promise<void> {
    this.onScreen = evaluateNames;
    await this.refresh();
  }

  /**
   * Asks for the current values, of the rows on screen or of all of them.
   *
   * A program that ended, or did not start, is not asked. Its rows keep the
   * values they have, as they do when the server does not give any.
   */
  async refresh(rows: 'onScreen' | 'all' = 'onScreen'): Promise<void> {
    try {
      await this.askFor(rows);
    }
    catch (err) {
      console.error('Could not read the values of the variables:', err);
    }
  }

  private async askFor(rows: 'onScreen' | 'all'): Promise<void> {
    const program = this.followed;
    if (!program || program.state === 'ended' || program.state === 'notStarted') {
      return;
    }

    const { source } = program;
    let list = program.list ?? await source.variableList();
    const evaluateNames = () => rows === 'all' ? list.variables.map(v => v.evaluateName) : this.onScreen;
    let answer = await source.variableHistory({ evaluateNames: evaluateNames(), after: program.newestScan });
    if (answer.historyId !== list.historyId) {
      // The program started over, so nothing that is held is about it.
      list = await source.variableList();
      answer = await source.variableHistory({ evaluateNames: evaluateNames() });
    }
    if (program !== this.followed) {
      return;
    }

    const isNewList = program.list?.historyId !== list.historyId;
    if (isNewList) {
      program.list = list;
      program.values.clear();
    }
    if (answer.scans.length > 0) {
      [program.newestScan] = answer.scans[answer.scans.length - 1];
    }
    const values = answer.variables.map(({ evaluateName, value }) => ({ evaluateName, value }));
    values.forEach(({ evaluateName, value }) => program.values.set(evaluateName, value));
    this.onUpdate({ ...describe(program, values), ...isNewList && { variables: list.variables } });
  }

  /** Everything there is to show, for a page that shows nothing yet. */
  everything(): ViewUpdate | undefined {
    return this.followed && describeAll(this.followed);
  }
}

function describe(program: FollowedProgram, values: ShownValue[]): ViewUpdate {
  return { program: program.name, state: STATE_TEXT[program.state], error: program.error, values };
}

function describeAll(program: FollowedProgram): ViewUpdate {
  const values = Array.from(program.values, ([evaluateName, value]) => ({ evaluateName, value }));
  return { ...describe(program, values), variables: program.list?.variables ?? [] };
}

import {
  ListedVariable,
  Point,
  RecentValues,
  RecordedScan,
  ScanNumber,
  VariableHistory,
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
  /** What to put into the rows. A row that is not among them keeps what it
   *  has. */
  values: RecentValues[];
  /** The recorded scans that the points of `values` are about, oldest first. */
  scans: RecordedScan[];
  /** The most scans that there can be. */
  capacity: number;
}

/** What is known of one program. */
interface FollowedProgram {
  name: string;
  state: ProgramState;
  error?: string;
  source: VariableHistorySource;
  list?: VariableList;
  /** The recorded scans, oldest first. */
  scans: RecordedScan[];
  /** What variables held in `scans`, by `evaluateName`. A variable that was not
   *  asked for when the last scans arrived is not among them. */
  values: Map<string, RecentValues>;
  /** Ends when the last request is answered. */
  lastRequest: Promise<void>;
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
    this.followed = {
      name,
      state: 'running',
      source,
      scans: [],
      values: new Map(),
      lastRequest: Promise.resolve(),
    };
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
   * Asks for the recent values, of the rows on screen or of all of them. Waits
   * for the last request first, because a request continues where the answer to
   * the last one ended.
   *
   * A program that ended, or did not start, is not asked. Its rows keep the
   * values they have, as they do when the server does not give any.
   */
  async refresh(rows: 'onScreen' | 'all' = 'onScreen'): Promise<void> {
    const program = this.followed;
    if (!program) {
      return;
    }
    program.lastRequest = program.lastRequest.then(() => this.askFor(program, rows)).catch((err) => {
      console.error('Could not read the values of the variables:', err);
    });
    await program.lastRequest;
  }

  private async askFor(program: FollowedProgram, rows: 'onScreen' | 'all'): Promise<void> {
    const { source, state } = program;
    if (state === 'ended' || state === 'notStarted') {
      return;
    }

    let list = program.list ?? await source.variableList();
    const evaluateNames = () => rows === 'all' ? list.variables.map(v => v.evaluateName) : this.onScreen;
    const hasThemAll = evaluateNames().every(evaluateName => program.values.has(evaluateName));
    let after = hasThemAll ? newestScan(program.scans) : undefined;
    let answer = await source.variableHistory({ evaluateNames: evaluateNames(), after });
    if (answer.historyId !== list.historyId) {
      // The program started over, so nothing that is held is about it.
      list = await source.variableList();
      after = undefined;
      answer = await source.variableHistory({ evaluateNames: evaluateNames(), after });
    }
    if (program !== this.followed) {
      return;
    }

    const isNewList = program.list?.historyId !== list.historyId;
    if (isNewList) {
      program.list = list;
      program.values.clear();
    }
    const values = merge(program, answer, after);
    this.onUpdate({ ...describe(program, values), ...isNewList && { variables: list.variables } });
  }

  /** Everything there is to show, for a page that shows nothing yet. */
  everything(): ViewUpdate | undefined {
    return this.followed && describeAll(this.followed);
  }
}

/** The number of the last of `scans`. */
function newestScan(scans: RecordedScan[]): ScanNumber | undefined {
  return scans[scans.length - 1]?.[0];
}

/** Adds the answer to the request for the scans after `after`, or for all of
 *  them, to what is held. Returns what is now held of its variables. */
function merge(program: FollowedProgram, answer: VariableHistory, after?: ScanNumber): RecentValues[] {
  const { firstScan } = answer;
  const isContinued = after !== undefined;
  const scans = [...isContinued ? program.scans : [], ...answer.scans].filter(([scan]) => scan >= firstScan);
  const variables = answer.variables.map((recent) => {
    const held = isContinued ? program.values.get(recent.evaluateName)!.points : [];
    return { ...recent, points: pointsFrom(firstScan, [...held, ...recent.points]) };
  });

  if (newestScan(scans) !== newestScan(program.scans)) {
    // The variables that the answer is not about lack the new scans.
    program.values.clear();
  }
  program.scans = scans;
  variables.forEach(recent => program.values.set(recent.evaluateName, recent));
  return variables;
}

/** The points that say what a variable held in `firstScan` and after it. */
function pointsFrom(firstScan: ScanNumber, points: Point[]): Point[] {
  return points.filter((_, i) => i === points.length - 1 || points[i + 1].scan > firstScan);
}

function describe(program: FollowedProgram, values: RecentValues[]): ViewUpdate {
  return {
    program: program.name,
    state: STATE_TEXT[program.state],
    error: program.error,
    values,
    scans: program.scans,
    capacity: program.list?.capacity ?? 0,
  };
}

function describeAll(program: FollowedProgram): ViewUpdate {
  return { ...describe(program, [...program.values.values()]), variables: program.list?.variables ?? [] };
}

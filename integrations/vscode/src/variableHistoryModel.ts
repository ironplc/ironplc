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

/** Interval between refreshes while the program runs, in milliseconds. */
export const DISPLAY_INTERVAL_MS = 500;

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
   *  has, unless `known` says otherwise. */
  values: RecentValues[];
  /** The `evaluateName` of every row that has something to show. Absent while
   *  the page can ask for the others. */
  known?: string[];
  /** Whether the program has run on since it held what the rows show. */
  isOutdated: boolean;
  /** The recorded scans that the points of `values` are about, oldest first. */
  scans: RecordedScan[];
  /** The most scans that there can be. */
  capacity: number;
}

/** Which rows to ask for. */
type Rows = 'onScreen' | 'all';

/** A program that a model follows, until it follows another one. From then on
 *  these have no effect. */
export interface FollowedProgram {
  /** Sets what the program does and, for one that failed, why. */
  setState(state: ProgramState, error?: string): void;

  /**
   * Asks for the recent values, of the rows on screen or of all of them. Waits
   * for the last request first, because a request continues where the answer to
   * the last one ended.
   *
   * A program whose server does not answer now is not asked. Its rows keep the
   * values they have, as they do when the server does not give any.
   */
  refresh(rows?: Rows): Promise<void>;
}

/** What is known of one program. */
interface KnownProgram {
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
  /** Whether the state changed after `values` arrived. The program can have
   *  changed a variable since, even if no scan has completed. */
  hasNewState: boolean;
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
  private followed: KnownProgram | undefined;
  private onScreen: string[] = [];

  constructor(private readonly onUpdate: (update: ViewUpdate) => void) {}

  /** Follows the program `name`, which `source` answers for, from now on. */
  follow(name: string, source: VariableHistorySource): FollowedProgram {
    const program: KnownProgram = {
      name,
      state: 'running',
      source,
      scans: [],
      values: new Map(),
      hasNewState: false,
      lastRequest: Promise.resolve(),
    };
    this.followed = program;
    this.onUpdate(describeAll(program));
    return {
      setState: (state, error) => this.setState(program, state, error),
      refresh: (rows = 'onScreen') => this.refresh(program, rows),
    };
  }

  /** Sets which rows are on screen, and asks for their values. */
  async setOnScreen(evaluateNames: string[]): Promise<void> {
    this.onScreen = evaluateNames;
    if (this.followed) {
      await this.refresh(this.followed, 'onScreen');
    }
  }

  private setState(program: KnownProgram, state: ProgramState, error?: string): void {
    if (program !== this.followed) {
      return;
    }
    program.state = state;
    program.error = error;
    program.hasNewState = true;
    this.onUpdate(describe(program, []));
  }

  private async refresh(program: KnownProgram, rows: Rows): Promise<void> {
    if (program !== this.followed) {
      return;
    }
    program.lastRequest = program.lastRequest.then(() => this.askFor(program, rows)).catch((err) => {
      console.error('Could not read the values of the variables:', err);
    });
    await program.lastRequest;
  }

  private async askFor(program: KnownProgram, rows: Rows): Promise<void> {
    if (!canAnswer(program)) {
      return;
    }

    const { source } = program;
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

/** Whether the server answers in the state that the program is in. */
function canAnswer({ state, source }: KnownProgram): boolean {
  return state === 'paused' || state === 'fault' || (state === 'running' && source.answersWhileRunning);
}

/** The number of the last of `scans`. */
function newestScan(scans: RecordedScan[]): ScanNumber | undefined {
  return scans[scans.length - 1]?.[0];
}

/** Adds the answer to the request for the scans after `after`, or for all of
 *  them, to what is held. Returns what is now held of its variables. */
function merge(program: KnownProgram, answer: VariableHistory, after?: ScanNumber): RecentValues[] {
  const { firstScan } = answer;
  const isContinued = after !== undefined;
  const scans = [...isContinued ? program.scans : [], ...answer.scans].filter(([scan]) => scan >= firstScan);
  const variables = answer.variables.map((recent) => {
    const held = isContinued ? program.values.get(recent.evaluateName)!.points : [];
    return { ...recent, points: pointsFrom(firstScan, [...held, ...recent.points]) };
  });

  if (program.hasNewState || newestScan(scans) !== newestScan(program.scans)) {
    // What is held of the variables that the answer is not about is older.
    program.values.clear();
  }
  program.hasNewState = false;
  program.scans = scans;
  variables.forEach(recent => program.values.set(recent.evaluateName, recent));
  return variables;
}

/** The points that say what a variable held in `firstScan` and after it. */
function pointsFrom(firstScan: ScanNumber, points: Point[]): Point[] {
  return points.filter((_, i) => i === points.length - 1 || points[i + 1].scan > firstScan);
}

function describe(program: KnownProgram, values: RecentValues[]): ViewUpdate {
  const isFinal = !canAnswer(program);
  return {
    program: program.name,
    state: STATE_TEXT[program.state],
    error: program.error,
    values,
    known: isFinal ? [...program.values.keys()] : undefined,
    isOutdated: isFinal && program.state === 'running',
    scans: program.scans,
    capacity: program.list?.capacity ?? 0,
  };
}

function describeAll(program: KnownProgram): ViewUpdate {
  return { ...describe(program, [...program.values.values()]), variables: program.list?.variables ?? [] };
}

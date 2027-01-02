/**
 * The two requests that show the recent values of a program's variables
 * (specs/design/variable-history.md §3). The language server and the debug
 * server answer them with the same bodies.
 */

/** Identifies one history among all that a server has started. */
export type HistoryId = number;

/** The number of a scan, as the program counts them. 0 stands for the values
 *  the program starts with. */
export type ScanNumber = number;

/** Program time in milliseconds. */
export type ProgramTimeMs = number;

/** A scan that is in the history, with the program time it ran at. */
export type RecordedScan = [ScanNumber, ProgramTimeMs];

/** The answer to `ironplc/variableList`. */
export interface VariableList {
  historyId: HistoryId;
  /** The most scans the history keeps. */
  capacity: number;
  variables: ListedVariable[];
}

export interface ListedVariable {
  /** Identifies the variable in every message. */
  evaluateName: string;
  /** What the display shows. */
  name: string;
  typeName: string;
  /** How a chart connects the values. Absent for a type without a number. */
  chart?: 'stepped' | 'line';
}

export interface VariableHistoryArguments {
  evaluateNames: string[];
  /** The last scan the client already has. Absent to ask for every scan. */
  after?: ScanNumber;
}

/** The answer to `ironplc/variableHistory`. */
export interface VariableHistory {
  historyId: HistoryId;
  /** The oldest scan the server still has. */
  firstScan: ScanNumber;
  /** The scans the answer covers, oldest first. */
  scans: RecordedScan[];
  variables: RecentValues[];
}

export interface RecentValues {
  evaluateName: string;
  /** The text of the current value. */
  value: string;
  /** The scans in which the value changed. */
  points: Point[];
  /** The number of the current value. Absent for a value without one. */
  current?: number;
}

/** What a variable holds from a scan on, until its next point. */
export interface Point {
  scan: ScanNumber;
  /** What a chart draws. Absent for a value without a number. */
  number?: number;
  text: string;
}

/** A program whose server answers the two requests. */
export interface VariableHistorySource {
  /** Whether the server answers while the program runs. Otherwise it answers
   *  only while the program is stopped. */
  answersWhileRunning: boolean;
  variableList(): Promise<VariableList>;
  variableHistory(args: VariableHistoryArguments): Promise<VariableHistory>;
}

/** Sends a request, to the language server or to a debug adapter. */
export type SendRequest = (method: string, params: unknown) => PromiseLike<unknown>;

/** The source that `send` sends the requests to. */
export function createVariableHistorySource(send: SendRequest, answersWhileRunning: boolean): VariableHistorySource {
  return {
    answersWhileRunning,
    variableList: async () => await send('ironplc/variableList', {}) as VariableList,
    variableHistory: async args => await send('ironplc/variableHistory', args) as VariableHistory,
  };
}

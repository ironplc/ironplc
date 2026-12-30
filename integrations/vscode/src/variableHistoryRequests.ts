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
  scans: [ScanNumber, ProgramTimeMs][];
  variables: RecentValues[];
}

export interface RecentValues {
  evaluateName: string;
  /** The text of the current value. */
  value: string;
  /** The scans in which the value changed. */
  points: { scan: ScanNumber; number?: number; text: string }[];
  /** The number of the current value. Absent for a value without one. */
  current?: number;
}

/** A program whose server answers the two requests. */
export interface VariableHistorySource {
  variableList(): Promise<VariableList>;
  variableHistory(args: VariableHistoryArguments): Promise<VariableHistory>;
}

/** The source that `send` sends requests to, which can be the language client
 *  or a debug session. */
export function createVariableHistorySource(
  send: (method: string, params: unknown) => PromiseLike<unknown>,
): VariableHistorySource {
  return {
    variableList: async () => await send('ironplc/variableList', {}) as VariableList,
    variableHistory: async args => await send('ironplc/variableHistory', args) as VariableHistory,
  };
}

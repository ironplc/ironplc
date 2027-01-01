import { LanguageClientLike } from '../../iplcEditorLogic';
import { RunResult } from '../../runSession';
import {
  Point,
  RecordedScan,
  VariableHistory,
  VariableHistoryArguments,
  VariableList,
} from '../../variableHistoryRequests';

/**
 * A language server that runs a program with a counter `n`, which counts the
 * scans, and a flag `on`.
 */
export class FakeServer implements LanguageClientLike {
  historyId = 1;
  scan = 0;
  /** The most scans that it keeps. */
  capacity = 200;
  /** What it answers when asked to run a program. */
  runResult: RunResult = { ok: true };
  /** Whether a step waits until `answerStep` answers it. */
  holdSteps = false;
  readonly requests: { method: string; params: unknown }[] = [];

  private heldStep: ((result: RunResult) => void) | undefined;

  isRunning(): boolean {
    return true;
  }

  onDidChangeState(): { dispose(): void } {
    return { dispose: () => {} };
  }

  async sendRequest(method: string, params: unknown): Promise<unknown> {
    this.requests.push({ method, params });
    switch (method) {
      case 'ironplc/run':
        return this.runResult;
      case 'ironplc/step':
        this.scan++;
        return this.holdSteps ? new Promise(resolve => this.heldStep = resolve) : { ok: true };
      case 'ironplc/variableList':
        return this.list();
      case 'ironplc/variableHistory':
        return this.history(params as VariableHistoryArguments);
      default:
        return { ok: true };
    }
  }

  answerStep(result: RunResult): void {
    this.heldStep!(result);
  }

  /** How many requests for `method` it got. */
  count(method: string): number {
    return this.requests.filter(request => request.method === method).length;
  }

  /** The arguments of the requests for values, oldest first. */
  get asked(): VariableHistoryArguments[] {
    return this.requests
      .filter(({ method }) => method === 'ironplc/variableHistory')
      .map(({ params }) => params as VariableHistoryArguments);
  }

  private list(): VariableList {
    return {
      historyId: this.historyId,
      capacity: this.capacity,
      variables: [
        { evaluateName: 'n', name: 'n', typeName: 'DINT', chart: 'line' },
        { evaluateName: 'on', name: 'on', typeName: 'BOOL', chart: 'stepped' },
      ],
    };
  }

  private history({ evaluateNames, after }: VariableHistoryArguments): VariableHistory {
    const firstScan = Math.max(0, this.scan + 1 - this.capacity);
    const isWhole = after === undefined || after < firstScan;
    const scans = Array.from({ length: this.scan + 1 }, (_, i): RecordedScan => [i, i * 100])
      .slice(isWhole ? firstScan : after + 1);
    const points = new Map<string, Point[]>([
      ['n', scans.map(([scan]) => ({ scan, number: scan, text: String(scan) }))],
      ['on', isWhole ? [{ scan: firstScan, number: 1, text: 'TRUE' }] : []],
    ]);
    const values = new Map([['n', String(this.scan)], ['on', 'TRUE']]);
    return {
      historyId: this.historyId,
      firstScan,
      scans,
      variables: evaluateNames.map(evaluateName => ({
        evaluateName,
        value: values.get(evaluateName)!,
        points: points.get(evaluateName)!,
      })),
    };
  }
}

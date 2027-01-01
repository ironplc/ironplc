import { ListedVariable, Point, ProgramTimeMs, RecordedScan } from './variableHistoryRequests';

/** How high a sparkline is at a scan: 0 is its lower edge and 1 its upper one.
 *  `null` is a gap. */
export type Height = number | null;

/** What a sparkline draws (specs/design/variable-history.md §4.4). */
export interface SparklineShape {
  /** The program times at its left and its right end. */
  timeAxis: [ProgramTimeMs, ProgramTimeMs];
  /** The program time of each recorded scan, and the height at it. */
  times: ProgramTimeMs[];
  heights: Height[];
}

/** The shape for a variable that has `points` in `scans`, which hold at most
 *  `capacity` scans. There is at least one of each. */
export function sparklineShape(
  variable: ListedVariable,
  points: Point[],
  scans: RecordedScan[],
  capacity: number,
): SparklineShape {
  const times = scans.map(([, time]) => time);
  return { timeAxis: timeAxis(times, capacity), times, heights: heights(variable, numbers(points, scans)) };
}

/** From the oldest scan to the newest one, or, until the history is full, to
 *  where that will be if the scans go on at the same pace. */
function timeAxis(times: ProgramTimeMs[], capacity: number): [ProgramTimeMs, ProgramTimeMs] {
  const start = times[0];
  const duration = times[times.length - 1] - start;
  const end = start + duration * ((capacity - 1) / (times.length - 1));
  // An axis needs a length, also when no program time has passed.
  return [start, end > start ? end : start + 1];
}

/** What the variable held in each scan, as a number. */
function numbers(points: Point[], scans: RecordedScan[]): (number | undefined)[] {
  let next = 0;
  return scans.map(([scan]) => {
    while (points[next]?.scan <= scan) {
      next++;
    }
    return points[next - 1]?.number;
  });
}

function heights({ typeName }: ListedVariable, values: (number | undefined)[]): Height[] {
  const known = values.filter((value): value is number => value !== undefined);
  const [lowest, highest] = typeName === 'BOOL'
    ? [0, 1]
    : known.reduce(([low, high], value) => [Math.min(low, value), Math.max(high, value)], [Infinity, -Infinity]);
  // Halved, because the range of an LREAL can be longer than the largest one.
  const range = highest / 2 - lowest / 2;
  return values.map((value) => {
    if (value === undefined) {
      return null;
    }
    return range > 0 ? (value / 2 - lowest / 2) / range : 0.5;
  });
}

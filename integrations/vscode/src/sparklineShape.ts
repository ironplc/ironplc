import { ListedVariable, Point, ProgramTimeMs, RecentValues, RecordedScan } from './variableHistoryRequests';

/** How high a sparkline is at a scan: 0 is its lower edge and 1 its upper one.
 *  `null` is a gap. */
export type Height = number | null;

/** What a sparkline draws (specs/design/variable-history.md §4.4). */
export interface SparklineShape {
  /** The program times at its left and its right end. */
  timeAxis: [ProgramTimeMs, ProgramTimeMs];
  scans: RecordedScan[];
  /** The height at each scan. */
  heights: Height[];
  /** What the variable held in each scan, as text. */
  texts: string[];
  /** The height of the current value, if it is from a scan that did not
   *  complete. */
  unfinished: Height;
}

/** The shape for a variable that had the values `recent` in `scans`, which hold
 *  at most `capacity` scans. There is at least one scan. */
export function sparklineShape(
  { typeName }: ListedVariable,
  { value, current, points }: RecentValues,
  scans: RecordedScan[],
  capacity: number,
): SparklineShape {
  const held = heldIn(scans, points);
  const isUnfinished = value !== held[held.length - 1].text;
  const numbers = [...held.map(point => point.number), isUnfinished ? current : undefined];
  const allHeights = heights(typeName, numbers);
  return {
    timeAxis: timeAxis(scans, capacity),
    scans,
    heights: allHeights.slice(0, -1),
    texts: held.map(point => point.text),
    unfinished: allHeights[scans.length],
  };
}

/** From the oldest scan to the newest one, or, until the history is full, to
 *  where that will be if the scans go on at the same pace. */
function timeAxis(scans: RecordedScan[], capacity: number): [ProgramTimeMs, ProgramTimeMs] {
  const [, start] = scans[0];
  const duration = scans[scans.length - 1][1] - start;
  const end = start + duration * ((capacity - 1) / (scans.length - 1));
  // An axis needs a length, also when no program time has passed.
  return [start, end > start ? end : start + 1];
}

/** The point that says what the variable held, for each scan. */
function heldIn(scans: RecordedScan[], points: Point[]): Point[] {
  let next = 1;
  return scans.map(([scan]) => {
    while (points[next]?.scan <= scan) {
      next++;
    }
    return points[next - 1];
  });
}

function heights(typeName: string, numbers: (number | undefined)[]): Height[] {
  const known = numbers.filter((number): number is number => number !== undefined);
  const [lowest, highest] = typeName === 'BOOL'
    ? [0, 1]
    : known.reduce(([low, high], number) => [Math.min(low, number), Math.max(high, number)], [Infinity, -Infinity]);
  // Halved, because the range of an LREAL can be longer than the largest one.
  const range = highest / 2 - lowest / 2;
  return numbers.map((number) => {
    if (number === undefined) {
      return null;
    }
    return range > 0 ? (number / 2 - lowest / 2) / range : 0.5;
  });
}

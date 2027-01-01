import { ListedVariable, Point, ProgramTimeMs, RecordedScan } from './variableHistoryRequests';

/** The units for a length of time, the longest first. */
const TIME_UNITS: [ProgramTimeMs, string][] = [
  [86_400_000, 'd'],
  [3_600_000, 'h'],
  [60_000, 'min'],
  [1000, 's'],
  [0, 'ms'],
];

/** What the sparklines cover, such as *200 scans (20 s)*. */
export function coverageText(scans: RecordedScan[]): string {
  if (scans.length === 0) {
    return '';
  }
  const duration = scans[scans.length - 1][1] - scans[0][1];
  const covered = `${countOf(scans)} (${durationText(duration)})`;
  return areConsecutive(scans) ? covered : `${covered}. Changes between samples are not shown.`;
}

/** Which scan it is, and its program time, such as *Scan 231 (23.1 s)*. */
export function scanText([scan, time]: RecordedScan): string {
  // To the microsecond, because a division leaves digits that mean nothing.
  return `Scan ${scan} (${Number((time / 1000).toFixed(6))} s)`;
}

/**
 * What the sparkline of a variable shows, for a person who cannot see it: *10
 * changes in 200 scans, from FALSE to TRUE, last changed 3 scans ago*.
 *
 * `points` starts with the value in the oldest scan, which is no change.
 */
export function sparklineText({ typeName }: ListedVariable, points: Point[], scans: RecordedScan[]): string {
  const changes = points.length - 1;
  if (changes === 0) {
    return `No changes in ${countOf(scans)}`;
  }

  const lastChange = points[changes].scan;
  const since = scans.filter(([scan]) => scan > lastChange);
  return [
    `${count(changes, 'change')} in ${countOf(scans)}`,
    // A string has a number only to tell it from others, so it has no range.
    ...typeName === 'STRING' || typeName === 'WSTRING' ? [differentValues(points)] : range(points),
    since.length === 0 ? `last changed in the newest ${unitOf(scans)}` : `last changed ${count(since.length, unitOf(scans))} ago`,
  ].join(', ');
}

function differentValues(points: Point[]): string {
  return `${new Set(points.map(({ text }) => text)).size} different values`;
}

/** The lowest and the highest value, if any has a number. */
function range(points: Point[]): string[] {
  const byNumber = points.filter(({ number }) => number !== undefined).sort((a, b) => a.number! - b.number!);
  return byNumber.length === 0 ? [] : [`from ${byNumber[0].text} to ${byNumber[byNumber.length - 1].text}`];
}

/** With two digits, because it says how much there is to see and measures
 *  nothing. */
function durationText(duration: ProgramTimeMs): string {
  const [length, unit] = TIME_UNITS.find(([length]) => duration >= length)!;
  return `${Number((duration / (length || 1)).toPrecision(2))} ${unit}`;
}

/** Whether no scan between the recorded ones is missing. */
function areConsecutive(scans: RecordedScan[]): boolean {
  return scans[scans.length - 1][0] - scans[0][0] === scans.length - 1;
}

function unitOf(scans: RecordedScan[]): string {
  return areConsecutive(scans) ? 'scan' : 'sample';
}

function countOf(scans: RecordedScan[]): string {
  return count(scans.length, unitOf(scans));
}

function count(number: number, thing: string): string {
  return `${number} ${thing}${number === 1 ? '' : 's'}`;
}

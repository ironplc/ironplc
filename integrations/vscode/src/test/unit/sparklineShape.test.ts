import * as assert from 'assert';
import { sparklineShape } from '../../sparklineShape';
import { ListedVariable, Point, RecentValues, RecordedScan } from '../../variableHistoryRequests';

/** The scans from `first` on, one every 100 ms, as many as there are numbers. */
function scansFrom(first: number, count: number): RecordedScan[] {
  return Array.from({ length: count }, (_, i) => [first + i, (first + i) * 100]);
}

function variable(typeName: string): ListedVariable {
  return { evaluateName: 'x', name: 'x', typeName, chart: 'line' };
}

/** A point in each scan, from scan 0 on. */
function pointsOf(numbers: (number | undefined)[]): Point[] {
  return numbers.map((number, scan) => ({ scan, number, text: String(number) }));
}

/** A variable that still holds what it held at its last point. */
function recent(points: Point[]): RecentValues {
  const { text, number } = points[points.length - 1];
  return { evaluateName: 'x', value: text, current: number, points };
}

/** The heights of a variable that has `numbers` in its scans. */
function heightsOf(numbers: (number | undefined)[], typeName = 'LREAL') {
  return sparklineShape(variable(typeName), recent(pointsOf(numbers)), scansFrom(0, numbers.length), 200).heights;
}

/** The axis for scans at these program times. */
function timeAxisOf(times: number[], capacity: number) {
  const scans = times.map((time, scan): RecordedScan => [scan, time]);
  return sparklineShape(variable('INT'), recent(pointsOf([1])), scans, capacity).timeAxis;
}

suite('sparklineShape', () => {
  test('sparklineShape_when_numbers_differ_then_spans_lowest_to_highest', () => {
    assert.deepStrictEqual(heightsOf([10, -10, 0, 5]), [1, 0, 0.5, 0.75]);
  });

  test('sparklineShape_when_number_never_changes_then_at_mid_height', () => {
    assert.deepStrictEqual(heightsOf([7, 7]), [0.5, 0.5]);
    assert.deepStrictEqual(heightsOf([0]), [0.5]);
  });

  test('sparklineShape_when_bool_never_changes_then_at_its_own_height', () => {
    assert.deepStrictEqual(heightsOf([1, 1], 'BOOL'), [1, 1]);
    assert.deepStrictEqual(heightsOf([0, 0], 'BOOL'), [0, 0]);
  });

  test('sparklineShape_when_no_number_then_gap', () => {
    assert.deepStrictEqual(heightsOf([undefined, 1, undefined, 3]), [null, 0, null, 1]);
    assert.deepStrictEqual(heightsOf([undefined, undefined]), [null, null]);
  });

  test('sparklineShape_when_numbers_are_the_largest_then_heights_are_finite', () => {
    assert.deepStrictEqual(heightsOf([-Number.MAX_VALUE, 0, Number.MAX_VALUE]), [0, 0.5, 1]);
  });

  test('sparklineShape_when_scan_has_no_point_then_holds_value_of_scan_before', () => {
    const points = [{ scan: 5, number: 0, text: '0' }, { scan: 12, number: 1, text: '1' }];

    const { scans, heights, texts } = sparklineShape(variable('INT'), recent(points), scansFrom(10, 4), 4);

    assert.deepStrictEqual(scans, [[10, 1000], [11, 1100], [12, 1200], [13, 1300]]);
    assert.deepStrictEqual(heights, [0, 0, 1, 1]);
    assert.deepStrictEqual(texts, ['0', '0', '1', '1']);
  });

  test('sparklineShape_when_value_is_from_newest_scan_then_nothing_unfinished', () => {
    const { unfinished } = sparklineShape(variable('INT'), recent(pointsOf([1, 2])), scansFrom(0, 2), 200);

    assert.strictEqual(unfinished, null);
  });

  test('sparklineShape_when_scan_did_not_complete_then_its_value_is_in_range', () => {
    const values = { ...recent(pointsOf([0, 1])), value: '4', current: 4 };

    const { unfinished, heights } = sparklineShape(variable('INT'), values, scansFrom(0, 2), 200);

    assert.strictEqual(unfinished, 1);
    assert.deepStrictEqual(heights, [0, 0.25]);
  });

  test('sparklineShape_when_unfinished_value_has_no_number_then_no_height', () => {
    const values = { ...recent(pointsOf([0, 1])), value: 'NaN', current: undefined };

    assert.strictEqual(sparklineShape(variable('REAL'), values, scansFrom(0, 2), 200).unfinished, null);
  });

  test('sparklineShape_when_history_is_full_then_axis_ends_at_newest_scan', () => {
    assert.deepStrictEqual(timeAxisOf([100, 200, 300, 450], 4), [100, 450]);
  });

  test('sparklineShape_when_history_is_not_full_then_axis_as_long_as_a_full_one', () => {
    assert.deepStrictEqual(timeAxisOf([0, 100, 200], 200), [0, 19_900]);
    assert.deepStrictEqual(timeAxisOf([0, 50, 200], 5), [0, 400]);
  });

  test('sparklineShape_when_no_time_has_passed_then_axis_has_a_length', () => {
    assert.deepStrictEqual(timeAxisOf([700], 200), [700, 701]);
    assert.deepStrictEqual(timeAxisOf([700, 700], 200), [700, 701]);
    assert.deepStrictEqual(timeAxisOf([700], 1), [700, 701]);
  });
});

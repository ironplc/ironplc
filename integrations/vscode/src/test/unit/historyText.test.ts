import * as assert from 'assert';
import { coverageText, scanText, sparklineText } from '../../historyText';
import { ListedVariable, Point, RecordedScan } from '../../variableHistoryRequests';

/** `count` scans from scan `first` on, one every `interval` ms. */
function scans(count: number, interval = 100, first = 0): RecordedScan[] {
  return Array.from({ length: count }, (_, i) => [first + i, (first + i) * interval]);
}

/** Every other scan of the program. */
function samples(count: number): RecordedScan[] {
  return Array.from({ length: count }, (_, i) => [i * 2, i * 100]);
}

function variable(typeName: string): ListedVariable {
  return { evaluateName: 'x', name: 'x', typeName, chart: 'line' };
}

/** A point in each scan, from scan 0 on. */
function pointsOf(...values: [string, number?][]): Point[] {
  return values.map(([text, number], scan) => ({ scan, number, text }));
}

suite('coverageText', () => {
  test('coverageText_when_no_scan_then_empty', () => {
    assert.strictEqual(coverageText([]), '');
  });

  test('coverageText_when_scans_are_consecutive_then_counts_scans', () => {
    assert.strictEqual(coverageText(scans(200)), '200 scans (20 s)');
    assert.strictEqual(coverageText(scans(200, 100, 5000)), '200 scans (20 s)');
    assert.strictEqual(coverageText(scans(1)), '1 scan (0 ms)');
  });

  test('coverageText_when_scans_are_missing_then_counts_samples_and_says_so', () => {
    assert.strictEqual(coverageText(samples(3)), '3 samples (200 ms). Changes between samples are not shown.');
  });

  test('coverageText_when_duration_differs_then_unit_fits', () => {
    const duration = (ms: number) => coverageText([[0, 0], [1, ms]]);

    assert.strictEqual(duration(0.25), '2 scans (0.25 ms)');
    assert.strictEqual(duration(999), '2 scans (1000 ms)');
    assert.strictEqual(duration(1000), '2 scans (1 s)');
    assert.strictEqual(duration(1540), '2 scans (1.5 s)');
    assert.strictEqual(duration(60_000), '2 scans (1 min)');
    assert.strictEqual(duration(5_400_000), '2 scans (1.5 h)');
    assert.strictEqual(duration(172_800_000), '2 scans (2 d)');
  });
});

suite('scanText', () => {
  test('scanText_when_scan_then_number_and_program_time', () => {
    assert.strictEqual(scanText([0, 0]), 'Scan 0 (0 s)');
    assert.strictEqual(scanText([231, 23_100]), 'Scan 231 (23.1 s)');
    assert.strictEqual(scanText([2_000_000, 200_000_000]), 'Scan 2000000 (200000 s)');
  });

  test('scanText_when_time_has_a_fraction_then_to_the_microsecond', () => {
    assert.strictEqual(scanText([1, 0.25]), 'Scan 1 (0.00025 s)');
    assert.strictEqual(scanText([1, 1100.1 + 2200.2]), 'Scan 1 (3.3003 s)');
  });
});

suite('sparklineText', () => {
  test('sparklineText_when_value_changed_then_count_range_and_last_change', () => {
    const points = pointsOf(['FALSE', 0], ['TRUE', 1], ['FALSE', 0]);

    assert.strictEqual(
      sparklineText(variable('BOOL'), points, scans(6)),
      '2 changes in 6 scans, from FALSE to TRUE, last changed 3 scans ago',
    );
  });

  test('sparklineText_when_numbers_have_more_digits_then_orders_by_number', () => {
    const points = pointsOf(['10', 10], ['9', 9], ['-2', -2], ['5', 5]);

    assert.strictEqual(
      sparklineText(variable('INT'), points, scans(5)),
      '3 changes in 5 scans, from -2 to 10, last changed 1 scan ago',
    );
  });

  test('sparklineText_when_changed_in_newest_scan_then_says_so', () => {
    assert.strictEqual(
      sparklineText(variable('INT'), pointsOf(['1', 1], ['2', 2]), scans(2)),
      '1 change in 2 scans, from 1 to 2, last changed in the newest scan',
    );
  });

  test('sparklineText_when_value_never_changed_then_says_so', () => {
    assert.strictEqual(sparklineText(variable('INT'), pointsOf(['1', 1]), scans(200)), 'No changes in 200 scans');
  });

  for (const typeName of ['STRING', 'WSTRING']) {
    test(`sparklineText_when_${typeName.toLowerCase()}_then_number_of_different_values`, () => {
      const points = pointsOf(['\'a\'', 0], ['\'b\'', 1], ['\'a\'', 0], ['\'c\'', 2]);

      assert.strictEqual(
        sparklineText(variable(typeName), points, scans(4)),
        '3 changes in 4 scans, 3 different values, last changed in the newest scan',
      );
    });
  }

  test('sparklineText_when_some_value_has_no_number_then_range_of_the_others', () => {
    assert.strictEqual(
      sparklineText(variable('REAL'), pointsOf(['NaN'], ['1.5', 1.5], ['NaN'], ['0.5', 0.5]), scans(4)),
      '3 changes in 4 scans, from 0.5 to 1.5, last changed in the newest scan',
    );
  });

  test('sparklineText_when_no_value_has_a_number_then_no_range', () => {
    assert.strictEqual(
      sparklineText(variable('REAL'), pointsOf(['NaN'], ['+Inf']), scans(2)),
      '1 change in 2 scans, last changed in the newest scan',
    );
  });

  test('sparklineText_when_scans_are_missing_then_counts_samples', () => {
    const points = [{ scan: 0, number: 1, text: '1' }, { scan: 2, number: 2, text: '2' }];

    assert.strictEqual(
      sparklineText(variable('INT'), points, samples(5)),
      '1 change in 5 samples, from 1 to 2, last changed 3 samples ago',
    );
  });
});

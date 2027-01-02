import * as assert from 'assert';
import * as path from 'path';
import { Browser, chromium, Page } from 'playwright';
import { ViewUpdate } from '../../variableHistoryModel';
import { PageMessage, variableHistoryPage } from '../../variableHistoryPage';
import { ListedVariable, RecentValues, RecordedScan } from '../../variableHistoryRequests';

const ORIGIN = 'https://page.test';
const BUILT_FILES = path.join(__dirname, '../../webview');

/** The page as VS Code opens it: the built files, under the policy that the
 *  page itself sets, with a stand-in for VS Code that keeps the messages. */
async function openPage(browser: Browser): Promise<{ page: Page; problems: string[] }> {
  const page = await browser.newPage({ viewport: { width: 600, height: 200 } });
  const problems: string[] = [];
  page.on('console', message => problems.push(message.text()));
  page.on('pageerror', error => problems.push(error.message));

  await page.route(`${ORIGIN}/**`, route => route.fulfill({
    path: path.join(BUILT_FILES, path.basename(route.request().url())),
  }));
  await page.route(`${ORIGIN}/`, route => route.fulfill({
    contentType: 'text/html',
    body: variableHistoryPage({
      scriptUri: `${ORIGIN}/variableHistory.js`,
      styleUri: `${ORIGIN}/variableHistory.css`,
      styleSource: ORIGIN,
      nonce: 'abc',
    }),
  }));
  await page.addInitScript(`
    window.messages = [];
    window.acquireVsCodeApi = () => ({ postMessage: message => window.messages.push(message) });
  `);
  await page.goto(`${ORIGIN}/`);
  await setLineColor(page, 'rgb(0, 0, 255)');
  return { page, problems };
}

/** Sets the colour that the theme gives to the line of a chart. */
async function setLineColor(page: Page, color: string): Promise<void> {
  await page.evaluate(`document.documentElement.style.setProperty('--vscode-charts-blue', '${color}')`);
}

/** Sends an update to the page, and waits until the page has shown it. */
async function send(page: Page, update: Partial<ViewUpdate>): Promise<void> {
  const all: ViewUpdate = {
    program: 'main.st',
    state: 'Running',
    values: [],
    isOutdated: false,
    scans: scans(1),
    capacity: 200,
    ...update,
  };
  // The page listens already, so this listener hears the message after it.
  await page.evaluate(`new Promise((done) => {
    window.addEventListener('message', () => done(), { once: true });
    window.postMessage(${JSON.stringify(all)});
  })`);
}

/** Waits until the page says that the rows on screen are those that `expected`
 *  accepts. */
async function waitForOnScreen(page: Page, expected: (evaluateNames: string[]) => boolean): Promise<void> {
  const deadline = Date.now() + 5000;
  let last: PageMessage | undefined;
  while (Date.now() < deadline) {
    last = await page.evaluate('window.messages[window.messages.length - 1]') as PageMessage;
    if (last.type === 'onScreen' && expected(last.evaluateNames)) {
      return;
    }
    await page.waitForTimeout(20);
  }
  assert.fail(`The last message is ${JSON.stringify(last)}`);
}

function variable(name: string, typeName = 'DINT'): ListedVariable {
  return { evaluateName: name, name, typeName, chart: 'line' };
}

function recent(evaluateName: string, value: string): RecentValues {
  return { evaluateName, value, points: [{ scan: 0, text: value }] };
}

/** `count` scans, one every 100 ms. */
function scans(count: number): RecordedScan[] {
  return Array.from({ length: count }, (_, i) => [i, i * 100]);
}

/** What shows a variable `x` that has `numbers` in its scans. */
function history(numbers: (number | undefined)[], chart: ListedVariable['chart'] = 'line'): Partial<ViewUpdate> {
  const points = numbers.map((number, scan) => ({ scan, number, text: String(number) }));
  return {
    variables: [{ ...variable('x'), chart }],
    values: [{ evaluateName: 'x', value: '', points }],
    scans: scans(numbers.length),
    capacity: numbers.length,
  };
}

/** What is painted in a column of a sparkline: the highest and the lowest
 *  pixel, or nothing. */
type Column = { top: number; bottom: number } | null;

/** The columns of the first sparkline, and the colour of its line. */
async function painted(page: Page): Promise<{ columns: Column[]; color: string }> {
  await page.locator('canvas').first().waitFor();
  // The page hears of a new size in the first frame, and has painted by the next.
  return page.evaluate(`new Promise(done => requestAnimationFrame(() => requestAnimationFrame(() => {
    const canvas = document.querySelector('canvas');
    const copy = new OffscreenCanvas(canvas.width, canvas.height).getContext('2d', { willReadFrequently: true });
    copy.drawImage(canvas, 0, 0);
    const { data, width, height } = copy.getImageData(0, 0, canvas.width, canvas.height);
    const isPainted = (x, y) => data[(y * width + x) * 4 + 3] > 40;
    const columns = Array.from({ length: width }, (_, x) => {
      const pixels = Array.from({ length: height }, (_, y) => y).filter(y => isPainted(x, y));
      return pixels.length ? { top: pixels[0], bottom: pixels[pixels.length - 1] } : null;
    });
    let opaque = 0;
    for (let i = 0; i < data.length; i += 4) {
      opaque = data[i + 3] > data[opaque + 3] ? i : opaque;
    }
    done({ columns, color: 'rgb(' + Array.from(data.slice(opaque, opaque + 3)).join(', ') + ')' });
  })))`);
}

/** The number of listeners on the window, where every chart has some. */
async function windowListeners(page: Page): Promise<number> {
  const devTools = await page.context().newCDPSession(page);
  const { result } = await devTools.send('Runtime.evaluate', { expression: 'window' });
  const { listeners } = await devTools.send('DOMDebugger.getEventListeners', { objectId: result.objectId! });
  return listeners.length;
}

/** The parts of a sparkline, from 0 to 1, that have something painted in them. */
function paintedParts(columns: Column[]): [number, number][] {
  const parts: [number, number][] = [];
  columns.forEach((column, x) => {
    if (column && !columns[x - 1]) {
      parts.push([x / columns.length, x / columns.length]);
    }
    if (column) {
      parts[parts.length - 1][1] = (x + 1) / columns.length;
    }
  });
  return parts.map(([from, to]) => [Number(from.toFixed(1)), Number(to.toFixed(1))]);
}

/** Moves the mouse to a part, from 0 to 1, of the first sparkline. */
async function pointAt(page: Page, part: number): Promise<void> {
  const { x, y, width, height } = (await page.locator('canvas').first().boundingBox())!;
  await page.mouse.move(x + part * width, y + height / 2);
}

/** What the box beside the mouse pointer says, or nothing if there is none. */
async function hoverTexts(page: Page): Promise<string[]> {
  return page.locator('.hover:visible div').allTextContents();
}

function rowTexts(page: Page): Promise<string[][]> {
  return page.locator('tbody tr').all()
    .then(rows => Promise.all(rows.map(row => row.locator('th, td').allTextContents())));
}

suite('Variable History page', () => {
  let browser: Browser;
  let page: Page;
  let problems: string[];

  suiteSetup(async function () {
    // The first start after an install takes seconds, and later ones do not.
    this.timeout(30_000);
    browser = await chromium.launch();
  });
  suiteTeardown(() => browser.close());

  setup(async () => {
    ({ page, problems } = await openPage(browser));
  });
  teardown(async () => {
    await page.close();
    assert.deepStrictEqual(problems, [], 'The browser reports an error or a violation of the policy');
  });

  test('page_when_no_program_then_says_so_and_asks_for_everything', async () => {
    assert.ok(await page.getByText('Run or debug a program to see its variables.').isVisible());
    assert.strictEqual(await page.getByRole('table').isVisible(), false);
    assert.deepStrictEqual(await page.evaluate('window.messages'), [{ type: 'ready' }]);
  });

  test('page_when_program_then_shows_header_and_rows', async () => {
    await send(page, {
      variables: [variable('n'), variable('on', 'BOOL')],
      values: [recent('on', 'TRUE'), recent('n', '7')],
    });

    assert.strictEqual(await page.locator('header').innerText(), 'main.st Running 1 scan (0 ms)');
    assert.deepStrictEqual(await rowTexts(page), [['n DINT', '7', ''], ['on BOOL', 'TRUE', '']]);
    assert.strictEqual(await page.locator('#hint').isVisible(), false);
  });

  test('page_when_value_changes_then_keeps_row_and_other_values', async () => {
    await send(page, {
      variables: [variable('n'), variable('m')],
      values: [recent('n', '1'), recent('m', '5')],
    });
    const row = await page.locator('tbody tr').first().elementHandle();

    await send(page, { values: [recent('n', '2')] });

    assert.strictEqual(await row!.textContent(), 'n DINT2');
    assert.deepStrictEqual(await rowTexts(page), [['n DINT', '2', ''], ['m DINT', '5', '']]);
  });

  test('page_when_only_some_rows_known_then_others_have_nothing', async () => {
    const drawn = history([1, 2, 3]);
    await send(page, {
      ...drawn,
      variables: [...drawn.variables!, variable('y')],
      values: [...drawn.values!, recent('y', '5')],
    });
    await page.locator('canvas').nth(0).waitFor();

    await send(page, { known: ['y'] });

    assert.deepStrictEqual(await rowTexts(page), [['x DINT', '', ''], ['y DINT', '5', '']]);
    const pictures = page.locator('[role=img]');
    const labels = await pictures.evaluateAll(all => all.map(picture => picture.ariaLabel));
    assert.deepStrictEqual(labels, [null, 'No changes in 3 scans']);
    assert.strictEqual(await pictures.nth(0).locator('canvas').count(), 0);
    assert.strictEqual(await pictures.nth(1).locator('canvas').count(), 1);
  });

  test('page_when_values_outdated_then_dims_rows_and_not_header', async () => {
    const opacities = () => page.evaluate(`['header', 'tbody'].map(element =>
      getComputedStyle(document.querySelector(element)).opacity)`);
    await send(page, { variables: [variable('n')], values: [recent('n', '1')] });
    assert.deepStrictEqual(await opacities(), ['1', '1']);

    await send(page, { isOutdated: true });
    assert.deepStrictEqual(await opacities(), ['1', '0.5']);

    await send(page, { state: 'Paused' });
    assert.deepStrictEqual(await opacities(), ['1', '1']);
  });

  test('page_when_program_never_stopped_then_says_when_variables_appear', async () => {
    const text = page.getByText('The variables appear when the program stops, such as at a breakpoint.');
    await send(page, { variables: [], isOutdated: true });
    assert.strictEqual(await text.isVisible(), true);

    await send(page, { state: 'Paused', variables: [variable('n')], values: [recent('n', '1')] });
    assert.strictEqual(await text.isVisible(), false);

    await send(page, { isOutdated: true });
    assert.strictEqual(await text.isVisible(), false);
  });

  test('page_when_value_stays_then_keeps_selection', async () => {
    const values = [recent('n', '12345')];
    await send(page, { variables: [variable('n')], values });
    await page.locator('td').first().selectText();

    await send(page, { values });

    assert.strictEqual(await page.evaluate('window.getSelection().toString()'), '12345');
  });

  test('page_when_value_gets_longer_then_columns_stay', async () => {
    await send(page, { variables: [variable('n')], values: [recent('n', '1')] });
    const before = await page.locator('td').first().boundingBox();

    await send(page, { values: [recent('n', 'x'.repeat(200))] });

    const after = await page.locator('td').first().boundingBox();
    assert.deepStrictEqual([after!.x, after!.width], [before!.x, before!.width]);
  });

  test('page_when_next_program_then_replaces_rows_and_error', async () => {
    await send(page, { variables: [variable('old')], state: 'Stopped at a fault', error: 'Divide by zero' });
    assert.ok(await page.getByText('Divide by zero').isVisible());

    await send(page, { program: 'next.st', variables: [variable('new')] });

    assert.strictEqual(await page.locator('header').innerText(), 'next.st Running 1 scan (0 ms)');
    assert.deepStrictEqual(await rowTexts(page), [['new DINT', '', '']]);
  });

  test('page_when_text_looks_like_markup_then_shows_it_as_text', async () => {
    const markup = '<img src=x onerror=alert(1)><script>alert(1)</script>';
    await send(page, {
      program: markup,
      state: markup,
      error: markup,
      variables: [{ evaluateName: 'x', name: markup, typeName: markup }],
      values: [recent('x', markup)],
    });

    assert.deepStrictEqual(await rowTexts(page), [[`${markup} ${markup}`, markup, '']]);
    assert.strictEqual(await page.locator('img').count(), 0);
    assert.strictEqual(await page.locator('script').count(), 1);
  });

  test('page_when_message_from_other_origin_then_ignores_it', async () => {
    await page.evaluate(`window.dispatchEvent(new MessageEvent('message', {
      origin: 'https://other.test',
      data: { program: 'other.st', state: 'Running', values: [] },
    }))`);

    assert.strictEqual(await page.locator('header').isVisible(), false);
  });

  test('page_when_scrolled_then_reports_rows_on_screen_and_keeps_header', async () => {
    const names = Array.from({ length: 100 }, (_, i) => `v${i}`);
    await send(page, { variables: names.map(name => variable(name)) });
    await waitForOnScreen(page, shown => shown.includes('v0') && !shown.includes('v99'));

    await page.locator('tbody tr').last().scrollIntoViewIfNeeded();

    await waitForOnScreen(page, shown => shown.includes('v99') && !shown.includes('v0'));
    assert.strictEqual((await page.locator('header').boundingBox())!.y, 0);
  });

  test('page_when_program_starts_over_then_reports_rows_of_new_list', async () => {
    await send(page, { variables: [variable('a'), variable('b')] });
    await waitForOnScreen(page, shown => shown.join() === 'a,b');

    await send(page, { variables: [variable('b'), variable('c')] });

    await waitForOnScreen(page, shown => shown.join() === 'b,c');
  });

  test('page_when_scans_arrive_then_header_says_what_they_cover', async () => {
    await send(page, { state: 'Did not start', scans: [] });
    assert.strictEqual(await page.locator('#coverage').textContent(), '');

    await send(page, { scans: scans(200) });
    assert.strictEqual(await page.locator('#coverage').textContent(), '200 scans (20 s)');
  });

  test('page_when_sparkline_then_says_what_it_shows', async () => {
    await send(page, history([1, 2, 3]));
    await page.getByRole('img', { name: '2 changes in 3 scans, from 1 to 3, last changed in the newest scan' }).waitFor();

    await send(page, { ...history([1, 2, 1]), variables: undefined });
    await page.getByRole('img', { name: '2 changes in 3 scans, from 1 to 2, last changed in the newest scan' }).waitFor();
  });

  test('page_when_type_has_no_number_then_draws_nothing', async () => {
    await send(page, {
      variables: [variable('n'), { evaluateName: 't', name: 't', typeName: 'TON' }],
      values: [recent('n', '7'), recent('t', '<TON>')],
    });
    await page.locator('canvas').waitFor();

    assert.strictEqual(await page.locator('tbody tr').first().locator('canvas').count(), 1);
    assert.strictEqual(await page.locator('canvas').count(), 1);
    assert.strictEqual(await page.getByRole('img').count(), 1);
  });

  test('page_when_values_change_then_redraws_same_canvas', async () => {
    await send(page, history([0, 0, 1]));
    const before = await painted(page);
    const canvas = await page.locator('canvas').elementHandle();

    await send(page, { ...history([0, 1, 1]), variables: undefined });

    assert.notDeepStrictEqual((await painted(page)).columns, before.columns);
    assert.ok(await canvas!.isVisible());
  });

  test('page_when_history_is_full_then_draws_from_edge_to_edge', async () => {
    await send(page, history([0, 1, 0, 1]));

    assert.deepStrictEqual(paintedParts((await painted(page)).columns), [[0, 1]]);
  });

  test('page_when_history_is_not_full_then_line_grows_from_left', async () => {
    await send(page, { ...history([0, 1, 0]), capacity: 5 });

    assert.deepStrictEqual(paintedParts((await painted(page)).columns), [[0, 0.5]]);
  });

  test('page_when_oldest_scans_are_dropped_then_draws_from_edge_to_edge', async () => {
    await send(page, history([0, 1, 0, 1]));
    await painted(page);

    await send(page, { ...history([0, 1, 0, 1]), variables: undefined, scans: scans(6).slice(2) });

    assert.deepStrictEqual(paintedParts((await painted(page)).columns), [[0, 1]]);
  });

  test('page_when_scans_have_no_number_then_leaves_gap', async () => {
    await send(page, history([0, 1, 2, undefined, undefined, undefined, undefined, undefined, 1, 0, 1]));

    assert.deepStrictEqual(paintedParts((await painted(page)).columns), [[0, 0.2], [0.8, 1]]);
  });

  test('page_when_scan_between_gaps_then_draws_point', async () => {
    await send(page, history(Array.from({ length: 200 }, (_, i) => i === 100 ? 5 : undefined)));

    assert.deepStrictEqual(paintedParts((await painted(page)).columns), [[0.5, 0.5]]);
  });

  test('page_when_value_stays_then_steps_only_for_stepped', async () => {
    await send(page, history([0, 1], 'stepped'));
    const stepped = (await painted(page)).columns;
    await send(page, history([0, 1], 'line'));
    const line = (await painted(page)).columns;

    const middle = Math.floor(stepped.length / 2);
    assert.strictEqual(stepped[middle]!.bottom, stepped[10]!.bottom);
    assert.ok(line[middle]!.bottom < line[10]!.bottom);
  });

  for (const chart of ['stepped', 'line'] as const) {
    test(`page_when_${chart}_pulse_lasts_one_scan_then_shows_at_60_pixels`, async () => {
      await page.setViewportSize({ width: 133, height: 400 });
      const pulseAt = (at: number) => Array.from({ length: 200 }, (_, i) => i === at ? 1 : 0);

      for (const at of [0, 1, 50, 77, 100, 123, 198, 199]) {
        await send(page, history(pulseAt(at), chart));
        const { columns } = await painted(page);
        assert.strictEqual(columns.length, 60);
        assert.ok(columns.some(column => column && column.top <= 3), `The pulse in scan ${at} does not show`);
      }
    });
  }

  test('page_when_theme_changes_then_takes_its_colour', async () => {
    await send(page, history([0, 0]));
    assert.strictEqual((await painted(page)).color, 'rgb(0, 0, 255)');

    await setLineColor(page, 'rgb(255, 0, 0)');
    await page.evaluate('document.body.className = "vscode-light"');

    assert.strictEqual((await painted(page)).color, 'rgb(255, 0, 0)');
  });

  test('page_when_panel_gets_wider_then_sparkline_does_too', async () => {
    await send(page, history([0, 1]));
    const before = (await painted(page)).columns.length;

    await page.setViewportSize({ width: 1200, height: 200 });

    const { columns } = await painted(page);
    assert.ok(columns.length > before * 1.9);
    assert.deepStrictEqual(paintedParts(columns), [[0, 1]]);
  });

  test('page_when_program_starts_over_then_lets_go_of_old_charts', async () => {
    await send(page, history([0, 1]));
    await painted(page);
    const before = await windowListeners(page);

    await send(page, history([0, 1]));
    await painted(page);

    assert.strictEqual(await windowListeners(page), before);
  });

  test('page_when_row_is_off_screen_then_has_no_canvas', async () => {
    const names = Array.from({ length: 100 }, (_, i) => `v${i}`);
    await send(page, { variables: names.map(name => variable(name)), values: names.map(name => recent(name, '1')) });
    await waitForOnScreen(page, shown => shown.includes('v0'));
    assert.strictEqual(await page.locator('tbody tr').last().locator('canvas').count(), 0);

    await page.locator('tbody tr').last().scrollIntoViewIfNeeded();
    await waitForOnScreen(page, shown => shown.includes('v99') && !shown.includes('v0'));

    assert.strictEqual(await page.locator('tbody tr').first().locator('canvas, .hover').count(), 0);
    assert.strictEqual(await page.locator('tbody tr').last().locator('canvas').count(), 1);

    await page.locator('tbody tr').first().scrollIntoViewIfNeeded();
    await waitForOnScreen(page, shown => shown.includes('v0'));

    assert.strictEqual(await page.locator('tbody tr').first().locator('canvas').count(), 1);
  });

  test('page_when_mouse_on_sparkline_then_says_scan_time_and_value', async () => {
    await send(page, history([5, 6, 7]));
    await painted(page);
    assert.deepStrictEqual(await hoverTexts(page), []);

    await pointAt(page, 0.1);
    assert.deepStrictEqual(await hoverTexts(page), ['Scan 0 (0 s)', '5']);
    await pointAt(page, 0.5);
    assert.deepStrictEqual(await hoverTexts(page), ['Scan 1 (0.1 s)', '6']);

    await page.mouse.move(1, 1);
    assert.deepStrictEqual(await hoverTexts(page), []);
  });

  test('page_when_mouse_on_sparkline_then_marks_point_and_box_is_below', async () => {
    await send(page, history([5, 6]));
    await pointAt(page, 0.5);

    const sparkline = (await page.locator('canvas').boundingBox())!;
    const box = (await page.locator('.hover').boundingBox())!;
    assert.strictEqual(box.y, sparkline.y + sparkline.height - 2);
    assert.ok(await page.locator('.u-cursor-pt').isVisible());
    assert.ok(await page.locator('.u-cursor-x').isVisible());
    assert.strictEqual(await page.locator('.u-cursor-y').isVisible(), false);
  });

  test('page_when_mouse_drags_over_sparkline_then_selects_nothing', async () => {
    await send(page, history([5, 6]));
    await pointAt(page, 0.2);

    await page.mouse.down();
    await pointAt(page, 0.6);

    assert.strictEqual(await page.evaluate('document.querySelector(".u-select").offsetWidth'), 0);
  });

  test('page_when_values_change_under_mouse_then_says_new_value', async () => {
    await send(page, history([5, 6, 7]));
    await pointAt(page, 0.5);

    await send(page, { ...history([5, 8, 7]), variables: undefined });
    await painted(page);

    assert.deepStrictEqual(await hoverTexts(page), ['Scan 1 (0.1 s)', '8']);
  });

  test('page_when_mouse_right_of_newest_scan_then_says_nothing', async () => {
    await send(page, { ...history([5, 6, 7]), capacity: 5 });

    await pointAt(page, 0.45);
    assert.deepStrictEqual(await hoverTexts(page), ['Scan 2 (0.2 s)', '7']);
    await pointAt(page, 0.6);
    assert.deepStrictEqual(await hoverTexts(page), []);
  });

  test('page_when_mouse_on_gap_then_says_value_without_mark', async () => {
    await send(page, history([5, undefined, 7]));

    await pointAt(page, 0.1);
    assert.strictEqual(await page.locator('.u-cursor-pt').isVisible(), true);
    await pointAt(page, 0.5);

    assert.deepStrictEqual(await hoverTexts(page), ['Scan 1 (0.1 s)', 'undefined']);
    assert.strictEqual(await page.locator('.u-cursor-pt').isVisible(), false);
  });

  test('page_when_mouse_near_edges_then_box_is_inside_window', async () => {
    await page.setViewportSize({ width: 600, height: 75 });
    const holding = (text: string): Partial<ViewUpdate> =>
      ({ ...history([5, 6]), values: [{ evaluateName: 'x', value: '', points: [{ scan: 0, number: 5, text }] }] });

    await send(page, holding('a value of one line'));
    await pointAt(page, 0.95);
    const box = (await page.locator('.hover').boundingBox())!;
    const sparkline = (await page.locator('canvas').boundingBox())!;
    assert.strictEqual(Math.round(box.x + box.width), 600);
    assert.ok(box.y > 0);
    assert.strictEqual(Math.round(box.y + box.height), sparkline.y + 2);

    await send(page, holding('a long value '.repeat(20)));
    await pointAt(page, 0.9);
    assert.strictEqual((await page.locator('.hover').boundingBox())!.y, 0);
  });

  test('page_when_sparkline_goes_then_box_goes_too', async () => {
    await send(page, history([5, 6]));
    await pointAt(page, 0.5);

    await send(page, { variables: [variable('y')] });

    assert.strictEqual(await page.locator('.hover').count(), 0);
  });

  test('page_when_scan_did_not_complete_then_dot_after_line', async () => {
    const complete = history([0, 0, 0]);
    await send(page, complete);
    const line = (await painted(page)).columns;
    assert.strictEqual(line[line.length - 2], null);

    await send(page, { ...complete, values: [{ ...complete.values![0], value: '1', current: 1 }] });
    const { columns } = await painted(page);

    const dot = columns.slice(-4).filter(column => column !== null);
    assert.ok(dot.length >= 3);
    assert.ok(dot.every(({ bottom }) => bottom < 7), 'The dot is not at the top');
    assert.strictEqual(columns[columns.length - 5], null);
    assert.ok(columns[columns.length - 8]!.top > 13, 'The line is not at the bottom');
  });
});

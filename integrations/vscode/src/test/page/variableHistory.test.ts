import * as assert from 'assert';
import * as path from 'path';
import { Browser, chromium, Page } from 'playwright';
import { ViewUpdate } from '../../variableHistoryModel';
import { PageMessage, variableHistoryPage } from '../../variableHistoryPage';
import { ListedVariable } from '../../variableHistoryRequests';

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
  return { page, problems };
}

/** Sends an update to the page, and waits until the page has shown it. */
async function send(page: Page, update: Partial<ViewUpdate>): Promise<void> {
  const all: ViewUpdate = { program: 'main.st', state: 'Running', values: [], ...update };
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

function rowTexts(page: Page): Promise<string[][]> {
  return page.locator('tbody tr').all()
    .then(rows => Promise.all(rows.map(row => row.locator('th, td').allTextContents())));
}

suite('Variable History page', () => {
  let browser: Browser;
  let page: Page;
  let problems: string[];

  suiteSetup(async () => {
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
      values: [{ evaluateName: 'on', value: 'TRUE' }, { evaluateName: 'n', value: '7' }],
    });

    assert.strictEqual(await page.locator('header').innerText(), 'main.st Running');
    assert.deepStrictEqual(await rowTexts(page), [['n DINT', '7'], ['on BOOL', 'TRUE']]);
    assert.strictEqual(await page.locator('#hint').isVisible(), false);
  });

  test('page_when_value_changes_then_keeps_row_and_other_values', async () => {
    await send(page, {
      variables: [variable('n'), variable('m')],
      values: [{ evaluateName: 'n', value: '1' }, { evaluateName: 'm', value: '5' }],
    });
    const row = await page.locator('tbody tr').first().elementHandle();

    await send(page, { values: [{ evaluateName: 'n', value: '2' }] });

    assert.strictEqual(await row!.textContent(), 'n DINT2');
    assert.deepStrictEqual(await rowTexts(page), [['n DINT', '2'], ['m DINT', '5']]);
  });

  test('page_when_value_stays_then_keeps_selection', async () => {
    const values = [{ evaluateName: 'n', value: '12345' }];
    await send(page, { variables: [variable('n')], values });
    await page.locator('td').selectText();

    await send(page, { values });

    assert.strictEqual(await page.evaluate('window.getSelection().toString()'), '12345');
  });

  test('page_when_value_gets_longer_then_columns_stay', async () => {
    await send(page, { variables: [variable('n')], values: [{ evaluateName: 'n', value: '1' }] });
    const before = await page.locator('td').boundingBox();

    await send(page, { values: [{ evaluateName: 'n', value: 'x'.repeat(200) }] });

    const after = await page.locator('td').boundingBox();
    assert.deepStrictEqual([after!.x, after!.width], [before!.x, before!.width]);
  });

  test('page_when_next_program_then_replaces_rows_and_error', async () => {
    await send(page, { variables: [variable('old')], state: 'Stopped at a fault', error: 'Divide by zero' });
    assert.ok(await page.getByText('Divide by zero').isVisible());

    await send(page, { program: 'next.st', variables: [variable('new')] });

    assert.strictEqual(await page.locator('header').innerText(), 'next.st Running');
    assert.deepStrictEqual(await rowTexts(page), [['new DINT', '']]);
  });

  test('page_when_text_looks_like_markup_then_shows_it_as_text', async () => {
    const markup = '<img src=x onerror=alert(1)><script>alert(1)</script>';
    await send(page, {
      program: markup,
      state: markup,
      error: markup,
      variables: [{ evaluateName: 'x', name: markup, typeName: markup }],
      values: [{ evaluateName: 'x', value: markup }],
    });

    assert.deepStrictEqual(await rowTexts(page), [[`${markup} ${markup}`, markup]]);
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
});

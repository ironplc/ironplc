import * as fs from 'fs';
import * as path from 'path';
import * as UPNG from 'upng-js';
import { _electron, FrameLocator, Locator, Page } from 'playwright';

const WINDOW_SIZE = { width: 1200, height: 800 };
const TIMEOUT_MS = 60_000;

// The files that the pictures show are only under src/, not under out/.
const SOURCE = path.resolve(__dirname, '../../src');
const FIXTURES = path.join(SOURCE, 'screenshots/fixtures');
const VALID_ST = path.join(SOURCE, 'test/functional/resources/valid.st');
const INVALID_ST = path.join(FIXTURES, 'invalid.st');
const HELLO_WORLD_ST = path.join(FIXTURES, 'quickstart-helloworld.st');
const VARIABLES_HISTORY_ST = path.join(FIXTURES, 'variables-history.st');
const TIMER_ST = path.join(FIXTURES, 'quickstart-timer.st');

/** A program to compile, and the bytecode file that one of the pictures shows. */
export const BYTECODE = { source: TIMER_ST, compiled: path.join(__dirname, 'quickstart-timer.iplc') };

/** A picture of VS Code with the folder of a project, and its one file, open. */
export interface Picture {
  name: string;
  file: string;
  /** Where the file is in the project, if not at its root. */
  folder?: string;
  /** Brings the window into the state to show, and returns it as a PNG. */
  take: (page: Page) => Promise<Buffer>;
}

/** The pictures of VS Code in the documentation. */
export const PICTURES: Picture[] = [
  { name: 'syntax-highlighting', file: VALID_ST, take: takeSource },
  {
    name: 'diagnostics-squiggles',
    file: INVALID_ST,
    take: async (page) => {
      await page.locator('.squiggly-error').first().waitFor();
      return takeSource(page);
    },
  },
  {
    name: 'diagnostics-problems',
    file: INVALID_ST,
    take: async (page) => {
      await page.keyboard.press('ControlOrMeta+Shift+m');
      await page.locator('.markers-panel .monaco-list-row').first().waitFor();
      return takeSource(page);
    },
  },
  { name: 'run-program-code-lens', file: VALID_ST, take: takeSource },
  { name: 'run-program-running', file: VALID_ST, take: takeRunning },
  {
    name: 'variables-history',
    file: VARIABLES_HISTORY_ST,
    take: async (page) => {
      await runUntilScan(page, 200);
      await webview(page).locator('tr', { hasText: 'Level' }).locator('.u-over').hover({ position: { x: 150, y: 10 } });
      return takeWindow(page);
    },
  },
  {
    name: 'debugging-variables-history',
    file: VARIABLES_HISTORY_ST,
    take: async (page) => {
      await codeLens(page, 'Run Program').waitFor();
      await setBreakpoint(page, VARIABLES_HISTORY_ST, 'Batches := Batches + 1;');
      await page.keyboard.press('F5');
      await page.locator('.codicon-debug-stackframe').first().waitFor();
      await runCommand(page, 'IronPLC: Show Variables History');
      await webview(page).locator('canvas').first().waitFor();
      // Away from the debug toolbar, where it brings up a tooltip.
      await page.locator('.statusbar').hover();
      return takeSettled(page);
    },
  },
  {
    name: 'settings-panel',
    file: VALID_ST,
    take: async (page) => {
      await page.keyboard.press('ControlOrMeta+,');
      // The search box of the settings has the focus.
      await page.locator('.settings-editor').waitFor();
      await page.keyboard.type('ironplc');
      await page.locator('.settings-editor .setting-item-category', { hasText: 'Ironplc' }).first().waitFor();
      return takeSettled(page);
    },
  },
  {
    name: 'bytecode-viewer',
    file: BYTECODE.compiled,
    take: async (page) => {
      // Without the rows of the header, there is space for the instructions.
      await webview(page).locator('details', { hasText: 'File Header' }).evaluate(header => header.removeAttribute('open'));
      return takeSettled(page);
    },
  },
  { name: 'mcp-config', file: path.join(FIXTURES, 'mcp-workspace/.vscode/mcp.json'), folder: '.vscode', take: takeSettled },
  { name: 'quickstart-helloworld', file: HELLO_WORLD_ST, take: takeSource },
  { name: 'quickstart-run-output', file: HELLO_WORLD_ST, take: takeRunning },
  { name: 'quickstart-timer-output', file: TIMER_ST, take: takeRunning },
  {
    name: 'quickstart-animation',
    file: TIMER_ST,
    take: async (page) => {
      // The source and the last frame stay long enough to read them.
      const frames: Frame[] = [{ png: await takeSource(page), delayMs: 3000 }];
      await codeLens(page, 'Run Program').click();
      for (const [scan, delayMs] of [[5, 1000], [20, 1000], [35, 1000], [50, 3000]]) {
        await waitForScan(page, scan);
        frames.push({ png: await takeWindow(page), delayMs });
      }
      return encodeApng(frames);
    },
  },
];

/** Where VS Code is, and what it runs with. */
export interface Installation {
  vscodePath: string;
  extensionPath: string;
  /** The folder of the `ironplcc` that the extension runs. */
  compilerDir: string;
}

/**
 * Takes one picture, and returns it as a PNG. If that fails, `failurePath` gets
 * a picture of the window as it was then.
 *
 * `workDir` is an empty folder for the project and for the settings and the
 * state of VS Code. With one of its own, a picture depends neither on those
 * taken before it nor on where the repository is.
 */
export async function takePicture(
  { file, folder = '', take }: Picture,
  { vscodePath, extensionPath, compilerDir }: Installation,
  workDir: string,
  failurePath: string,
): Promise<Buffer> {
  const project = path.join(workDir, 'project');
  const userData = path.join(workDir, 'user-data');
  copyInto(path.join(project, folder), file);
  copyInto(path.join(userData, 'User'), path.join(SOURCE, 'screenshots/settings.json'));

  const app = await _electron.launch({
    executablePath: vscodePath,
    args: [
      `--extensionDevelopmentPath=${extensionPath}`,
      `--user-data-dir=${userData}`,
      // No other extension.
      `--extensions-dir=${path.join(workDir, 'extensions')}`,
      '--locale=en',
      '--disable-gpu',
      '--skip-welcome',
      '--skip-release-notes',
      '--disable-workspace-trust',
      project,
    ],
    // eslint-disable-next-line @typescript-eslint/naming-convention
    env: { ...process.env as Record<string, string>, ELECTRON_DISABLE_SANDBOX: '1', IRONPLC: compilerDir },
  });
  try {
    const page = await app.firstWindow();
    await page.setViewportSize(WINDOW_SIZE);
    try {
      await hideSideBars(page);
      await openFile(page, path.basename(file));
      return await take(page);
    }
    catch (err) {
      await page.screenshot({ path: failurePath });
      throw err;
    }
  }
  finally {
    await app.close();
  }
}

function copyInto(folder: string, file: string): void {
  fs.mkdirSync(folder, { recursive: true });
  fs.copyFileSync(file, path.join(folder, path.basename(file)));
}

async function openFile(page: Page, name: string): Promise<void> {
  await page.keyboard.press('ControlOrMeta+p');
  await page.keyboard.type(name);
  await page.locator('.quick-input-list .monaco-list-row', { hasText: name }).first().click();
  await page.locator('.tab', { hasText: name }).waitFor();
}

async function runCommand(page: Page, title: string): Promise<void> {
  await page.keyboard.press('F1');
  await page.keyboard.type(title);
  await page.locator('.quick-input-list .monaco-list-row', { hasText: title }).first().click();
}

/** Sets a breakpoint on the line of the open `file` that has `code`. */
async function setBreakpoint(page: Page, file: string, code: string): Promise<void> {
  const line = fs.readFileSync(file, 'utf-8').split('\n').findIndex(text => text.includes(code)) + 1;
  await page.keyboard.press('ControlOrMeta+g');
  await page.keyboard.type(`${line}`);
  await page.keyboard.press('Enter');
  await page.keyboard.press('F9');
  await page.locator('.codicon-debug-breakpoint').first().waitFor();
}

/** Hides the side bars that are open, and only those, because the keys would
 *  open the others. */
async function hideSideBars(page: Page): Promise<void> {
  await page.locator('.explorer-folders-view .monaco-list-row').first().waitFor();
  // VS Code opens the other one later.
  await page.waitForTimeout(2000);
  for (const [sideBar, keys] of [['.part.sidebar', 'ControlOrMeta+b'], ['.part.auxiliarybar', 'ControlOrMeta+Alt+b']]) {
    if (await page.locator(sideBar).isVisible()) {
      await page.keyboard.press(keys);
      await page.locator(sideBar).waitFor({ state: 'hidden' });
    }
  }
}

/** The window in the same size on every display, and without the notifications
 *  that VS Code happens to show. */
async function takeWindow(page: Page): Promise<Buffer> {
  return page.screenshot({ type: 'png', scale: 'css', style: '.notifications-toasts { display: none !important; }' });
}

/** The window once nothing in it has changed for two seconds. */
async function takeSettled(page: Page): Promise<Buffer> {
  const deadline = Date.now() + TIMEOUT_MS;
  let previous = await takeWindow(page);
  while (Date.now() < deadline) {
    await page.waitForTimeout(2000);
    const current = await takeWindow(page);
    if (current.equals(previous)) {
      return current;
    }
    previous = current;
  }
  throw new Error('The window keeps changing');
}

/** The window once the compiler has added to a program what it knows: the code
 *  lenses, and after them the colors. */
async function takeSource(page: Page): Promise<Buffer> {
  await codeLens(page, 'Run Program').waitFor();
  return takeSettled(page);
}

/** Runs the program for five seconds, which is enough for the timer of the
 *  quickstart and for graphs of a visible length. */
async function takeRunning(page: Page): Promise<Buffer> {
  await runUntilScan(page, 50);
  return takeWindow(page);
}

async function runUntilScan(page: Page, scan: number): Promise<void> {
  await codeLens(page, 'Run Program').click();
  await waitForScan(page, scan);
}

/** Waits until the graphs of Variables History cover `count` scans. */
async function waitForScan(page: Page, count: number): Promise<void> {
  const coverage = webview(page).locator('#coverage');
  const deadline = Date.now() + TIMEOUT_MS;
  while (!(parseInt(await coverage.innerText(), 10) >= count)) {
    if (Date.now() > deadline) {
      throw new Error(`Variables History does not reach ${count} scans: "${await coverage.innerText()}"`);
    }
    await page.waitForTimeout(100);
  }
}

function codeLens(page: Page, title: string): Locator {
  return page.locator('.codelens-decoration a', { hasText: title }).first();
}

/** The page inside of the one webview that is open. */
function webview(page: Page): FrameLocator {
  return page.frameLocator('iframe.webview').frameLocator('iframe#active-frame');
}

interface Frame {
  png: Buffer;
  delayMs: number;
}

/** Makes an animated PNG of pictures with the same size. */
function encodeApng(frames: Frame[]): Buffer {
  const images = frames.map(({ png }) => UPNG.decode(png.buffer as ArrayBuffer));
  const [{ width, height }] = images;
  const pixels = images.map(image => UPNG.toRGBA8(image)[0]);
  return Buffer.from(UPNG.encode(pixels, width, height, 0, frames.map(({ delayMs }) => delayMs)));
}

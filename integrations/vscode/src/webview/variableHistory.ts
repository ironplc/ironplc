/**
 * The script of the Variable History page (specs/design/variable-history.md §4).
 *
 * The names, types and values come from a program, so they are data: they go
 * into the page as text and never as markup.
 */
import { coverageText } from '../historyText';
import type { ViewUpdate } from '../variableHistoryModel';
import type { PageMessage } from '../variableHistoryPage';
import type { ListedVariable } from '../variableHistoryRequests';
import { setText, VariableRow } from './variableRow';

declare function acquireVsCodeApi(): { postMessage(message: PageMessage): void };

const extension = acquireVsCodeApi();

const hint = document.getElementById('hint')!;
const header = document.querySelector('header')!;
const programName = document.getElementById('program')!;
const programState = document.getElementById('state')!;
const coverage = document.getElementById('coverage')!;
const programError = document.getElementById('error')!;
const table = document.querySelector('table')!;
const notStopped = document.getElementById('notStopped')!;
const tableBody = document.querySelector('tbody')!;
const historyColumn = document.getElementById('historyColumn')!;

/** The rows, by the `evaluateName` of the variable. */
const rows = new Map<string, VariableRow>();
/** The variable each row shows, as an `evaluateName`. */
const evaluateNames = new Map<Element, string>();
/** The variables whose rows are on screen, by `evaluateName`. */
const onScreen = new Set<string>();

const rowObserver = new IntersectionObserver((changes) => {
  for (const { target, isIntersecting } of changes) {
    const evaluateName = evaluateNames.get(target);
    if (evaluateName === undefined) {
      continue;
    }
    rows.get(evaluateName)!.setOnScreen(isIntersecting);
    if (isIntersecting) {
      onScreen.add(evaluateName);
    }
    else {
      onScreen.delete(evaluateName);
    }
  }
  extension.postMessage({ type: 'onScreen', evaluateNames: [...onScreen] });
});

/** The width of the sparklines, which is that of their column. */
let historyWidth = 0;
new ResizeObserver(([{ contentRect }]) => {
  historyWidth = contentRect.width;
  rows.forEach(row => row.setWidth(historyWidth));
}).observe(historyColumn);

// A canvas keeps its colours when VS Code changes the theme, which it does by
// changing the attributes of the body.
new MutationObserver(() => rows.forEach(row => row.redraw()))
  .observe(document.body, { attributes: true });

function show({ program, state, error, variables, values, known, isOutdated, scans, capacity }: ViewUpdate): void {
  hint.hidden = true;
  header.hidden = false;
  setText(programName, program);
  setText(programState, state);
  setText(coverage, coverageText(scans));
  setText(programError, error ?? '');
  if (variables) {
    replaceRows(variables);
  }
  for (const recent of values) {
    rows.get(recent.evaluateName)?.show(recent, scans, capacity);
  }
  if (known) {
    clearAllBut(new Set(known));
  }
  table.classList.toggle('outdated', isOutdated);
  notStopped.hidden = !isOutdated || !table.hidden;
}

function clearAllBut(known: Set<string>): void {
  for (const [evaluateName, row] of rows) {
    if (!known.has(evaluateName)) {
      row.clear();
    }
  }
}

function replaceRows(variables: ListedVariable[]): void {
  rowObserver.disconnect();
  onScreen.clear();
  evaluateNames.clear();
  rows.forEach(row => row.remove());
  rows.clear();

  for (const variable of variables) {
    const row = new VariableRow(variable, historyWidth);
    rows.set(variable.evaluateName, row);
    evaluateNames.set(row.element, variable.evaluateName);
  }
  tableBody.replaceChildren(...evaluateNames.keys());
  table.hidden = variables.length === 0;
  for (const element of evaluateNames.keys()) {
    rowObserver.observe(element);
  }
}

window.addEventListener('message', (event: MessageEvent<ViewUpdate>) => {
  // VS Code hands on the messages of the extension from the page's own origin.
  if (event.origin === window.origin) {
    show(event.data);
  }
});
extension.postMessage({ type: 'ready' });

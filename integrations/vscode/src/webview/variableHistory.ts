/**
 * The script of the Variable History page (specs/design/variable-history.md §4).
 *
 * The names, types and values come from a program, so they are data: they go
 * into the page as text and never as markup.
 */
import type { ViewUpdate } from '../variableHistoryModel';
import type { PageMessage } from '../variableHistoryPage';
import type { ListedVariable } from '../variableHistoryRequests';

declare function acquireVsCodeApi(): { postMessage(message: PageMessage): void };

const extension = acquireVsCodeApi();

const hint = document.getElementById('hint')!;
const header = document.querySelector('header')!;
const programName = document.getElementById('program')!;
const programState = document.getElementById('state')!;
const programError = document.getElementById('error')!;
const table = document.querySelector('table')!;
const tableBody = document.querySelector('tbody')!;

/** The variable each row shows, as an `evaluateName`. */
const rows = new Map<Element, string>();
/** The cell that holds the value of each variable, by `evaluateName`. */
const valueCells = new Map<string, HTMLElement>();
/** The variables whose rows are on screen, by `evaluateName`. */
const onScreen = new Set<string>();

const rowObserver = new IntersectionObserver((changes) => {
  for (const { target, isIntersecting } of changes) {
    const evaluateName = rows.get(target);
    if (evaluateName === undefined) {
      continue;
    }
    if (isIntersecting) {
      onScreen.add(evaluateName);
    }
    else {
      onScreen.delete(evaluateName);
    }
  }
  extension.postMessage({ type: 'onScreen', evaluateNames: [...onScreen] });
});

function show({ program, state, error, variables, values }: ViewUpdate): void {
  hint.hidden = true;
  header.hidden = false;
  setText(programName, program);
  setText(programState, state);
  setText(programError, error ?? '');
  if (variables) {
    replaceRows(variables);
  }
  for (const { evaluateName, value } of values) {
    const cell = valueCells.get(evaluateName);
    if (cell) {
      setText(cell, value);
    }
  }
}

function replaceRows(variables: ListedVariable[]): void {
  rowObserver.disconnect();
  onScreen.clear();
  rows.clear();
  valueCells.clear();

  tableBody.replaceChildren(...variables.map(createRow));
  table.hidden = variables.length === 0;
  for (const row of rows.keys()) {
    rowObserver.observe(row);
  }
}

function createRow({ evaluateName, name, typeName }: ListedVariable): HTMLElement {
  const type = document.createElement('span');
  type.className = 'type';
  type.textContent = typeName;

  const variable = document.createElement('th');
  variable.scope = 'row';
  variable.append(name, ' ', type);

  const value = document.createElement('td');

  const row = document.createElement('tr');
  row.append(variable, value);
  rows.set(row, evaluateName);
  valueCells.set(evaluateName, value);
  return row;
}

/** Leaves an element alone that already has the text, so that a person can
 *  select a value while the program runs. */
function setText(element: HTMLElement, text: string): void {
  if (element.textContent !== text) {
    element.textContent = text;
  }
}

window.addEventListener('message', (event: MessageEvent<ViewUpdate>) => {
  // VS Code hands on the messages of the extension from the page's own origin.
  if (event.origin === window.origin) {
    show(event.data);
  }
});
extension.postMessage({ type: 'ready' });

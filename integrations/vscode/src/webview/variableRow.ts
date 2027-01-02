import { sparklineText } from '../historyText';
import { sparklineShape } from '../sparklineShape';
import type { SparklineShape } from '../sparklineShape';
import type { ListedVariable, RecentValues, RecordedScan } from '../variableHistoryRequests';
import { Sparkline } from './sparkline';

/** The row of one variable. It has a chart only while it is on screen, so that
 *  a program can have thousands of variables. */
export class VariableRow {
  readonly element = document.createElement('tr');
  private readonly value = document.createElement('td');
  private readonly picture = document.createElement('div');
  private shape: SparklineShape | undefined;
  private sparkline: Sparkline | undefined;
  private isOnScreen = false;

  constructor(private readonly variable: ListedVariable, private width: number) {
    const type = document.createElement('span');
    type.className = 'type';
    type.textContent = variable.typeName;

    const name = document.createElement('th');
    name.scope = 'row';
    name.append(variable.name, ' ', type);

    this.value.className = 'value';

    const history = document.createElement('td');
    history.className = 'history';
    if (variable.chart) {
      this.picture.role = 'img';
      history.append(this.picture);
    }
    this.element.append(name, this.value, history);
  }

  show(recent: RecentValues, scans: RecordedScan[], capacity: number): void {
    setText(this.value, recent.value);
    this.picture.ariaLabel = sparklineText(this.variable, recent.points, scans);
    this.shape = sparklineShape(this.variable, recent, scans, capacity);
    this.draw();
  }

  /** Leaves the name and the type. */
  clear(): void {
    setText(this.value, '');
    this.picture.ariaLabel = null;
    this.shape = undefined;
    this.draw();
  }

  setOnScreen(isOnScreen: boolean): void {
    this.isOnScreen = isOnScreen;
    this.draw();
  }

  setWidth(width: number): void {
    this.width = width;
    this.sparkline?.setWidth(width);
  }

  redraw(): void {
    this.sparkline?.redraw();
  }

  /** Must be the last call: takes the chart away. */
  remove(): void {
    this.setOnScreen(false);
  }

  private draw(): void {
    const { variable: { chart }, shape } = this;
    if (!this.isOnScreen || !chart || !shape) {
      this.sparkline?.remove();
      this.sparkline = undefined;
    }
    else if (this.sparkline) {
      this.sparkline.show(shape);
    }
    else {
      this.sparkline = new Sparkline(this.picture, chart, shape, this.width);
    }
  }
}

/** Leaves an element alone that already has the text, so that a person can
 *  select a value while the program runs. */
export function setText(element: HTMLElement, text: string): void {
  if (element.textContent !== text) {
    element.textContent = text;
  }
}

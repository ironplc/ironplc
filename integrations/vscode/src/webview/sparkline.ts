import uPlot from 'uplot';
import { scanText } from '../historyText';
import type { SparklineShape } from '../sparklineShape';
import { Hover } from './hover';

/** The height of a sparkline in CSS pixels. */
const HEIGHT = 20;

/** The radius of the dot for a scan that did not complete, and how far its
 *  centre is from the end of the line, in CSS pixels. */
const DOT_RADIUS = 2;
const DOT_DISTANCE = 4;

/** How a sparkline connects the values. */
const LINES = {
  // A value stays until the next scan. Whole pixels keep the edges sharp.
  stepped: { paths: uPlot.paths.stepped!({ align: 1 }), pxAlign: 1 },
  // Whole pixels would put stairs into a slope.
  line: { paths: uPlot.paths.linear!(), pxAlign: 0 },
};

/** A line that shows how a variable changed, without axes or numbers. The mouse
 *  pointer brings up the value in a scan. */
export class Sparkline {
  private readonly chart: uPlot;
  private readonly hover: Hover;

  constructor(
    parent: HTMLElement,
    kind: keyof typeof LINES,
    private shape: SparklineShape,
    width: number,
  ) {
    this.hover = new Hover(parent);
    this.chart = new uPlot({
      width,
      height: HEIGHT,
      // Room for the width of the line, and for the dot after its end.
      padding: [2, DOT_DISTANCE + DOT_RADIUS, 2, 2],
      cursor: { y: false, drag: { x: false }, move: pointerOnLine },
      legend: { show: false },
      axes: [{ show: false }, { show: false }],
      scales: {
        x: { time: false, range: () => this.shape.timeAxis },
        y: { range: [0, 1] },
      },
      series: [{}, {
        // A function, so that a chart takes the colours of a new theme.
        stroke: lineColor,
        width: 1.5,
        ...LINES[kind],
        points: { size: 3, fill: lineColor, filter: lonePoints },
      }],
      hooks: {
        draw: [chart => this.drawUnfinished(chart)],
        setCursor: [chart => this.showHover(chart)],
      },
    }, data(shape), parent);
  }

  show(shape: SparklineShape): void {
    this.shape = shape;
    this.chart.setData(data(shape));
  }

  setWidth(width: number): void {
    this.chart.setSize({ width, height: HEIGHT });
  }

  redraw(): void {
    this.chart.redraw();
  }

  remove(): void {
    this.chart.destroy();
    this.hover.remove();
  }

  private drawUnfinished(chart: uPlot): void {
    const { unfinished, scans } = this.shape;
    if (unfinished === null) {
      return;
    }
    const { ctx } = chart;
    const [, newest] = scans[scans.length - 1];
    const x = chart.valToPos(newest, 'x', true) + DOT_DISTANCE * devicePixelRatio;
    ctx.fillStyle = lineColor();
    ctx.beginPath();
    ctx.arc(x, chart.valToPos(unfinished, 'y', true), DOT_RADIUS * devicePixelRatio, 0, 2 * Math.PI);
    ctx.fill();
  }

  private showHover({ cursor: { idx, left }, over }: uPlot): void {
    if (typeof idx !== 'number') {
      this.hover.hide();
      return;
    }
    const line = over.getBoundingClientRect();
    this.hover.show(scanText(this.shape.scans[idx]), this.shape.texts[idx], line.left + left!, line);
  }
}

function data({ scans, heights }: SparklineShape): uPlot.AlignedData {
  return [scans.map(([, time]) => time), heights];
}

function lineColor(): string {
  return getComputedStyle(document.body).getPropertyValue('--vscode-charts-blue');
}

/** The position of the mouse pointer, or one outside of the chart if there is no
 *  scan yet where it points. */
function pointerOnLine(chart: uPlot, left: number, top: number): uPlot.Cursor.LeftTop {
  const times = chart.data[0];
  return left <= chart.valToPos(times[times.length - 1], 'x') ? [left, top] : [-10, -10];
}

/** The points between two gaps, which no line leads to. */
function lonePoints(chart: uPlot): number[] {
  const heights = chart.data[1];
  return Array.from(heights.keys()).filter(i =>
    heights[i] !== null && (heights[i - 1] ?? null) === null && (heights[i + 1] ?? null) === null);
}

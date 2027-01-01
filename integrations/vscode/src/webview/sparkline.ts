import uPlot from 'uplot';
import type { SparklineShape } from '../sparklineShape';

/** The height of a sparkline in CSS pixels. */
const HEIGHT = 20;

/** How a sparkline connects the values. */
const LINES = {
  // A value stays until the next scan. Whole pixels keep the edges sharp.
  stepped: { paths: uPlot.paths.stepped!({ align: 1 }), pxAlign: 1 },
  // Whole pixels would put stairs into a slope.
  line: { paths: uPlot.paths.linear!(), pxAlign: 0 },
};

/** A line that shows how a variable changed, without axes or numbers. */
export class Sparkline {
  private readonly chart: uPlot;

  constructor(
    parent: HTMLElement,
    kind: keyof typeof LINES,
    private shape: SparklineShape,
    width: number,
  ) {
    this.chart = new uPlot({
      width,
      height: HEIGHT,
      // Room for the width of the line.
      padding: [2, 2, 2, 2],
      cursor: { show: false },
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
  }
}

function data({ times, heights }: SparklineShape): uPlot.AlignedData {
  return [times, heights];
}

function lineColor(): string {
  return getComputedStyle(document.body).getPropertyValue('--vscode-charts-blue');
}

/** The points between two gaps, which no line leads to. */
function lonePoints(chart: uPlot): number[] {
  const heights = chart.data[1];
  return Array.from(heights.keys()).filter(i =>
    heights[i] !== null && (heights[i - 1] ?? null) === null && (heights[i + 1] ?? null) === null);
}
